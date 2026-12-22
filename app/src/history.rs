//! Battery history, kept on this PC only: never sent, never put in a report.
//! One sample when something changes, and one every 10 minutes while nothing
//! does, for 8 days. The hub draws it (last 24 hours, last 7 days) and works
//! out from it how fast a device drains, when it was last charged and how
//! long a full charge lasts.
//!
//! Stored in %LOCALAPPDATA%\Voltray\history.tsv, one line per sample:
//! `minute<TAB>level or -<TAB>c or d<TAB>device key`, minutes since 1970 (UTC).

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

/// Samples older than this are dropped.
pub const KEEP_MIN: u32 = 8 * 24 * 60;
/// A sample at least this often while a device is on, so the chart has no holes.
pub const EVERY_MIN: u32 = 10;
/// Two samples further apart than this aren't one stretch (Voltray
/// wasn't running, or the PC was asleep): the line breaks there.
pub const GAP_MIN: u32 = 25;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    /// Minutes since 1970-01-01 UTC.
    pub t: u32,
    /// None: off or asleep.
    pub level: Option<u8>,
    pub charging: bool,
}

#[derive(Default, Debug)]
pub struct History {
    devices: BTreeMap<String, Vec<Sample>>,
}

fn clean_key(key: &str) -> String {
    key.chars().map(|c| if c.is_control() { ' ' } else { c }).collect()
}

fn line(key: &str, s: &Sample) -> String {
    let level = s.level.map_or_else(|| "-".to_string(), |l| l.to_string());
    format!("{}\t{}\t{}\t{}\n", s.t, level, if s.charging { 'c' } else { 'd' }, clean_key(key))
}

impl History {
    /// A new reading. Returns the line to add to the file when it was kept.
    pub fn record(&mut self, key: &str, t: u32, level: Option<u8>, charging: bool) -> Option<String> {
        let key = clean_key(key);
        let s = Sample { t, level: level.map(|l| l.min(100)), charging: charging && level.is_some() };
        let v = self.devices.entry(key.clone()).or_default();
        let keep = match v.last() {
            // Nothing to draw for a device that was never seen on.
            None => s.level.is_some(),
            // The clock went back: keep what we have.
            Some(p) if t < p.t => false,
            Some(p) => {
                p.level != s.level || p.charging != s.charging || (s.level.is_some() && t - p.t >= EVERY_MIN)
            }
        };
        if !keep {
            return None;
        }
        v.push(s);
        let cut = v.partition_point(|x| x.t + KEEP_MIN < t);
        v.drain(..cut);
        Some(line(&key, &s))
    }

    pub fn samples(&self, key: &str) -> &[Sample] {
        self.devices.get(key).map_or(&[], |v| v.as_slice())
    }

    /// Read the file's text, keeping the last 8 days before `now`.
    pub fn parse(text: &str, now: u32) -> History {
        let mut h = History::default();
        for l in text.lines() {
            let mut f = l.splitn(4, '\t');
            let (Some(t), Some(level), Some(c), Some(key)) = (f.next(), f.next(), f.next(), f.next()) else { continue };
            let Ok(t) = t.parse::<u32>() else { continue };
            let level = match level {
                "-" => None,
                v => match v.parse::<u8>() {
                    Ok(l) if l <= 100 => Some(l),
                    _ => continue,
                },
            };
            if t + KEEP_MIN < now || t > now + 24 * 60 || key.is_empty() {
                continue;
            }
            h.devices.entry(key.to_string()).or_default().push(Sample { t, level, charging: c == "c" && level.is_some() });
        }
        for v in h.devices.values_mut() {
            v.sort_by_key(|s| s.t);
            v.dedup_by_key(|s| s.t);
        }
        h.devices.retain(|_, v| !v.is_empty());
        h
    }

    /// The devices seen on in the last `within` minutes.
    pub fn recent(&self, now: u32, within: u32) -> Vec<String> {
        self.devices
            .iter()
            .filter(|(_, v)| last_seen(v).is_some_and(|(t, _)| now.saturating_sub(t) <= within))
            .map(|(k, _)| k.clone())
            .collect()
    }

