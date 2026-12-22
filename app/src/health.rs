//! Battery health: how long a full charge lasts, month by month, worked out
//! from the levels Voltray already reads. Kept on this PC only: never
//! sent, never put in a report.
//!
//! Only time a device is on and not charging counts, and only between two
//! drops of its level ("drop to drop"): the time it sat at 100% after a charge,
//! the time before its first drop and the time after its last are left out, so
//! a device that reports its level in big steps isn't counted as lasting longer
//! than it does. A level that wobbles back up a point doesn't count twice.
//!
//! Stored in %LOCALAPPDATA%\Voltray\health.tsv, one line per device and month:
//! `month<TAB>minutes<TAB>points<TAB>small steps<TAB>big steps<TAB>device key`,
//! months counted from year 0 (`year * 12 + month - 1`, local time).

use crate::catalog::never_says_charging;
use crate::history::GAP_MIN;
use crate::i18n::{month, tr};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

/// Months kept in the file.
pub const KEEP_MONTHS: u32 = 24;
/// A month counts once it has this many points of drop and minutes of use:
/// about a week of normal use for most devices.
pub const ENOUGH_POINTS: u32 = 50;
pub const ENOUGH_MIN: u32 = 180;
/// A rise of more than this is a charge (or new batteries), not a wobble.
const RISE: u8 = 2;

/// One device's month.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Totals {
    /// Minutes between drops, on and not charging.
    pub minutes: u32,
    /// Points of level lost in those minutes.
    pub points: u32,
    /// Drops of 1 or 2 points, and bigger ones: tells a device that reports in steps.
    pub small: u32,
    pub big: u32,
}

impl Totals {
    pub fn enough(&self) -> bool {
        self.points >= ENOUGH_POINTS && self.minutes >= ENOUGH_MIN
    }

    /// Hours a full charge lasts (100 points), from this month.
    pub fn hours(&self) -> Option<f32> {
        self.enough().then(|| 100.0 * self.minutes as f32 / 60.0 / self.points as f32)
    }
}

/// Where a device's current stretch on battery is.
#[derive(Clone, Copy, Debug)]
struct Stretch {
    /// The last reading: minutes since 1970, level.
    t: u32,
    /// The lowest level so far in this stretch: drops count from here.
    floor: u8,
    /// Seen a first drop: time counts from it.
    started: bool,
    /// Minutes since the last drop, counted once the next drop comes.
    pending: u32,
}

#[derive(Default, Debug)]
pub struct Health {
    months: BTreeMap<(String, u32), Totals>,
    stretch: HashMap<String, Stretch>,
    /// Something changed since the file was written.
    pub dirty: bool,
}

/// Days since 1970-01-01 → (year, month 1-12).
pub fn year_month(days: i64) -> (i32, u32) {
    // Howard Hinnant's civil_from_days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = (yoe + era * 400 + if m <= 2 { 1 } else { 0 }) as i32;
    (y, m)
}

/// The local month of `t` (minutes since 1970, UTC), `tz` minutes ahead of UTC.
pub fn month_of(t: u32, tz: i32) -> u32 {
    let local = t as i64 + tz as i64;
    let (y, m) = year_month(local.div_euclid(1440));
    (y.max(0) as u32) * 12 + m - 1
}

/// "Jan", "Feb"… for a month number (the chart's labels).
pub fn month_label(m: u32) -> &'static str {
    month(tr("Jan Feb Mar Apr May Jun Jul Aug Sep Oct Nov Dec"), (m % 12) as usize)
}

/// "January"… for a month number ("janvier" in French: no capital).
pub fn month_name(m: u32) -> &'static str {
    month(tr("January February March April May June July August September October November December"), (m % 12) as usize)
}

fn clean_key(key: &str) -> String {
    key.chars().map(|c| if c.is_control() { ' ' } else { c }).collect()
}

