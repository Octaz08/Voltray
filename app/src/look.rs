//! App-wide choices from "Make it yours" and the hub's other pages: how the
//! taskbar icons look, the theme, the panel, the order of the devices, and
//! the quiet and reminder options. Plain data, tested on any OS; saved as
//! values in HKCU\Software\Voltray (see `load` and `save`).

use crate::i18n::{tr, Language};

/// How each device shows on the taskbar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TrayStyle {
    /// The device above the number (the default before 0.19).
    Number,
    /// The level as a ring, the device inside (the default).
    Ring,
    /// The same device above a thin level bar.
    Bar,
    /// One icon for the lowest device, "+2" for the others.
    One,
}

/// How big the device picture is inside each taskbar icon. Windows sets the
/// size of the icon itself; this changes how the picture and the level share it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IconSize {
    Small,
    Medium,
    Large,
}

pub const ICON_SIZES: [IconSize; 3] = [IconSize::Small, IconSize::Medium, IconSize::Large];

impl IconSize {
    pub fn label(self) -> &'static str {
        match self {
            IconSize::Small => tr("Small"),
            IconSize::Medium => tr("Medium"),
            IconSize::Large => tr("Large"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Colours {
    /// White, amber when low, red when very low, green while charging.
    Battery,
    /// Each device's own colour; amber, red and green still win.
    Device,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Theme {
    System,
    Light,
    Dark,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelStyle {
    Detailed,
    Compact,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortBy {
    /// Lowest first, the ones that are off last.
    Urgent,
    Name,
    /// The order the user dragged the cards into.
    Mine,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub tray: TrayStyle,
    pub icon_size: IconSize,
    pub colours: Colours,
    pub theme: Theme,
    pub panel: PanelStyle,
    pub sort: SortBy,
    /// The user's order (device keys), for `SortBy::Mine`.
    pub order: Vec<String>,
    /// Alerts wait while a game fills the screen, unless a device is about to die.
    pub quiet_games: bool,
    /// One reminder at 22:00 for anything that won't last tomorrow.
    pub evening: bool,
    /// New versions: off, a notification with Update now, or installed by itself.
    pub updates: Updates,
    /// "Charge reminder when a game starts": a card listing what's under
    /// `start_below` when a game comes in front.
    pub start_reminder: bool,
    pub start_below: u8,
    /// A one-off reminder ("Remind me at 22:00"), in minutes since 1970, UTC.
    pub remind_at: Option<u32>,
    /// The app's language: Windows' (the default) or one of `langs::LANGS`.
    pub language: Language,
}

impl Default for Look {
    fn default() -> Look {
        Look {
            tray: TrayStyle::Ring,
            icon_size: IconSize::Medium,
            colours: Colours::Battery,
            theme: Theme::System,
            panel: PanelStyle::Detailed,
            sort: SortBy::Urgent,
            order: Vec::new(),
            quiet_games: true,
            evening: false,
            updates: Updates::Off,
            start_reminder: false,
            start_below: START_BELOW,
            remind_at: None,
            language: Language::Windows,
        }
    }
}

/// The charge reminder's level when a game starts, unless the user moves it.
pub const START_BELOW: u8 = 30;

/// New versions, once a day from GitHub's releases.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Updates {
    /// Nothing is asked of GitHub.
    Off,
    /// A notification (and a banner in the main window) with Update now.
    Ask,
    /// Installed by itself when no game fills the screen, then a notification.
    Auto,
}

pub const UPDATES: [Updates; 3] = [Updates::Off, Updates::Ask, Updates::Auto];

impl Updates {
    pub fn on(self) -> bool {
        self != Updates::Off
    }

    pub fn label(self) -> &'static str {
        match self {
            Updates::Off => tr("Off"),
            Updates::Ask => tr("Ask me"),
            Updates::Auto => tr("Automatic"),
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            Updates::Off => tr("Voltray doesn't look for new versions."),
            Updates::Ask => tr("Once a day, from GitHub. Nothing installs until you choose."),
            Updates::Auto => tr("Once a day, from GitHub. Installs by itself, never during a game."),
        }
    }
}

/// In the order they're offered.
pub const TRAY_STYLES: [TrayStyle; 4] = [TrayStyle::Ring, TrayStyle::Bar, TrayStyle::Number, TrayStyle::One];
/// In the order of their saved numbers, which never changes.
const TRAY_SAVED: [TrayStyle; 4] = [TrayStyle::Number, TrayStyle::Ring, TrayStyle::Bar, TrayStyle::One];

impl TrayStyle {
    pub fn title(self) -> &'static str {
        match self {
            TrayStyle::Number => tr("Icon and number"),
            TrayStyle::Ring => tr("Ring"),
            TrayStyle::Bar => tr("Icon and bar"),
            TrayStyle::One => tr("Just one icon"),
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            TrayStyle::Number => tr("The exact number, always in sight."),
            TrayStyle::Ring => tr("The level as a ring, the device inside."),
            TrayStyle::Bar => tr("Calmer. Point at it for the number."),
            TrayStyle::One => tr("Shows the lowest device. Click for the rest."),
        }
    }
}

impl SortBy {
    pub fn label(self) -> &'static str {
        match self {
            SortBy::Urgent => tr("most urgent"),
            SortBy::Name => tr("name"),
            SortBy::Mine => tr("your order"),
        }
    }
}

/// The saved values: (registry name, value). Text values go apart (`ORDER`).
pub const ORDER: &str = "Order";

fn pick<T: Copy>(all: &[T], v: Option<u32>, default: T) -> T {
    v.and_then(|i| all.get(i as usize).copied()).unwrap_or(default)
}

impl Look {
    /// From saved values; anything missing or unknown keeps its default.
    pub fn from_values(get: impl Fn(&str) -> Option<u32>, order: Option<String>) -> Look {
        let d = Look::default();
        let flag = |name: &str, default: bool| get(name).map_or(default, |v| v != 0);
        Look {
            tray: pick(&TRAY_SAVED, get("TrayStyle"), d.tray),
            icon_size: pick(&ICON_SIZES, get("IconSize"), d.icon_size),
            colours: pick(&[Colours::Battery, Colours::Device], get("TrayColours"), d.colours),
            theme: pick(&[Theme::System, Theme::Light, Theme::Dark], get("Theme"), d.theme),
            panel: pick(&[PanelStyle::Detailed, PanelStyle::Compact], get("PanelStyle"), d.panel),
            sort: pick(&[SortBy::Urgent, SortBy::Name, SortBy::Mine], get("SortBy"), d.sort),
            order: parse_order(order.as_deref().unwrap_or("")),
            quiet_games: flag("QuietInGames", d.quiet_games),
            evening: flag("EveningCheck", d.evening),
            // 0.17 and before saved 1 for "Look for new versions": Ask me.
            updates: pick(&UPDATES, get("CheckUpdates"), d.updates),
            start_reminder: flag("StartReminder", d.start_reminder),
            start_below: get("StartReminderBelow").filter(|v| (5..=50).contains(v)).map_or(d.start_below, |v| v as u8),
            remind_at: get("RemindAt").filter(|&t| t > 0),
            language: Language::from_code(get("Language").unwrap_or(0)),
        }
    }

    pub fn values(&self) -> Vec<(&'static str, u32)> {
        let idx = |found: Option<usize>| found.unwrap_or(0) as u32;
        vec![
            ("TrayStyle", idx(TRAY_SAVED.iter().position(|s| *s == self.tray))),
            ("IconSize", idx(ICON_SIZES.iter().position(|s| *s == self.icon_size))),
            ("TrayColours", (self.colours == Colours::Device) as u32),
            ("Theme", idx([Theme::System, Theme::Light, Theme::Dark].iter().position(|t| *t == self.theme))),
            ("PanelStyle", (self.panel == PanelStyle::Compact) as u32),
            ("SortBy", idx([SortBy::Urgent, SortBy::Name, SortBy::Mine].iter().position(|s| *s == self.sort))),
            ("QuietInGames", self.quiet_games as u32),
            ("EveningCheck", self.evening as u32),
            ("CheckUpdates", UPDATES.iter().position(|u| *u == self.updates).unwrap_or(0) as u32),
            ("StartReminder", self.start_reminder as u32),
            ("StartReminderBelow", self.start_below as u32),
            ("RemindAt", self.remind_at.unwrap_or(0)),
            ("Language", self.language.code()),
        ]
    }

    pub fn order_text(&self) -> String {
        self.order.join("\n")
    }

    /// Dark or light for the app's own windows, given what Windows uses for apps.
    pub fn dark(&self, windows_light: bool) -> bool {
        match self.theme {
            Theme::System => !windows_light,
            Theme::Light => false,
            Theme::Dark => true,
        }
    }

    /// Move `key` to sit where `before` is (or last when None), in the user's
    /// order. Devices not in the order yet are added as `shown` lists them.
    pub fn reorder(&mut self, shown: &[String], key: &str, before: Option<&str>) {
        let mut order: Vec<String> = shown.to_vec();
        order.retain(|k| k != key);
        let at = before.and_then(|b| order.iter().position(|k| k == b)).unwrap_or(order.len());
        order.insert(at, key.to_string());
        // Keep devices that aren't connected now where they were.
        for k in &self.order {
            if !order.contains(k) {
                order.push(k.clone());
            }
        }
        order.truncate(64);
        self.order = order;
        self.sort = SortBy::Mine;
    }
}

fn parse_order(s: &str) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    for k in s.lines().map(str::trim).filter(|k| !k.is_empty() && k.len() <= 200) {
        if !v.iter().any(|x| x == k) {
            v.push(k.to_string());
        }
    }
    v.truncate(64);
    v
}

#[cfg(windows)]
pub fn load() -> Look {
    let mut look = Look::from_values(crate::winutil::get_setting, crate::winutil::get_text(ORDER));
    if crate::store::packaged() {
        // The Store does the updates.
        look.updates = Updates::Off;
    }
    look
}

#[cfg(windows)]
pub fn save(look: &Look) {
    for (name, v) in look.values() {
        crate::winutil::set_setting(name, v);
    }
    crate::winutil::set_text(ORDER, &look.order_text());
}

/// Minutes since 1970 (UTC) of the next `hour`:00 local time after `now`.
pub fn next_local(now: u32, tz: i32, hour: u32) -> u32 {
    let local = now as i64 + tz as i64;
    let day = local.div_euclid(1440);
    let mut at = day * 1440 + hour as i64 * 60;
    if at <= local {
        at += 1440;
    }
    (at - tz as i64).max(0) as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn saved_and_loaded() {
        let mut l = Look { tray: TrayStyle::Bar, icon_size: IconSize::Large, colours: Colours::Device, theme: Theme::Dark, ..Look::default() };
        l.panel = PanelStyle::Compact;
        l.evening = true;
        l.quiet_games = false;
        l.remind_at = Some(29_000_000);
        l.updates = Updates::Auto;
        l.start_reminder = true;
        l.start_below = 25;
        l.language = Language::Own(1);
        l.reorder(&["a".into(), "b".into(), "c".into()], "c", Some("a"));
        assert_eq!(l.order, ["c", "a", "b"]);
        assert_eq!(l.sort, SortBy::Mine);
        let values: HashMap<&str, u32> = l.values().into_iter().collect();
        let back = Look::from_values(|n| values.get(n).copied(), Some(l.order_text()));
        assert_eq!(back, l);
        // Nothing saved: the defaults (quiet in games on, the rest off).
        let d = Look::from_values(|_| None, None);
        assert_eq!(d, Look::default());
        assert!(d.quiet_games && !d.evening && !d.updates.on() && !d.start_reminder);
        assert_eq!(d.start_below, 30);
        // 0.17 saved "Look for new versions" as 1: now "Ask me".
        assert_eq!(Look::from_values(|n| (n == "CheckUpdates").then_some(1), None).updates, Updates::Ask);
        assert_eq!(Look::from_values(|n| (n == "StartReminderBelow").then_some(200), None).start_below, 30);
        // Out of range: default.
        assert_eq!(Look::from_values(|n| (n == "TrayStyle").then_some(9), None).tray, TrayStyle::Ring);
        // Whoever has the number saved keeps it.
        assert_eq!(Look::from_values(|n| (n == "TrayStyle").then_some(0), None).tray, TrayStyle::Number);
        assert_eq!(Look::from_values(|n| (n == "IconSize").then_some(7), None).icon_size, IconSize::Medium);
    }

    #[test]
    fn reorder_keeps_devices_that_are_away() {
        let mut l = Look { order: vec!["x".into(), "a".into(), "b".into()], ..Look::default() };
        l.reorder(&["a".into(), "b".into()], "a", None);
        assert_eq!(l.order, ["b", "a", "x"]);
        assert_eq!(parse_order("a\n\nb\na\n"), ["a", "b"]);
    }

    #[test]
    fn theme_and_times() {
        assert!(Look::default().dark(false));
        assert!(!Look::default().dark(true));
        assert!(Look { theme: Theme::Dark, ..Look::default() }.dark(true));
        // 21:20 UTC, UTC+1 = 22:20 local: next 22:00 local is tomorrow, 21:00 UTC.
        let now = 29_000_000;
        assert_eq!(next_local(now, 60, 22), now - 20 + 1440);
        assert_eq!(next_local(now, 0, 22), now + 40);
    }
}