    pub fn to_text(&self) -> String {
        let mut out = String::new();
        for (k, v) in &self.devices {
            for s in v {
                out.push_str(&line(k, s));
            }
        }
        out
    }
}

// ------------------------------------------------------------------ file

/// %LOCALAPPDATA%\Voltray\history.tsv
pub fn path() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")?;
    Some(PathBuf::from(base).join("Voltray").join("history.tsv"))
}

/// Load the history and write it back without the old lines.
pub fn load(path: &Path, now: u32) -> History {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let h = History::parse(&text, now);
    let compact = h.to_text();
    if compact.len() != text.len() {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let tmp = path.with_extension("tmp");
        if std::fs::write(&tmp, &compact).is_ok() {
            let _ = std::fs::rename(&tmp, path);
        }
    }
    h
}

pub fn append(path: &Path, lines: &[String]) {
    if lines.is_empty() {
        return;
    }
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = f.write_all(lines.concat().as_bytes());
    }
}

/// Minutes since 1970 (UTC), now.
pub fn now_min() -> u32 {
    let s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    (s / 60) as u32
}

// ------------------------------------------------------------------ what it tells

/// How fast the device has been draining lately, in % an hour: the latest
/// stretch on battery since it was last charged, up to 12 hours of it, only
/// counting time Voltray saw (not while the PC was off). Needs at least
/// 30 minutes and 2 points of drop.
pub fn drain_per_hour(s: &[Sample]) -> Option<f32> {
    let (mut minutes, mut drop) = (0u32, 0i32);
    for w in s.windows(2).rev() {
        let (a, b) = (w[0], w[1]);
        if a.charging || b.charging {
            break;
        }
        let (Some(la), Some(lb)) = (a.level, b.level) else { continue };
        if lb > la.saturating_add(2) {
            break; // charged (or a new battery) in between
        }
        let dt = b.t - a.t;
        if dt <= GAP_MIN {
            minutes += dt;
            drop += la as i32 - lb as i32;
        }
        if minutes >= 12 * 60 {
            break;
        }
    }
    (minutes >= 30 && drop >= 2).then(|| drop as f32 / (minutes as f32 / 60.0))
}

/// The first minutes on a charger don't count: the level jumps as soon as it's plugged in.
const SETTLE_MIN: u32 = 5;

/// One charge, as Voltray saw it.
struct Charge {
    /// Points an hour.
    rate: f32,
    /// When the level last went up, and by how much.
    rose_at: u32,
    step: u8,
}

/// The rate of one stretch of charging, measured from one rise of the level
/// to another: a controller that moves by 10 points says nothing in between.
/// Needs 10 minutes and 2 points up.
fn charge(s: &[Sample]) -> Option<Charge> {
    let start = s.first()?;
    let rises: Vec<(u32, u8, u8)> = s
        .windows(2)
        .filter_map(|w| match (w[0].level, w[1].level) {
            (Some(a), Some(b)) if b > a => Some((w[1].t, b, b - a)),
            _ => None,
        })
        .collect();
    let first = rises.first()?;
    let (from, low) = match rises.iter().rev().find(|r| r.0 <= start.t + SETTLE_MIN) {
        Some(r) => (r.0, r.1),
        // Small steps: the start is close enough to a rise.
        None if first.2 <= 3 => (start.t, start.level?),
        None => (first.0, first.1),
    };
    let last = rises.last()?;
    let (minutes, rise) = (last.0.saturating_sub(from), last.1.saturating_sub(low));
    (minutes >= 10 && rise >= 2).then(|| Charge { rate: rise as f32 / (minutes as f32 / 60.0), rose_at: last.0, step: last.2 })
}

/// The latest charge long enough to tell, and whether it's still going on
/// (no sample after it).
fn last_charge(s: &[Sample]) -> Option<(Charge, bool)> {
    let usable = |x: &Sample| x.charging && x.level.is_some_and(|l| l < 100);
    let mut end = s.len();
    while end > 0 {
        if !usable(&s[end - 1]) {
            end -= 1;
            continue;
        }
        let mut start = end - 1;
        while start > 0 && usable(&s[start - 1]) && s[start].t - s[start - 1].t <= GAP_MIN {
            start -= 1;
        }
        if let Some(c) = charge(&s[start..end]) {
            return Some((c, end == s.len()));
        }
        end = start;
    }
    None
}

