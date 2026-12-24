//! Time left on battery, learned from how fast each device has been draining.
//! Nothing is guessed until there is enough to go on: at least 2 points of
//! drop over at least 20 minutes, on battery the whole time.

use crate::i18n::trf;
use std::collections::VecDeque;

/// Samples from more use ago than this are forgotten, so the estimate follows recent use.
const WINDOW_SECS: f64 = 6.0 * 3600.0;
const MIN_SPAN_SECS: f64 = 20.0 * 60.0;
const MIN_DROP: f64 = 2.0;

/// Without a reading for longer than this, the device was off or the PC
/// asleep: that time isn't use, and neither is what the battery lost in it.
const GAP_SECS: f64 = 10.0 * 60.0;

#[derive(Default, Debug)]
pub struct Drain {
    /// (seconds of use, points used, level) since the first reading.
    samples: VecDeque<(f64, f64, u8)>,
    /// When the last reading was taken.
    last: f64,
}

impl Drain {
    /// Record a reading taken `t` seconds after some fixed start.
    pub fn push(&mut self, t: f64, level: u8, charging: bool) {
        if charging {
            self.samples.clear();
            return;
        }
        // Charged in between (or swapped batteries): start over.
        if self.samples.back().is_some_and(|&(_, _, last)| level > last.saturating_add(2)) {
            self.samples.clear();
        }
        let next = match self.samples.back() {
            Some(&(secs, used, last)) if t - self.last <= GAP_SECS => (secs + t - self.last, used + last as f64 - level as f64, level),
            Some(&(secs, used, _)) => (secs, used, level),
            None => (0.0, 0.0, level),
        };
        self.last = t;
        self.samples.push_back(next);
        while self.samples.front().is_some_and(|&(first, _, _)| next.0 - first > WINDOW_SECS) {
            self.samples.pop_front();
        }
    }

    /// Hours left at the current rate, if known.
    pub fn hours_left(&self) -> Option<f64> {
        let &(t0, used0, _) = self.samples.front()?;
        let &(t1, used1, level) = self.samples.back()?;
        let (span, drop) = (t1 - t0, used1 - used0);
        if span < MIN_SPAN_SECS || drop < MIN_DROP {
            return None;
        }
        let per_hour = drop / (span / 3600.0);
        Some((level as f64 / per_hour).min(999.0))
    }
}

/// "40 min", "14 h", "2 days": rounded to what makes sense.
pub fn amount(hours: f64) -> String {
    if hours < 1.0 {
        let min = ((hours * 60.0 / 5.0).round() * 5.0).max(5.0) as u32;
        trf("{} min", &[&min])
    } else if hours < 48.0 {
        trf("{} h", &[&(hours.round() as u32)])
    } else {
        trf("{} days", &[&((hours / 24.0).round() as u32)])
    }
}

/// "About 14 h left", "About 40 min left", "About 2 days left".
pub fn left_text(hours: f64) -> String {
    trf("About {} left", &[&amount(hours)])
}

/// "About 3 h", "About 40 min", "About 2 days".
pub fn duration_text(hours: f64) -> String {
    trf("About {}", &[&amount(hours)])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// On battery from `from` to `to` percent, read every 5 minutes for `min` minutes.
    fn use_it(d: &mut Drain, start: f64, min: u32, from: u8, to: u8) {
        for m in (0..=min).step_by(5) {
            let level = from as f64 - (from - to) as f64 * m as f64 / min as f64;
            d.push(start + m as f64 * 60.0, level.round() as u8, false);
        }
    }

    #[test]
    fn a_break_is_not_use() {
        let mut d = Drain::default();
        use_it(&mut d, 0.0, 60, 80, 70);
        assert!((d.hours_left().unwrap() - 7.0).abs() < 0.01);
        // Off for 4 hours, then back on.
        d.push(5.0 * 3600.0, 70, false);
        assert!((d.hours_left().unwrap() - 7.0).abs() < 0.01, "{:?}", d.hours_left());
        // What it lost on standby isn't use either.
        d.push(8.0 * 3600.0, 65, false);
        assert!((d.hours_left().unwrap() - 6.5).abs() < 0.01, "{:?}", d.hours_left());
        use_it(&mut d, 8.0 * 3600.0, 60, 65, 55);
        assert!((d.hours_left().unwrap() - 5.5).abs() < 0.01, "{:?}", d.hours_left());
    }

    #[test]
    fn learns_a_rate() {
        let mut d = Drain::default();
        d.push(0.0, 80, false);
        assert_eq!(d.hours_left(), None);
        d.push(600.0, 79, false);
        assert_eq!(d.hours_left(), None, "too soon");
        // 4 points in an hour: 76% lasts 19 h.
        use_it(&mut d, 600.0, 50, 79, 76);
        let h = d.hours_left().unwrap();
        assert!((h - 19.0).abs() < 0.01, "{h}");
        assert_eq!(left_text(h), "About 19 h left");
    }

    #[test]
    fn charging_and_recharges_reset() {
        let mut d = Drain::default();
        use_it(&mut d, 0.0, 60, 50, 40);
        assert!(d.hours_left().is_some());
        d.push(3700.0, 41, true);
        assert_eq!(d.hours_left(), None);
        use_it(&mut d, 3700.0, 60, 30, 20);
        assert!(d.hours_left().is_some());
        d.push(7400.0, 90, false); // new battery
        assert_eq!(d.hours_left(), None);
    }

    #[test]
    fn old_samples_drop_out() {
        let mut d = Drain::default();
        // An hour of heavy use, then 6 of light use: only those count.
        use_it(&mut d, 0.0, 60, 90, 60);
        use_it(&mut d, 3600.0, 365, 60, 54);
        assert!(d.hours_left().unwrap() > 50.0, "{:?}", d.hours_left());
    }

    #[test]
    fn texts() {
        assert_eq!(left_text(0.6), "About 35 min left");
        assert_eq!(left_text(0.01), "About 5 min left");
        assert_eq!(left_text(13.6), "About 14 h left");
        assert_eq!(left_text(70.0), "About 3 days left");
        assert_eq!(duration_text(13.6), "About 14 h");
        crate::i18n::speak("fr");
        assert_eq!(left_text(13.6), "Encore environ 14 h");
        assert_eq!(duration_text(70.0), "Environ 3 jours");
    }
}
