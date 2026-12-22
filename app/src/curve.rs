//! Matching G HUB's percentage for mice that only report a voltage.
//!
//! Older Logitech mice (like the PRO Wireless) send their battery voltage, and
//! every app turns it into a percentage with its own curve. G HUB's curve isn't
//! public, so the app learns it: while G HUB is running, each poll notes the
//! mouse's voltage next to the percentage G HUB shows. Later, without G HUB,
//! the voltage is turned into a percentage with what was learned, so the number
//! stays the same as G HUB's. Everything stays on the PC (HKCU\Software\Voltray,
//! one `Curve:<device>` value per model).

use crate::logitech::voltage_to_percent;
use crate::model::{clamp_pct, Kind, Reading, Status};
use std::collections::{BTreeMap, HashMap};

/// Voltages are grouped in steps of this many millivolts.
pub const STEP: u16 = 5;
/// A bucket forgets old readings slowly once it has this many.
const CAP: u32 = 30;
/// Buckets needed before the learned curve is trusted.
pub const MIN_BUCKETS: usize = 4;

/// Percentages G HUB showed for each voltage step: (sum of %, readings).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Learned {
    buckets: BTreeMap<u16, (u32, u32)>,
}

impl Learned {
    /// Note one reading; returns true when it opened a new voltage step.
    pub fn add(&mut self, mv: u16, pct: u8) -> bool {
        let b = mv / STEP * STEP;
        let new = !self.buckets.contains_key(&b);
        let (sum, n) = self.buckets.entry(b).or_insert((0, 0));
        if *n >= CAP {
            *sum -= *sum / *n;
            *n -= 1;
        }
        *sum += pct.min(100) as u32;
        *n += 1;
        new
    }

    pub fn len(&self) -> usize {
        self.buckets.len()
    }

    pub fn readings(&self) -> u32 {
        self.buckets.values().map(|b| b.1).sum()
    }

    /// Lowest and highest voltage seen.
    pub fn range(&self) -> Option<(u16, u16)> {
        Some((*self.buckets.keys().next()?, *self.buckets.keys().next_back()? + STEP - 1))
    }

    /// "3700:390:10;3705:200:5": step, sum, count.
    pub fn encode(&self) -> String {
        self.buckets.iter().map(|(b, (s, n))| format!("{b}:{s}:{n}")).collect::<Vec<_>>().join(";")
    }

    pub fn decode(text: &str) -> Learned {
        let mut l = Learned::default();
        for part in text.split(';') {
            let mut it = part.split(':').map(|x| x.trim().parse::<u32>());
            if let (Some(Ok(b)), Some(Ok(s)), Some(Ok(n)), None) = (it.next(), it.next(), it.next(), it.next()) {
                if n > 0 && b <= u16::MAX as u32 && s <= n * 100 {
                    l.buckets.insert(b as u16 / STEP * STEP, (s, n.min(CAP)));
                }
            }
        }
        l
    }

    /// The learned curve: (voltage at the middle of each step, %), never going
    /// down as the voltage goes up (pool-adjacent-violators, weighted by count).
    pub fn points(&self) -> Vec<(f32, f32)> {
        let mut blocks: Vec<(f32, f32, f32)> = Vec::new(); // (weighted mv, weighted %, weight)
        let mut starts: Vec<usize> = Vec::new();
        let raw: Vec<(f32, f32, f32)> = self
            .buckets
            .iter()
            .map(|(b, (s, n))| (*b as f32 + (STEP as f32 - 1.0) / 2.0, *s as f32 / *n as f32, *n as f32))
            .collect();
        for (i, &(mv, p, w)) in raw.iter().enumerate() {
            blocks.push((mv * w, p * w, w));
            starts.push(i);
            while blocks.len() > 1 {
                let (a, b) = (blocks[blocks.len() - 2], blocks[blocks.len() - 1]);
                if a.1 / a.2 <= b.1 / b.2 {
                    break;
                }
                blocks.pop();
                starts.pop();
                let last = blocks.len() - 1;
                blocks[last] = (a.0 + b.0, a.1 + b.1, a.2 + b.2);
            }
        }
        // Each pooled block keeps every step's own voltage with the block's %.
        let mut out = Vec::with_capacity(raw.len());
        for (k, blk) in blocks.iter().enumerate() {
            let end = starts.get(k + 1).copied().unwrap_or(raw.len());
            for r in &raw[starts[k]..end] {
                out.push((r.0, blk.1 / blk.2));
            }
        }
        out
    }