impl Health {
    /// A new reading of `key` at `t` (minutes since 1970, UTC). `level` None:
    /// off or asleep. `charging` includes a guessed charge.
    pub fn feed(&mut self, key: &str, t: u32, level: Option<u8>, charging: bool, tz: i32) {
        let Some(level) = level.filter(|_| !charging) else {
            self.stretch.remove(key);
            return;
        };
        let level = level.min(100);
        let Some(s) = self.stretch.get(key).copied() else {
            self.stretch.insert(key.to_string(), Stretch { t, floor: level, started: false, pending: 0 });
            return;
        };
        let restart = Stretch { t, floor: level, started: false, pending: 0 };
        if t < s.t || t - s.t > GAP_MIN || level > s.floor.saturating_add(RISE) {
            // Not seen for a while (PC off or asleep, Voltray not running),
            // or charged in between: start again from here.
            self.stretch.insert(key.to_string(), restart);
            return;
        }
        let mut n = Stretch { t, pending: s.pending + (t - s.t), ..s };
        if level < s.floor {
            let drop = (s.floor - level) as u32;
            n.floor = level;
            if s.started {
                let month = month_of(t, tz);
                let tot = self.months.entry((clean_key(key), month)).or_default();
                tot.minutes += n.pending;
                tot.points += drop;
                if drop <= 2 {
                    tot.small += 1;
                } else {
                    tot.big += 1;
                }
                self.dirty = true;
            }
            n.started = true;
            n.pending = 0;
        }
        self.stretch.insert(key.to_string(), n);
    }

    #[cfg(test)]
    pub fn totals(&self, key: &str, month: u32) -> Totals {
        self.months.get(&(clean_key(key), month)).copied().unwrap_or_default()
    }

    /// What the device page shows, for the 12 months up to `now`'s.
    pub fn summary(&self, key: &str, source: &str, now: u32, tz: i32) -> Summary {
        let this = month_of(now, tz);
        let key = clean_key(key);
        let mine: Vec<(u32, Totals)> = self.months.range((key.clone(), 0)..=(key.clone(), u32::MAX)).map(|((_, m), t)| (*m, *t)).collect();
        let months: Vec<(u32, Option<f32>)> =
            (0..12).rev().map(|i| this.saturating_sub(i)).map(|m| (m, mine.iter().find(|(x, _)| *x == m).and_then(|(_, t)| t.hours()))).collect();
        let latest = mine.iter().rev().find_map(|(m, t)| t.hours().map(|h| (*m, h)));
        let first = mine.iter().find_map(|(m, t)| t.hours().map(|h| (*m, h)));
        let (small, big) = mine.iter().fold((0, 0), |(s, b), (_, t)| (s + t.small, b + t.big));
        Summary {
            months,
            latest,
            first,
            this_month: mine.iter().find(|(m, _)| *m == this).map(|(_, t)| *t).unwrap_or_default(),
            month: this,
            quality: quality(&key, source, small, big),
        }
    }

    /// Read the file's text, keeping the last 24 months before `now`.
    pub fn parse(text: &str, now: u32, tz: i32) -> Health {
        let oldest = month_of(now, tz).saturating_sub(KEEP_MONTHS - 1);
        let mut h = Health::default();
        for l in text.lines() {
            let f: Vec<&str> = l.splitn(6, '\t').collect();
            let [m, minutes, points, small, big, key] = f[..] else { continue };
            let num = |s: &str| s.parse::<u32>().ok();
            let (Some(m), Some(minutes), Some(points), Some(small), Some(big)) = (num(m), num(minutes), num(points), num(small), num(big)) else {
                continue;
            };
            if m < oldest || key.is_empty() {
                continue;
            }
            h.months.insert((clean_key(key), m), Totals { minutes, points, small, big });
        }
        h
    }

    pub fn to_text(&self) -> String {
        self.months
            .iter()
            .map(|((key, m), t)| format!("{m}\t{}\t{}\t{}\t{}\t{key}\n", t.minutes, t.points, t.small, t.big))
            .collect()
    }
}

/// How far the figure can be trusted, from where the level comes from and
/// how it moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quality {
    /// Exact levels and a charging state from the device itself.
    Precise,
    /// The level is worked out from the battery's voltage.
    Good,
    /// No charging state (it's guessed), or the level moves in big steps.
    Rough,
}

fn quality(key: &str, source: &str, small: u32, big: u32) -> Quality {
    if big >= 3 && big > small {
        return Quality::Rough;
    }
    match source {
        "Bluetooth" | "Learned" => Quality::Rough,
        _ if never_says_charging(key) => Quality::Rough,
        // These headsets give their level, not a voltage.
        "Logitech (dongle)" => Quality::Precise,
        s if s.starts_with("Logitech") => Quality::Good,
        _ => Quality::Precise,
    }
}

/// One device's battery health, as the main window shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Summary {
    /// The last 12 months, oldest first: (month, hours a full charge lasted,
    /// when the month had enough use).
    pub months: Vec<(u32, Option<f32>)>,
    /// The latest month with enough use, and the first: (month, hours).
    pub latest: Option<(u32, f32)>,
    pub first: Option<(u32, f32)>,
    /// This month so far.
    pub this_month: Totals,
    pub month: u32,
    pub quality: Quality,
}