/// How fast it charges, in points an hour: from the latest charge Voltray saw.
pub fn charge_per_hour(s: &[Sample]) -> Option<f32> {
    last_charge(s).map(|(c, _)| c.rate)
}

/// Minutes until it's full, from `level` at `now`. The time already spent at
/// this level counts, up to the next step: past it, the charge is slowing
/// down and the time left stops going down.
pub fn minutes_to_full(s: &[Sample], level: u8, now: u32) -> Option<f32> {
    let (c, going_on) = last_charge(s)?;
    let per_point = 60.0 / c.rate;
    let left = 100u8.saturating_sub(level) as f32 * per_point;
    let current = going_on && s.last().is_some_and(|x| x.level == Some(level) && now.saturating_sub(x.t) <= GAP_MIN);
    let spent = if current { (now.saturating_sub(c.rose_at) as f32).min(c.step as f32 * per_point) } else { 0.0 };
    Some((left - spent).max(1.0))
}

/// When the device was last charged: the end of the last charge, or a jump
/// up of 10 points or more (charged while Voltray didn't see it).
pub fn last_charged(s: &[Sample]) -> Option<u32> {
    let mut last_level: Option<(usize, u8)> = None;
    let mut found = None;
    for (i, x) in s.iter().enumerate() {
        if i > 0 && s[i - 1].charging && !x.charging {
            found = Some(x.t);
        }
        if let Some(l) = x.level {
            if let Some((_, p)) = last_level {
                if !x.charging && l >= p.saturating_add(10) {
                    found = Some(x.t);
                }
            }
            last_level = Some((i, l));
        }
    }
    found
}