    /// G HUB's percentage for `mv`, once enough steps were seen. Outside the
    /// learned range the standard curve's shape carries it on to 0 and 100.
    pub fn percent(&self, mv: u16) -> Option<u8> {
        if self.len() < MIN_BUCKETS {
            return None;
        }
        let pts = self.points();
        let (lo, hi) = (pts[0], pts[pts.len() - 1]);
        let v = mv as f32;
        let std = |v: f32| voltage_to_percent(v.round().clamp(0.0, u16::MAX as f32) as u16) as f32;
        let p = if v <= lo.0 {
            let s = std(lo.0);
            if s > 0.0 { lo.1 * std(v) / s } else { lo.1 }
        } else if v >= hi.0 {
            let s = std(hi.0);
            if s < 100.0 { hi.1 + (100.0 - hi.1) * (std(v) - s) / (100.0 - s) } else { hi.1 }
        } else {
            let i = pts.windows(2).position(|w| v <= w[1].0).unwrap_or(0);
            let (a, b) = (pts[i], pts[i + 1]);
            a.1 + (b.1 - a.1) * (v - a.0) / (b.0 - a.0)
        };
        Some(clamp_pct(p.round() as i32))
    }
}

/// Learned curves by device name (lower case, as in the reading's key).
pub type Store = HashMap<String, Learned>;