impl Summary {
    /// The latest figure against the first, once they're two months apart or more.
    pub fn ratio(&self) -> Option<f32> {
        match (self.latest, self.first) {
            (Some((lm, lh)), Some((fm, fh))) if lm >= fm + 2 && fh > 0.0 => Some(lh / fh),
            _ => None,
        }
    }
}

/// A made-up year of use for previews and `--snapshot`: lasting 34 h in its
/// first month and 31 h now, one month with too little use.
pub fn sample(now: u32, tz: i32) -> Summary {
    let this = month_of(now, tz);
    let hours = [34.0f32, 34.0, 33.5, 33.4, 33.0, 32.6, 32.5, 0.0, 31.9, 31.5, 31.2, 31.0];
    let mut h = Health::default();
    for (i, x) in hours.iter().enumerate() {
        let points = if *x > 0.0 { 150 } else { 12 };
        let minutes = if *x > 0.0 { (x * 60.0 * points as f32 / 100.0) as u32 } else { 240 };
        h.months.insert(("sample".into(), this - 11 + i as u32), Totals { minutes, points, small: 140, big: 0 });
    }
    h.summary("sample", "SteelSeries dongle", now, tz)
}

// ------------------------------------------------------------------ the file

pub fn path() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from)?;
    Some(base.join("Voltray").join("health.tsv"))
}

pub fn load(path: &Path, now: u32, tz: i32) -> Health {
    std::fs::read_to_string(path).map(|t| Health::parse(&t, now, tz)).unwrap_or_default()
}

