//! "Start with Windows": what the app, the setup that downloads and the
//! versioned setup all read the same way, under Voltray's name and under its
//! first name, Battery Tray. Plain Rust, shared with the app.

/// What Windows and the app remember about one name.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Seen {
    /// There's an entry in HKCU\…\CurrentVersion\Run.
    pub entry: bool,
    /// It was switched off in Settings > Apps > Startup, or in Task Manager.
    pub disabled: bool,
    /// The app, or a setup, already applied a choice (`AutostartDefaultApplied`).
    pub chosen: bool,
}

impl Seen {
    /// On, off, or never decided.
    pub fn choice(self) -> Option<bool> {
        if self.entry {
            Some(!self.disabled)
        } else {
            self.chosen.then_some(false)
        }
    }
}

/// How the box starts: as it was on this PC, else ticked.
pub fn ticked(voltray: Seen, battery_tray: Seen) -> bool {
    voltray.choice().or(battery_tray.choice()).unwrap_or(true)
}

/// What the app carries over from Battery Tray at its first start: nothing if
/// Voltray's setup already asked, or if Battery Tray never decided.
pub fn carried(voltray: Seen, battery_tray: Seen) -> Option<bool> {
    if voltray.choice().is_some() {
        return None;
    }
    battery_tray.choice()
}

#[cfg(test)]
mod tests {
    use super::*;

    const NEVER: Seen = Seen { entry: false, disabled: false, chosen: false };
    const ON: Seen = Seen { entry: true, disabled: false, chosen: true };
    const OFF: Seen = Seen { entry: false, disabled: false, chosen: true };
    const OFF_IN_WINDOWS: Seen = Seen { entry: true, disabled: true, chosen: true };

    #[test]
    fn a_new_pc_starts_ticked() {
        assert!(ticked(NEVER, NEVER));
        assert_eq!(carried(NEVER, NEVER), None);
    }

    #[test]
    fn battery_trays_choice_is_kept() {
        for (old, on) in [(ON, true), (OFF, false), (OFF_IN_WINDOWS, false)] {
            assert_eq!(ticked(NEVER, old), on, "{old:?}");
            assert_eq!(carried(NEVER, old), Some(on), "{old:?}");
        }
    }

    #[test]
    fn voltrays_own_choice_wins() {
        assert!(!ticked(OFF, ON));
        assert!(!ticked(OFF_IN_WINDOWS, ON));
        assert!(ticked(ON, OFF));
        // The setup asked just before the first start: the app leaves it alone.
        assert_eq!(carried(ON, OFF), None);
        assert_eq!(carried(OFF, ON), None);
    }
}