/// The last time the device was seen on.
pub fn last_seen(s: &[Sample]) -> Option<(u32, u8)> {
    s.iter().rev().find_map(|x| x.level.map(|l| (x.t, l)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(t: u32, level: Option<u8>, charging: bool) -> Sample {
        Sample { t, level, charging }
    }

    #[test]
    fn charge_rate() {
        // 40% to 70% in 30 minutes while charging: 60 points an hour.
        let mut v: Vec<Sample> = (0..4).map(|i| s(1000 + i * 10, Some((40 + i * 10) as u8), true)).collect();
        v.push(s(1040, Some(71), false));
        let r = charge_per_hour(&v).unwrap();
        assert!((r - 60.0).abs() < 0.1, "{r}");
        assert_eq!(charge_per_hour(&v[..1]), None);
        assert_eq!(charge_per_hour(&[s(0, Some(50), false), s(10, Some(49), false)]), None);
    }

    #[test]
    fn a_controller_charging_by_ten_points() {
        // A real DualSense: plugged in at 25%, two quick jumps, then 10 points every 8 minutes.
        let mut v = vec![s(1012, Some(25), false), s(1017, Some(25), true), s(1018, Some(35), true), s(1019, Some(45), true)];
        v.push(s(1026, Some(55), true));
        assert_eq!(charge_per_hour(&v), None, "too early to tell");
        v.push(s(1034, Some(65), true));
        assert_eq!(charge_per_hour(&v), Some(80.0));
        assert_eq!(minutes_to_full(&v, 65, 1034), Some(26.25));
        assert_eq!(minutes_to_full(&v, 65, 1038), Some(22.25), "it goes down between two steps");
        assert_eq!(minutes_to_full(&v, 65, 1050), Some(18.75), "never past the next step");
        // Plugged in again another day, before there's enough to tell: the last charge's rate, nothing spent.
        v.push(s(1100, Some(60), false));
        v.push(s(1200, Some(60), true));
        assert_eq!(minutes_to_full(&v, 60, 1205), Some(30.0));
    }

    #[test]
    fn small_steps_count_from_the_start() {
        let v: Vec<Sample> = (0..=20).map(|i| s(1000 + i, Some(50 + (i / 6) as u8), true)).collect();
        // Rises at 6, 12 and 18 minutes.
        assert_eq!(charge_per_hour(&v), Some(10.0));
        // A full battery on its charger says nothing more.
        let mut full = v.clone();
        full.push(s(1021, Some(100), true));
        assert_eq!(charge_per_hour(&full), Some(10.0));
    }

    #[test]
    fn recent_devices() {
        let mut h = History::default();
        let _ = h.record("bt:old", 1000, Some(50), false);
        let _ = h.record("bt:pad", 6000, Some(9), false);
        let _ = h.record("bt:pad", 6010, None, false);
        assert_eq!(h.recent(6100, 200), ["bt:pad"]);
        assert_eq!(h.recent(6100, 50), Vec::<String>::new());
    }

    #[test]
    fn keeps_changes_and_one_sample_every_ten_minutes() {
        let mut h = History::default();
        assert!(h.record("m", 100, None, false).is_none(), "never seen on");
        assert!(h.record("m", 101, Some(80), false).is_some());
        assert!(h.record("m", 105, Some(80), false).is_none());
        assert!(h.record("m", 111, Some(80), false).is_some());
        assert!(h.record("m", 112, Some(79), false).is_some());
        assert!(h.record("m", 113, Some(79), true).is_some());
        assert!(h.record("m", 114, None, false).is_some());
        assert!(h.record("m", 200, None, false).is_none(), "still off");
        assert!(h.record("m", 110, Some(70), false).is_none(), "clock went back");
        assert_eq!(h.samples("m").len(), 5);
        assert_eq!(h.samples("m")[4], s(114, None, false));
    }

    #[test]
    fn file_round_trip_drops_old_and_bad_lines() {
        let now = 10_000_000;
        let mut h = History::default();
        let mut text = String::new();
        for (t, l) in [(now - KEEP_MIN - 5, 90), (now - 60, 80), (now - 30, 79)] {
            text += &h.record("rz:viper\tultimate", t, Some(l), false).unwrap();
        }
        text += "garbage\n1\t200\td\tx\n";
        text += &format!("{}\t-\tc\tbt:pad\n", now - 10);
        let back = History::parse(&text, now);
        assert_eq!(back.samples("rz:viper ultimate").len(), 2, "tab in the key, old line dropped");
        assert_eq!(back.samples("bt:pad"), &[s(now - 10, None, false)], "off is never charging");
        assert!(back.samples("x").is_empty());
        assert_eq!(History::parse(&back.to_text(), now).to_text(), back.to_text());
    }

    #[test]
    fn file_is_compacted_on_load() {
        let dir = std::env::temp_dir().join(format!("bt-history-{}", std::process::id()));
        let path = dir.join("history.tsv");
        let now = 20_000_000;
        append(&path, &[format!("{}\t50\td\tm\n", now - KEEP_MIN - 1), format!("{}\t40\td\tm\n", now - 1)]);
        let h = load(&path, now);
        assert_eq!(h.samples("m").len(), 1);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), format!("{}\t40\td\tm\n", now - 1));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn drain_rate_from_the_last_stretch_on_battery() {
        // Charged, then 90 → 80 over 2 hours: 5% an hour. Then a hole (PC
        // off) that doesn't count, nor what it lost meanwhile, then 70 → 60
        // over 2 hours.
        let mut v = vec![s(0, Some(40), true), s(60, Some(100), true)];
        for t in (70..=190).step_by(10) {
            v.push(s(t, Some((90 - (t - 70) / 12) as u8), false));
        }
        let first = v.len();
        for t in (400..=520).step_by(10) {
            v.push(s(t, Some((70 - (t - 400) / 12) as u8), false));
        }
        let r = drain_per_hour(&v[..first]).unwrap();
        assert!((r - 5.0).abs() < 0.01, "{r}");
        let r = drain_per_hour(&v).unwrap();
        assert!((r - 5.0).abs() < 0.01, "{r}");
        assert_eq!(drain_per_hour(&v[..4]), None, "too short");
        assert_eq!(last_charged(&v), Some(70));
        assert_eq!(last_seen(&v), Some((520, 60)));
    }

    #[test]
    fn a_jump_up_counts_as_charged() {
        let v = vec![s(0, Some(30), false), s(10, None, false), s(500, Some(95), false), s(510, Some(94), false)];
        assert_eq!(last_charged(&v), Some(500));
        assert_eq!(drain_per_hour(&v), None);
    }
}