/// Write the whole file (it's small); old months are dropped on the next load.
pub fn save(path: &Path, h: &mut Health) {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let tmp = path.with_extension("tsv.new");
    if std::fs::write(&tmp, h.to_text()).is_ok() && std::fs::rename(&tmp, path).is_ok() {
        h.dirty = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hub_model::days_from_civil;

    /// 1 December 2026, 10:00 UTC.
    fn dec(day: u32, hour: u32) -> u32 {
        (days_from_civil(2026, 12, day) as u32) * 1440 + hour * 60
    }

    #[test]
    fn months() {
        assert_eq!(year_month(0), (1970, 1));
        assert_eq!(year_month(days_from_civil(2026, 12, 31) as i64), (2026, 12));
        assert_eq!(year_month(days_from_civil(2024, 2, 29) as i64), (2024, 2));
        let m = month_of(dec(1, 10), 60);
        assert_eq!(m, 2026 * 12 + 11);
        assert_eq!(month_label(m), "Dec");
        assert_eq!(month_name(m + 1), "January");
        // 23:30 UTC on 31 December is already January in Paris.
        assert_eq!(month_of(dec(31, 23) + 30, 60), 2027 * 12);
    }

    /// A device losing one point every `every` minutes for `points` points,
    /// read every 10 minutes (or at each drop).
    fn drain(h: &mut Health, key: &str, start: u32, from: u8, points: u8, every: u32) -> u32 {
        let mut t = start;
        let mut level = from;
        h.feed(key, t, Some(level), false, 60);
        for _ in 0..points {
            t += every;
            level -= 1;
            h.feed(key, t, Some(level), false, 60);
        }
        t
    }

    #[test]
    fn counts_from_drop_to_drop() {
        let mut h = Health::default();
        // 3% an hour: a point every 20 minutes, 60 points.
        drain(&mut h, "hs", dec(1, 10), 100, 60, 20);
        let t = h.totals("hs", month_of(dec(1, 10), 60));
        // The first drop starts the count: 59 points in 59 × 20 minutes.
        assert_eq!(t.points, 59);
        assert_eq!(t.minutes, 59 * 20);
        assert_eq!((t.small, t.big), (59, 0));
        assert!((t.hours().unwrap() - 33.33).abs() < 0.1);
        assert!(h.dirty);
    }

    #[test]
    fn time_at_full_and_gaps_and_charges_dont_count() {
        let mut h = Health::default();
        let key = "m";
        let mut t = dec(2, 8);
        // Two hours at 100% on the cable's end: nothing counts.
        for _ in 0..12 {
            h.feed(key, t, Some(100), false, 60);
            t += 10;
        }
        t = drain(&mut h, key, t, 100, 10, 20);
        let before = h.totals(key, month_of(t, 60));
        assert_eq!((before.points, before.minutes), (9, 180));
        // The PC sleeps for two hours: the level fell meanwhile, not counted.
        t += 120;
        h.feed(key, t, Some(80), false, 60);
        t += 20;
        h.feed(key, t, Some(79), false, 60);
        assert_eq!(h.totals(key, month_of(t, 60)), before);
        // Charging, then a jump up: the stretch starts again.
        h.feed(key, t + 10, Some(85), true, 60);
        h.feed(key, t + 20, Some(95), false, 60);
        h.feed(key, t + 40, Some(94), false, 60);
        assert_eq!(h.totals(key, month_of(t, 60)), before);
        // Off or asleep: same.
        h.feed(key, t + 50, None, false, 60);
        h.feed(key, t + 60, Some(93), false, 60);
        assert_eq!(h.totals(key, month_of(t, 60)), before);
    }

    #[test]
    fn a_wobble_counts_once() {
        let mut h = Health::default();
        let t = dec(3, 9);
        for (i, l) in [60u8, 59, 60, 59, 58].iter().enumerate() {
            h.feed("g", t + i as u32 * 10, Some(*l), false, 60);
        }
        let tot = h.totals("g", month_of(t, 60));
        // 59 starts the count, 58 is one point in 30 minutes.
        assert_eq!((tot.points, tot.minutes), (1, 30));
    }

    #[test]
    fn big_steps_are_measured_between_steps() {
        let mut h = Health::default();
        // A controller in 25-point steps, 4 hours apart (100 h a charge),
        // read every 10 minutes.
        let mut t = dec(4, 8);
        let mut level = 100u8;
        for _ in 0..4 {
            for _ in 0..24 {
                h.feed("c", t, Some(level), false, 60);
                t += 10;
            }
            level -= 25;
        }
        h.feed("c", t, Some(level), false, 60);
        let tot = h.totals("c", month_of(t, 60));
        assert_eq!((tot.points, tot.minutes, tot.big), (75, 720, 3));
        assert!((tot.hours().unwrap() - 16.0).abs() < 0.01);
        let s = h.summary("c", "Xbox wireless", t, 60);
        assert_eq!(s.quality, Quality::Rough);
    }

    #[test]
    fn summary_and_file() {
        let mut h = Health::default();
        // Eight months of use: lasting 34 h in May, 31 h by December.
        let may = 2026 * 12 + 4;
        for (i, hours) in [34.0f32, 33.5, 33.0, 0.0, 32.0, 31.6, 31.2, 31.0].iter().enumerate() {
            if *hours > 0.0 {
                let points = 120;
                let minutes = (hours * 60.0 * points as f32 / 100.0) as u32;
                h.months.insert(("hs".into(), may + i as u32), Totals { minutes, points, small: 100, big: 0 });
            }
        }
        h.months.insert(("hs".into(), may - 1), Totals { minutes: 100, points: 10, small: 10, big: 0 });
        let now = dec(15, 12);
        let s = h.summary("hs", "SteelSeries dongle", now, 60);
        assert_eq!(s.months.len(), 12);
        assert_eq!(s.months[11].0, month_of(now, 60));
        assert_eq!(s.months[11].1.map(|x| x.round()), Some(31.0));
        // August had too little use; April isn't enough either.
        assert_eq!(s.months.iter().find(|(m, _)| month_label(*m) == "Aug").unwrap().1, None);
        assert_eq!(s.months.iter().find(|(m, _)| month_label(*m) == "Apr").unwrap().1, None);
        assert_eq!(s.first.map(|(m, _)| month_label(m)), Some("May"));
        assert!((s.ratio().unwrap() - 31.0 / 34.0).abs() < 0.01);
        assert_eq!(s.quality, Quality::Precise);
        assert_eq!(h.summary("hs", "Logitech G HUB", now, 60).quality, Quality::Good);
        assert_eq!(h.summary("hs", "Bluetooth", now, 60).quality, Quality::Rough);
        assert_eq!(h.summary("cat:audeze maxwell", "Audeze (dongle)", now, 60).quality, Quality::Rough, "never says it charges");
        assert_eq!(h.summary("cat:logitech g522 lightspeed", "Logitech (dongle)", now, 60).quality, Quality::Precise);
        // Another device knows nothing.
        let none = h.summary("other", "Bluetooth", now, 60);
        assert!(none.latest.is_none() && none.ratio().is_none() && none.months.iter().all(|(_, x)| x.is_none()));

        // The file: same months back, older than 24 months dropped.
        h.months.insert(("hs".into(), may - 30), Totals { minutes: 1000, points: 100, small: 1, big: 0 });
        let back = Health::parse(&h.to_text(), now, 60);
        assert_eq!(back.months.len(), h.months.len() - 1);
        assert_eq!(back.summary("hs", "SteelSeries dongle", now, 60), s);
        assert!(Health::parse("x\ty\n1\t2\t3\n", now, 60).months.is_empty());
    }
}
