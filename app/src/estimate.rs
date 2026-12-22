//! Time left on battery, learned from how fast each device has been draining.
//! Nothing is guessed until there is enough to go on: at least 2 points of
//! drop over at least 20 minutes, on battery the whole time.

use crate::i18n::trf;
use std::collections::VecDeque;

/// Samples older than this are forgotten, so the estimate follows recent use.
const WINDOW_SECS: f64 = 6.0 * 3600.0;
const MIN_SPAN_SECS: f64 = 20.0 * 60.0;
const MIN_DROP: f64 = 2.0;

#[derive(Default, Debug)]
pub struct Drain {
    samples: VecDeque<(f64, u8)>,
}

impl Drain {
    /// Record a reading taken `t` seconds after some fixed start.
    pub fn push(&mut self, t: f64, level: u8, charging: bool) {
        if charging {
            self.samples.clear();
            return;
        }
        // Charged in between (or swapped batteries): start over.
        if self.samples.back().is_some_and(|&(_, last)| level > last.saturating_add(2)) {
            self.samples.clear();
        }
        self.samples.push_back((t, level));
        while self.samples.front().is_some_and(|&(t0, _)| t - t0 > WINDOW_SECS) {
            self.samples.pop_front();
        }
    }

    /// Hours left at the current rate, if known.
    pub fn hours_left(&self) -> Option<f64> {
        let &(t0, l0) = self.samples.front()?;
        let &(t1, l1) = self.samples.back()?;
        let span = t1 - t0;
        let drop = l0 as f64 - l1 as f64;
        if span < MIN_SPAN_SECS || drop < MIN_DROP {
            return None;
        }
        let per_hour = drop / (span / 3600.0);
        Some((l1 as f64 / per_hour).min(999.0))
    }
}

/// "40 min", "14 h", "2 days": rounded to what makes sense.
pub fn amount(hours: f64) -> String {
    if hours < 1.0 {
        let min = ((hours * 60.0 / 5.0).round() * 5.0).max(5.0) as u32;
        format!("{min} min")
    } else if hours < 48.0 {
        format!("{} h", hours.round() as u32)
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

    #[test]
    fn learns_a_rate() {
        let mut d = Drain::default();
        d.push(0.0, 80, false);
        assert_eq!(d.hours_left(), None);
        d.push(600.0, 79, false);
        assert_eq!(d.hours_left(), None, "too soon");
        // 4 points in an hour: 76% lasts 19 h.
        d.push(3600.0, 76, false);
        let h = d.hours_left().unwrap();
        assert!((h - 19.0).abs() < 0.01, "{h}");
        assert_eq!(left_text(h), "About 19 h left");
    }

    #[test]
    fn charging_and_recharges_reset() {
        let mut d = Drain::default();
        d.push(0.0, 50, false);
        d.push(3600.0, 40, false);
        assert!(d.hours_left().is_some());
        d.push(3700.0, 41, true);
        assert_eq!(d.hours_left(), None);
        d.push(0.0, 30, false);
        d.push(3600.0, 20, false);
        d.push(3700.0, 90, false); // new battery
        assert_eq!(d.hours_left(), None);
    }

    #[test]
    fn old_samples_drop_out() {
        let mut d = Drain::default();
        d.push(0.0, 90, false);
        d.push(7.0 * 3600.0, 60, false);
        // The first sample is past the window: only one left, no estimate.
        assert_eq!(d.hours_left(), None);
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