/// All learned curves as text: one "name<TAB>steps" line per device.
pub fn encode_store(store: &Store) -> String {
    let mut names: Vec<&String> = store.keys().collect();
    names.sort();
    names
        .into_iter()
        .map(|n| format!("{}\t{}", n.replace(['\t', '\n', '\r'], " "), store[n].encode()))
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn decode_store(text: &str) -> Store {
    text.lines()
        .filter_map(|line| {
            let (name, steps) = line.split_once('\t')?;
            let l = Learned::decode(steps);
            (!name.trim().is_empty() && l.len() > 0).then(|| (name.trim().to_string(), l))
        })
        .collect()
}

/// The percentage for a voltage: G HUB's learned curve when there is one,
/// the standard Li-ion curve otherwise.
pub fn percent(store: &Store, name: &str, mv: u16) -> u8 {
    percent_or(store, name, mv, voltage_to_percent)
}

/// The same with another curve before G HUB's is learned (a headset's own).
pub fn percent_or(store: &Store, name: &str, mv: u16, standard: impl Fn(u16) -> u8) -> u8 {
    store.get(&name.to_ascii_lowercase()).and_then(|l| l.percent(mv)).unwrap_or_else(|| standard(mv))
}

/// One line for the diagnostics report: the voltage, the % shown, and which
/// curve gave it.
pub fn describe(store: &Store, name: &str, mv: u16, charging: bool) -> String {
    describe_or(store, name, mv, charging, voltage_to_percent)
}

/// The same with another standard curve (a headset's own).
pub fn describe_or(store: &Store, name: &str, mv: u16, charging: bool, standard: impl Fn(u16) -> u8) -> String {
    let pct = percent_or(store, name, mv, standard);
    let state = if charging { ", charging" } else { "" };
    let curve = match store.get(&name.to_ascii_lowercase()) {
        Some(l) if l.len() >= MIN_BUCKETS => {
            let (lo, hi) = l.range().unwrap_or_default();
            format!("G HUB's curve, learned from {} readings between {lo} and {hi} mV", l.readings())
        }
        Some(l) => format!("standard curve, G HUB's still being learned ({} of {MIN_BUCKETS} steps)", l.len()),
        None => "standard curve".to_string(),
    };
    format!("{name}: {mv} mV{state} -> {pct}% ({curve})")
}

/// A voltage the receiver just gave, before G HUB's number is known.
#[derive(Clone, Debug, PartialEq)]
pub struct Sample {
    pub name: String,
    pub kind: Kind,
    pub mv: u16,
    pub charging: bool,
}

/// Pair each voltage with G HUB's percentage for the same device: same name
/// when the two agree, otherwise the only device of that kind on both sides.
/// Charging readings are left out (the voltage rises while charging).
pub fn pair(ghub: &[Reading], samples: &[Sample]) -> Vec<(String, u16, u8)> {
    let online = |r: &&Reading| matches!(r.status, Status::Online { charging: false, .. });
    let level = |r: &Reading| match r.status {
        Status::Online { level, .. } => level,
        Status::Offline | Status::Silent => 0,
    };
    let mut out = Vec::new();
    for s in samples.iter().filter(|s| !s.charging) {
        let key = format!("lg:{}", s.name.to_ascii_lowercase());
        let by_name = ghub.iter().find(|r| r.key == key);
        let by_kind = || {
            let same: Vec<&Reading> = ghub.iter().filter(|r| r.kind == s.kind).collect();
            let ours = samples.iter().filter(|o| o.kind == s.kind).count();
            (same.len() == 1 && ours == 1).then(|| same[0])
        };
        if let Some(r) = by_name.or_else(by_kind).filter(online) {
            out.push((s.name.to_ascii_lowercase(), s.mv, level(r)));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ghub(name: &str, kind: Kind, status: Status) -> Reading {
        Reading { key: format!("lg:{}", name.to_lowercase()), kind, name: name.into(), status, source: "Logitech G HUB", buds: None, check: None }
    }

    fn sample(name: &str, kind: Kind, mv: u16, charging: bool) -> Sample {
        Sample { name: name.into(), kind, mv, charging }
    }

    /// A made-up G HUB curve, more generous than the standard one in the middle.
    fn ghub_like(mv: u16) -> u8 {
        clamp_pct(((mv as i32 - 3550) * 100 / (4150 - 3550)).clamp(0, 100))
    }

    #[test]
    fn learns_and_matches_ghub() {
        let mut l = Learned::default();
        assert_eq!(l.percent(3700), None);
        for mv in (3600..=4100).step_by(7) {
            l.add(mv, ghub_like(mv));
        }
        assert!(l.len() >= MIN_BUCKETS);
        for mv in [3620, 3700, 3790, 3900, 4050] {
            let got = l.percent(mv).unwrap() as i32;
            assert!((got - ghub_like(mv) as i32).abs() <= 2, "{mv} mV: {got} vs {}", ghub_like(mv));
        }
        // 3700 mV: the standard curve says about 16%, G HUB-like says 25%.
        assert!(voltage_to_percent(3700) < 20);
    }

    #[test]
    fn needs_a_few_steps_first() {
        let mut l = Learned::default();
        for mv in [3700, 3705, 3710] {
            l.add(mv, 40);
        }
        assert_eq!(l.percent(3705), None);
        let store: Store = [("logitech pro wireless".to_string(), l)].into();
        assert_eq!(percent(&store, "Logitech PRO Wireless", 3705), voltage_to_percent(3705));
    }

    #[test]
    fn never_goes_down_as_voltage_rises() {
        let mut l = Learned::default();
        // A noisy dip (a load sag that G HUB smoothed away).
        for (mv, p) in [(3700, 40), (3710, 45), (3720, 38), (3730, 50), (3740, 52)] {
            l.add(mv, p);
        }
        let pts = l.points();
        assert!(pts.windows(2).all(|w| w[0].1 <= w[1].1));
        let mut last = 0;
        for mv in (3500..4250).step_by(3) {
            let p = l.percent(mv).unwrap();
            assert!(p >= last, "{mv} mV dropped to {p}");
            last = p;
        }
        assert_eq!(l.percent(4300), Some(100));
        assert_eq!(l.percent(3400), Some(0));
    }

    #[test]
    fn keeps_up_with_changes() {
        let mut l = Learned::default();
        for _ in 0..100 {
            l.add(3700, 20);
        }
        for _ in 0..100 {
            l.add(3700, 40);
        }
        let (s, n) = l.buckets[&3700];
        assert!(n <= CAP);
        assert!((s as f32 / n as f32) > 38.0);
    }

    #[test]
    fn saves_and_loads() {
        let mut l = Learned::default();
        for (mv, p) in [(3702, 39), (3702, 41), (3811, 60), (4020, 90)] {
            l.add(mv, p);
        }
        let text = l.encode();
        assert_eq!(text, "3700:80:2;3810:60:1;4020:90:1");
        assert_eq!(Learned::decode(&text), l);
        assert_eq!(l.range(), Some((3700, 4024)));
        assert_eq!(l.readings(), 4);
        // Damaged text is skipped, not trusted.
        assert_eq!(Learned::decode("x;3700:999:2;3705:40;3710:40:1:2").len(), 0);
    }

    #[test]
    fn store_round_trip() {
        let mut a = Learned::default();
        a.add(3700, 39);
        let mut b = Learned::default();
        b.add(3900, 75);
        b.add(3905, 76);
        let store: Store = [("logitech pro wireless".to_string(), a), ("logitech g305".to_string(), b)].into();
        let text = encode_store(&store);
        assert_eq!(text, "logitech g305\t3900:75:1;3905:76:1\nlogitech pro wireless\t3700:39:1");
        assert_eq!(decode_store(&text), store);
        assert!(decode_store("garbage\n\tx").is_empty());
        let line = describe(&store, "Logitech G305", 3902, false);
        assert!(line.contains("3902 mV") && line.contains("2 of 4"), "{line}");
    }

    #[test]
    fn pairs_voltage_with_ghub() {
        let g = [
            ghub("Logitech PRO WIRELESS", Kind::Mouse, Status::Online { level: 39, charging: false }),
            ghub("Logitech G915", Kind::Keyboard, Status::Online { level: 80, charging: true }),
        ];
        // Same name.
        let s = [sample("Logitech PRO Wireless", Kind::Mouse, 3690, false)];
        assert_eq!(pair(&g, &s), vec![("logitech pro wireless".into(), 3690, 39)]);
        // Different names, but the only mouse on both sides.
        let s = [sample("Logitech G Pro Wireless Gaming Mouse", Kind::Mouse, 3690, false)];
        assert_eq!(pair(&g, &s), vec![("logitech g pro wireless gaming mouse".into(), 3690, 39)]);
        // Charging on either side: nothing learned.
        assert!(pair(&g, &[sample("Logitech PRO Wireless", Kind::Mouse, 3690, true)]).is_empty());
        assert!(pair(&g, &[sample("Logitech G915", Kind::Keyboard, 3900, false)]).is_empty());
        // Two mice on our side and no name match: can't tell which is which.
        let s = [sample("Logitech A", Kind::Mouse, 3690, false), sample("Logitech B", Kind::Mouse, 3800, false)];
        assert!(pair(&g, &s).is_empty());
    }
}
