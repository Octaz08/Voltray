//! Devices that don't say they charge (Bluetooth, learned ones, a few
//! dongles): it's guessed from the level going up while they're on.

use std::collections::HashMap;
use std::time::{Duration, Instant};

/// A device that is guessed to charge is shown so until its level stops
/// going up for this long.
pub const GUESS_FOR: Duration = Duration::from_secs(40 * 60);
/// Without a reading for longer than this, the PC was asleep: what the level
/// did meanwhile says nothing about now.
const GAP: Duration = Duration::from_secs(10 * 60);
/// A level that wobbles by a point isn't charging.
const RISE: u8 = 2;

#[derive(Debug)]
struct Track {
    /// The lowest level since it came on, or since it last stopped charging.
    low: u8,
    last: u8,
    /// When it was last read.
    at: Instant,
    /// When the level last went up, while it's guessed to charge.
    since: Option<Instant>,
}

/// What each device's level has done since it came on.
#[derive(Default, Debug)]
pub struct Guess(HashMap<String, Track>);

impl Guess {
    /// A level read from a device that's on. True: it looks like it charges.
    pub fn read(&mut self, key: &str, level: u8, now: Instant) -> bool {
        if self.0.get(key).is_some_and(|t| now.duration_since(t.at) > GAP) {
            self.forget(key);
        }
        let t = self.0.entry(key.to_string()).or_insert(Track { low: level, last: level, at: now, since: None });
        t.at = now;
        if level < t.last {
            t.since = None;
            t.low = t.low.min(level);
        } else if level > t.last && (t.since.is_some() || level >= t.low.saturating_add(RISE)) {
            t.since = Some(now);
        }
        if t.since.is_some_and(|s| now.duration_since(s) >= GUESS_FOR) {
            t.since = None;
            t.low = level;
        }
        t.last = level;
        t.since.is_some()
    }

    /// It's off, or it says by itself whether it charges. A level that is
    /// higher when it comes back was charged meanwhile: it isn't charging now.
    pub fn forget(&mut self, key: &str) {
        self.0.remove(key);
    }

    /// Forget the devices that aren't in the list any more: most are left out
    /// of it when they're off.
    pub fn keep(&mut self, listed: impl Fn(&str) -> bool) {
        self.0.retain(|key, _| listed(key));
    }

    pub fn guessed(&self, key: &str) -> bool {
        self.0.get(key).is_some_and(|t| t.since.is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN: Duration = Duration::from_secs(60);

    #[test]
    fn charged_while_off_is_not_charging() {
        let (mut g, now) = (Guess::default(), Instant::now());
        assert!(!g.read("h", 40, now));
        g.forget("h");
        assert!(!g.read("h", 90, now + 600 * MIN));
        assert!(!g.guessed("h"));
        // Off, and not in the list at all.
        g.keep(|k| k != "h");
        assert!(!g.read("h", 95, now + 601 * MIN));
        g.keep(|k| k == "h");
        assert!(g.read("h", 97, now + 602 * MIN), "still in the list: nothing forgotten");
        // The PC slept while it charged.
        assert!(!g.read("h", 100, now + 700 * MIN));
        // Voltray just started: there's nothing to compare with.
        assert!(!Guess::default().read("h", 95, now));
    }

    #[test]
    fn a_wobble_is_not_charging() {
        let (mut g, now) = (Guess::default(), Instant::now());
        for (i, l) in [16, 17, 16, 17, 16, 15, 16, 15].into_iter().enumerate() {
            assert!(!g.read("h", l, now + i as u32 * MIN), "{l}%");
        }
    }

    #[test]
    fn a_level_that_keeps_going_up_is_charging() {
        let (mut g, now) = (Guess::default(), Instant::now());
        assert!(!g.read("h", 50, now));
        assert!(!g.read("h", 51, now + 2 * MIN));
        assert!(g.read("h", 52, now + 4 * MIN));
        for m in 5..40 {
            assert!(g.read("h", 52, now + m * MIN), "still, between two steps");
        }
        for m in 40..80 {
            assert!(g.read("h", 53, now + m * MIN));
        }
        assert!(!g.read("h", 53, now + 80 * MIN), "stopped going up");
        assert!(g.read("h", 60, now + 81 * MIN), "one big step is enough");
        assert!(!g.read("h", 59, now + 82 * MIN), "unplugged");
    }
}
