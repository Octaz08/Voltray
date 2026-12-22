//! The in-game overlay: what it shows, when, and where. Plain logic, tested
//! on any OS. The window is in overlay.rs, the drawing in overlay_draw.rs.
//!
//! It shows only while a game fills a screen (you can't see the taskbar then):
//! a short alert when a device gets low, or the levels always on screen.

use crate::estimate::left_text;
use crate::i18n::{pct, tr, trf};
use crate::model::Kind;
use std::collections::HashMap;

/// Red alert at or below this level. Orange is the taskbar's amber level
/// (`--low`, 20% by default), so both always agree.
pub const RED_AT: u8 = 10;
/// How long an alert stays on screen, sliding in and out included.
pub const ALERT_SECS: f32 = 10.0;
/// Slide in, and slide out.
pub const SLIDE_SECS: f32 = 0.3;
/// The red alert's pulse: when it starts, and how long it lasts.
pub const PULSE_START: f32 = 0.35;
pub const PULSE_SECS: f32 = 0.7;
/// An alert fires again only after the level went this far back up (or the
/// device charged), so a reading that wobbles around the line doesn't repeat it.
const REARM: u8 = 3;
/// Programs remembered under Games, newest first.
const MAX_GAMES: usize = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    /// The ring and the percentage.
    Minimal,
    /// Name, percentage, time left.
    Detailed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    /// For 10 seconds, when a device gets to orange, then to red.
    Alert,
    /// Always on screen while a game is in front.
    Always,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Corner {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl Corner {
    pub const ALL: [Corner; 4] = [Corner::TopLeft, Corner::TopRight, Corner::BottomLeft, Corner::BottomRight];

    pub fn label(self) -> &'static str {
        match self {
            Corner::TopLeft => tr("Top left"),
            Corner::TopRight => tr("Top right"),
            Corner::BottomLeft => tr("Bottom left"),
            Corner::BottomRight => tr("Bottom right"),
        }
    }

    pub fn left(self) -> bool {
        matches!(self, Corner::TopLeft | Corner::BottomLeft)
    }

    pub fn top(self) -> bool {
        matches!(self, Corner::TopLeft | Corner::TopRight)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    /// The screen the game is on (follows it).
    WithGame,
    /// The main screen.
    Main,
    /// Screen N, numbered as in Windows Settings > Display.
    Number(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Size {
    Small,
    Medium,
    Large,
}

impl Size {
    pub const ALL: [Size; 3] = [Size::Small, Size::Medium, Size::Large];

    pub fn factor(self) -> f32 {
        match self {
            Size::Small => 0.85,
            Size::Medium => 1.0,
            Size::Large => 1.2,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Size::Small => tr("Small"),
            Size::Medium => tr("Medium"),
            Size::Large => tr("Large"),
        }
    }
}

/// Everything the user can choose. Saved under HKCU\Software\Voltray as
/// the numbers and texts of `values` (overlay.rs reads and writes them).
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// "Show batteries in games". Off until the user turns it on.
    pub on: bool,
    pub style: Style,
    pub when: When,
    pub corner: Corner,
    pub screen: Screen,
    pub size: Size,
    /// Leave the overlay out of streams, recordings and screenshots.
    pub hide_from_capture: bool,
    /// A sound with the red alert.
    pub sound: bool,
    /// Programs found as games, newest first, lower-case file names (they
    /// stay on this PC: nothing about them is ever sent).
    pub games: Vec<String>,
    /// Programs the user unticked under Games.
    pub skipped: Vec<String>,
    /// Devices the user unticked. Every other device is ticked, so one that
    /// connects for the first time starts ticked.
    pub unticked: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            on: false,
            style: Style::Detailed,
            when: When::Alert,
            corner: Corner::TopLeft,
            screen: Screen::WithGame,
            size: Size::Medium,
            hide_from_capture: false,
            sound: false,
            games: Vec::new(),
            skipped: Vec::new(),
            unticked: Vec::new(),
        }
    }
}

/// Registry value names: numbers, then lists (one entry per line).
pub const NUM_KEYS: [&str; 8] =
    ["OverlayOn", "OverlayStyle", "OverlayWhen", "OverlayCorner", "OverlayScreen", "OverlaySize", "OverlayHideCapture", "OverlaySound"];
pub const LIST_KEYS: [&str; 3] = ["OverlayGames", "OverlaySkip", "OverlayUnticked"];

impl Settings {
    /// The saved numbers, in `NUM_KEYS` order.
    pub fn numbers(&self) -> [u32; 8] {
        [
            self.on as u32,
            (self.style == Style::Minimal) as u32,
            (self.when == When::Always) as u32,
            Corner::ALL.iter().position(|&c| c == self.corner).unwrap_or(0) as u32,
            match self.screen {
                Screen::WithGame => 0,
                Screen::Main => 1,
                Screen::Number(n) => 100 + n.min(1000),
            },
            Size::ALL.iter().position(|&s| s == self.size).unwrap_or(1) as u32,
            self.hide_from_capture as u32,
            self.sound as u32,
        ]
    }

    /// The saved lists, in `LIST_KEYS` order.
    pub fn lists(&self) -> [String; 3] {
        [self.games.join("\n"), self.skipped.join("\n"), self.unticked.join("\n")]
    }

    /// Settings from saved values; anything missing or unknown keeps its default.
    pub fn from_saved(num: impl Fn(&str) -> Option<u32>, text: impl Fn(&str) -> Option<String>) -> Settings {
        let d = Settings::default();
        let n = |i: usize| num(NUM_KEYS[i]);
        let list = |i: usize| -> Vec<String> {
            text(LIST_KEYS[i]).map(|t| t.lines().map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect()).unwrap_or_default()
        };
        Settings {
            on: n(0).map_or(d.on, |v| v != 0),
            style: match n(1) {
                Some(1) => Style::Minimal,
                Some(0) => Style::Detailed,
                _ => d.style,
            },
            when: match n(2) {
                Some(1) => When::Always,
                Some(0) => When::Alert,
                _ => d.when,
            },
            corner: n(3).and_then(|v| Corner::ALL.get(v as usize).copied()).unwrap_or(d.corner),
            screen: match n(4) {
                Some(0) => Screen::WithGame,
                Some(1) => Screen::Main,
                Some(v) if v > 100 => Screen::Number(v - 100),
                _ => d.screen,
            },
            size: n(5).and_then(|v| Size::ALL.get(v as usize).copied()).unwrap_or(d.size),
            hide_from_capture: n(6).map_or(d.hide_from_capture, |v| v != 0),
            sound: n(7).map_or(d.sound, |v| v != 0),
            // A program found before it was known not to be a game goes.
            games: list(0).into_iter().filter(|g| !never_a_game(g, "")).collect(),
            skipped: list(1),
            unticked: list(2),
        }
    }

    pub fn ticked(&self, key: &str) -> bool {
        !self.unticked.iter().any(|k| k == key)
    }

    pub fn toggle_device(&mut self, key: &str) {
        toggle(&mut self.unticked, key);
    }

    pub fn skipped(&self, exe: &str) -> bool {
        self.skipped.iter().any(|e| e == exe)
    }

    pub fn toggle_game(&mut self, exe: &str) {
        toggle(&mut self.skipped, exe);
    }

    /// Remember a program found as a game, newest first. True if the list changed.
    pub fn found_game(&mut self, exe: &str) -> bool {
        if self.games.first().is_some_and(|g| g == exe) {
            return false;
        }
        self.games.retain(|g| g != exe);
        self.games.insert(0, exe.to_string());
        self.games.truncate(MAX_GAMES);
        true
    }
}

fn toggle(list: &mut Vec<String>, item: &str) {
    if list.iter().any(|k| k == item) {
        list.retain(|k| k != item);
    } else {
        list.push(item.to_string());
    }
}

/// A device as the overlay sees it.
#[derive(Clone, Debug, PartialEq)]
pub struct Device {
    pub key: String,
    pub kind: Kind,
    pub name: String,
    /// None while the device is off or asleep.
    pub level: Option<u8>,
    pub charging: bool,
    /// "About 3 h left", when known.
    pub left: Option<String>,
    /// Orange at or below this level: the device's own warning level.
    pub low: u8,
}

/// Made-up devices for previews when none answers.
pub fn sample_devices() -> Vec<Device> {
    let d = |key: &str, kind, name: &str, level, charging, left: Option<&str>| Device {
        key: key.into(),
        kind,
        name: name.into(),
        level: Some(level),
        charging,
        left: left.map(String::from),
        low: 20,
    };
    vec![
        d("sample:h", Kind::Headset, Kind::Headset.label(), 80, false, Some(&left_text(14.0))),
        d("sample:m", Kind::Mouse, Kind::Mouse.label(), 18, false, Some(&left_text(0.67))),
        d("sample:c", Kind::Controller, Kind::Controller.label(), 61, true, None),
    ]
}

/// Colour means state, as on the taskbar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Normal,
    Orange,
    Red,
    Charging,
    /// The charge reminder: a note, not an alarm.
    Info,
}

pub fn tone(level: u8, charging: bool, low: u8) -> Tone {
    if charging {
        Tone::Charging
    } else if level <= RED_AT.min(low) {
        Tone::Red
    } else if level <= low {
        Tone::Orange
    } else {
        Tone::Normal
    }
}

pub fn tone_rgb(t: Tone) -> [u8; 3] {
    match t {
        Tone::Normal => [0xff, 0xff, 0xff],
        Tone::Orange => [0xff, 0x9a, 0x1f],
        Tone::Red => [0xff, 0x51, 0x48],
        Tone::Charging => [0x6c, 0xcb, 0x5f],
        Tone::Info => [0x4c, 0xc2, 0xff],
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Alert {
    Orange,
    Red,
}

/// Which alerts already fired, so each one shows once per discharge.
#[derive(Default, Debug)]
pub struct Alerts {
    fired: HashMap<String, Alert>,
}

impl Alerts {
    /// A new reading; returns the alert to show, if one is due now. Orange
    /// at `low`, red at 10%; if both are due at once only red shows.
    pub fn update(&mut self, key: &str, level: u8, charging: bool, low: u8) -> Option<Alert> {
        let red_at = RED_AT.min(low);
        if charging || level > low.saturating_add(REARM) {
            self.fired.remove(key);
            return None;
        }
        if self.fired.get(key) == Some(&Alert::Red) && level > red_at.saturating_add(REARM) {
            // Back up from red (a reading that wobbled): red can fire again later.
            self.fired.insert(key.to_string(), Alert::Orange);
        }
        let due = if level <= red_at {
            Alert::Red
        } else if level <= low {
            Alert::Orange
        } else {
            return None;
        };
        match self.fired.get(key) {
            Some(&done) if done >= due => None,
            _ => {
                self.fired.insert(key.to_string(), due);
                Some(due)
            }
        }
    }
}

/// Alerts waiting for a game, one per device (the latest).
pub fn queue(pending: &mut Vec<(String, Alert)>, key: &str, alert: Alert) {
    pending.retain(|(k, _)| k != key);
    pending.push((key.to_string(), alert));
}

// ------------------------------------------------------------------ animation

fn clamp01(v: f32) -> f32 {
    v.clamp(0.0, 1.0)
}

fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - clamp01(t)).powi(3)
}

/// How far an alert `age` seconds old has slid in (0 = out of sight, 1 = in place).
pub fn slide(age: f32) -> f32 {
    if age < SLIDE_SECS {
        ease_out(age / SLIDE_SECS)
    } else if age > ALERT_SECS - SLIDE_SECS {
        1.0 - ease_out((age - (ALERT_SECS - SLIDE_SECS)) / SLIDE_SECS)
    } else {
        1.0
    }
}

/// The line that counts the 10 seconds: what's left, 1 to 0.
pub fn progress(age: f32) -> f32 {
    1.0 - clamp01(age / ALERT_SECS)
}

/// The soft pulse: 0, up to 1, back to 0, once.
pub fn pulse(age: f32) -> f32 {
    let t = (age - PULSE_START) / PULSE_SECS;
    if (0.0..=1.0).contains(&t) {
        (t * std::f32::consts::PI).sin()
    } else {
        0.0
    }
}

/// Sliding in or out (as opposed to resting in place).
pub fn sliding(age: f32) -> bool {
    !(SLIDE_SECS..=ALERT_SECS - SLIDE_SECS).contains(&age)
}

pub fn alert_done(age: f32) -> bool {
    age >= ALERT_SECS
}

// ------------------------------------------------------------------ what to draw

/// One thing to draw: a card (alerts), or one device in the always-on view.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub kind: Kind,
    /// "Mouse · 18%" (detailed alert), "Mouse" (detailed list).
    pub title: String,
    /// "About 40 min left · plug it in", or the device's name.
    pub sub: String,
    pub pct: String,
    pub level: u8,
    pub tone: Tone,
    pub charging: bool,
    /// The 10-second line (alerts only).
    pub progress: Option<f32>,
    /// The pulse around the ring, 0 to 1.
    pub glow: f32,
    /// Slid in, 0 to 1 (always 1 in the always-on view).
    pub slide: f32,
    /// The charge reminder's devices: the card lists them under its title.
    pub rows: Vec<Row>,
}

/// One device on the charge reminder's card.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub kind: Kind,
    /// "PRO Wireless".
    pub name: String,
    /// "About 1 h 30 left".
    pub sub: String,
    pub pct: String,
    pub level: u8,
    pub tone: Tone,
}

/// An alert card for `d`, `age` seconds after it appeared.
pub fn alert_item(d: &Device, alert: Alert, age: f32, low: u8) -> Item {
    let level = d.level.unwrap_or(0);
    let t = match alert {
        Alert::Orange => tone(level, d.charging, low).max_orange(),
        Alert::Red => Tone::Red,
    };
    let t = if d.charging { Tone::Charging } else { t };
    let base = d.left.clone().unwrap_or_else(|| d.name.clone());
    let sub = if alert == Alert::Red && !d.charging { trf("{} \u{b7} plug it in", &[&base]) } else { base };
    Item {
        kind: d.kind,
        title: format!("{} \u{b7} {}", d.kind.label(), pct(level)),
        sub,
        pct: pct(level),
        level,
        tone: t,
        charging: d.charging,
        progress: Some(progress(age)),
        glow: if alert == Alert::Red { pulse(age) } else { 0.0 },
        slide: slide(age),
        rows: Vec::new(),
    }
}

impl Tone {
    /// An orange alert stays at least orange, even if the level is now higher.
    fn max_orange(self) -> Tone {
        match self {
            Tone::Normal => Tone::Orange,
            t => t,
        }
    }
}

/// The always-on view: every ticked device that answers, in `devices` order.
/// `pulse_age` gives the seconds since a device's latest alert, for its pulse.
pub fn always_items(devices: &[Device], s: &Settings, pulse_age: impl Fn(&str) -> Option<f32>) -> Vec<Item> {
    devices
        .iter()
        .filter(|d| s.ticked(&d.key))
        .filter_map(|d| {
            let level = d.level?;
            let sub = if d.charging {
                tr("Charging").to_string()
            } else {
                d.left.clone().unwrap_or_else(|| d.name.clone())
            };
            Some(Item {
                kind: d.kind,
                title: d.kind.label().to_string(),
                sub,
                pct: pct(level),
                level,
                tone: tone(level, d.charging, d.low),
                charging: d.charging,
                progress: None,
                glow: pulse_age(&d.key).map_or(0.0, pulse),
                slide: 1.0,
                rows: Vec::new(),
            })
        })
        .collect()
}

// ------------------------------------------------------------------ charge reminder

/// How long after a game comes in front the charge reminder shows: past its
/// loading screen, and not for a window that only flashed full screen.
pub const REMIND_AFTER: f64 = 4.0;
/// A game back in front within this many seconds (after Alt+Tab, a video
/// in between) isn't a new game: no second reminder.
pub const SAME_GAME_SECS: f64 = 600.0;
/// The card lists this many devices at most.
pub const REMIND_MAX: usize = 4;

/// Notices when a game starts, so the charge reminder shows once per game.
#[derive(Default, Debug)]
pub struct GameStart {
    /// The game: its program, when it came in front, when it was last seen
    /// in front, and whether its reminder is done.
    game: Option<(String, f64, f64, bool)>,
}

impl GameStart {
    /// The game in front now (None: none), `now` in seconds. True once per
    /// game, `REMIND_AFTER` seconds after it came in front.
    pub fn tick(&mut self, exe: Option<&str>, now: f64) -> bool {
        let Some(exe) = exe else {
            return false;
        };
        let fresh = match &self.game {
            Some((g, _, last, _)) => !g.eq_ignore_ascii_case(exe) || now - last > SAME_GAME_SECS,
            None => true,
        };
        if fresh {
            self.game = Some((exe.to_string(), now, now, false));
        }
        let g = self.game.as_mut().expect("set above");
        // Away for a moment (a menu, a loading window): it starts again from here.
        if now - g.2 > 2.0 * REMIND_AFTER && !g.3 {
            g.1 = now;
        }
        g.2 = now;
        if !g.3 && now - g.1 >= REMIND_AFTER {
            g.3 = true;
            return true;
        }
        false
    }

    /// A game came in front and its reminder hasn't been decided yet.
    pub fn waiting(&self) -> bool {
        self.game.as_ref().is_some_and(|g| !g.3)
    }
}

/// What the charge reminder lists: ticked devices that answer, aren't
/// charging and are under `below`, lowest first.
pub fn reminder_devices(devices: &[Device], s: &Settings, below: u8) -> Vec<Device> {
    let mut v: Vec<Device> =
        devices.iter().filter(|d| s.ticked(&d.key) && !d.charging && d.level.is_some_and(|l| l < below)).cloned().collect();
    v.sort_by_key(|d| d.level);
    v.truncate(REMIND_MAX);
    v
}

/// The charge reminder's card, `age` seconds after it appeared. One card for
/// every device, so a second one never covers the first.
pub fn reminder_item(devices: &[Device], age: f32) -> Option<Item> {
    let first = devices.first()?;
    let rows = devices
        .iter()
        .map(|d| {
            let level = d.level.unwrap_or(0);
            Row {
                kind: d.kind,
                name: d.name.clone(),
                sub: d.left.clone().unwrap_or_else(|| d.kind.label().to_string()),
                pct: pct(level),
                level,
                tone: tone(level, false, d.low).max_orange(),
            }
        })
        .collect();
    Some(Item {
        kind: first.kind,
        title: tr("Charge before you play").to_string(),
        sub: String::new(),
        pct: String::new(),
        level: 0,
        tone: Tone::Info,
        charging: false,
        progress: Some(progress(age)),
        glow: 0.0,
        slide: slide(age),
        rows,
    })
}

// ------------------------------------------------------------------ where

/// A rectangle in screen pixels, end exclusive.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Rect {
    pub l: i32,
    pub t: i32,
    pub r: i32,
    pub b: i32,
}

impl Rect {
    pub fn w(&self) -> i32 {
        self.r - self.l
    }

    pub fn h(&self) -> i32 {
        self.b - self.t
    }

    pub fn intersect(&self, o: &Rect) -> Rect {
        Rect { l: self.l.max(o.l), t: self.t.max(o.t), r: self.r.min(o.r), b: self.b.min(o.b) }
    }
}

/// Distance from the screen edges, at 100% scale.
pub const MARGIN: f32 = 24.0;

/// Top-left of a `w` x `h` block in `corner` of `screen`, `margin` pixels in.
pub fn place(corner: Corner, screen: Rect, w: i32, h: i32, margin: i32) -> (i32, i32) {
    let x = if corner.left() { screen.l + margin } else { screen.r - margin - w };
    let y = if corner.top() { screen.t + margin } else { screen.b - margin - h };
    (x, y)
}

// ------------------------------------------------------------------ is a game in front?

/// Fills the whole screen: the taskbar can't be seen. A maximised window
/// with a title bar doesn't count (that's an auto-hidden taskbar).
pub fn fills_screen(window: Rect, screen: Rect, has_caption: bool, maximised: bool) -> bool {
    let covers = window.l <= screen.l && window.t <= screen.t && window.r >= screen.r && window.b >= screen.b;
    covers && !(has_caption && maximised)
}

/// Programs that fill the screen without being games: the desktop, browsers,
/// video players, slide shows, remote desktops, Windows' own screens.
const NOT_GAMES: &[&str] = &[
    "explorer.exe",
    "applicationframehost.exe",
    "lockapp.exe",
    "logonui.exe",
    "searchhost.exe",
    "searchapp.exe",
    "startmenuexperiencehost.exe",
    "shellexperiencehost.exe",
    "shellhost.exe",
    "textinputhost.exe",
    "screenclippinghost.exe",
    "snippingtool.exe",
    "taskmgr.exe",
    "consent.exe",
    "chrome.exe",
    "msedge.exe",
    "firefox.exe",
    "brave.exe",
    "opera.exe",
    "opera_gx.exe",
    "vivaldi.exe",
    "arc.exe",
    "iexplore.exe",
    "vlc.exe",
    "mpv.exe",
    "mpc-hc.exe",
    "mpc-hc64.exe",
    "mpc-be.exe",
    "mpc-be64.exe",
    "potplayer.exe",
    "potplayer64.exe",
    "potplayermini.exe",
    "potplayermini64.exe",
    "wmplayer.exe",
    "video.ui.exe",
    "microsoft.media.player.exe",
    "photos.exe",
    "microsoft.photos.exe",
    "kodi.exe",
    "plex.exe",
    "spotify.exe",
    "powerpnt.exe",
    "mstsc.exe",
    "msrdc.exe",
    "vmconnect.exe",
    "obs64.exe",
    "acrord32.exe",
    "acrobat.exe",
    "windowsterminal.exe",
    "code.exe",
    "discord.exe",
    "ms-teams.exe",
    "teams.exe",
    "zoom.exe",
    "slack.exe",
    "claude.exe",
    "chatgpt.exe",
    "teamviewer.exe",
    "anydesk.exe",
    "rustdesk.exe",
    "gamebar.exe",
    "nvidia overlay.exe",
];

/// Window classes that are never a game: the desktop and the taskbar.
const NOT_GAME_CLASSES: &[&str] = &["Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd"];

pub fn never_a_game(exe: &str, class: &str) -> bool {
    // Screen savers are .scr programs.
    NOT_GAMES.contains(&exe) || exe.ends_with(".scr") || NOT_GAME_CLASSES.contains(&class)
}

/// "game.exe" from a full path, in lower case.
pub fn exe_name(path: &str) -> String {
    path.rsplit(['\\', '/']).next().unwrap_or(path).to_lowercase()
}

/// The screen number in a display device name: 2 for "\\.\DISPLAY2", as
/// Windows Settings > Display numbers them.
pub fn display_number(device: &str) -> Option<u32> {
    let rest = device.strip_prefix(r"\\.\DISPLAY")?;
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok().filter(|&n| n > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dev(key: &str, kind: Kind, level: Option<u8>, charging: bool) -> Device {
        Device { key: key.into(), kind, name: format!("{key} name"), level, charging, left: None, low: 20 }
    }

    #[test]
    fn off_by_default_and_saved_round_trip() {
        let d = Settings::default();
        assert!(!d.on && !d.sound && !d.hide_from_capture);
        assert_eq!((d.style, d.when, d.corner, d.screen, d.size), (Style::Detailed, When::Alert, Corner::TopLeft, Screen::WithGame, Size::Medium));
        let s = Settings {
            on: true,
            style: Style::Minimal,
            when: When::Always,
            corner: Corner::BottomRight,
            screen: Screen::Number(2),
            size: Size::Large,
            hide_from_capture: false,
            sound: true,
            games: vec!["game.exe".into(), "other.exe".into()],
            skipped: vec!["other.exe".into()],
            unticked: vec![r"BTHLE\DEV_0123&x".into()],
        };
        let nums = s.numbers();
        let lists = s.lists();
        let back = Settings::from_saved(
            |k| NUM_KEYS.iter().position(|n| *n == k).map(|i| nums[i]),
            |k| LIST_KEYS.iter().position(|n| *n == k).map(|i| lists[i].clone()),
        );
        assert_eq!(back, s);
        // Nothing saved: the defaults.
        assert_eq!(Settings::from_saved(|_| None, |_| None), d);
        // Unknown numbers keep the default.
        assert_eq!(Settings::from_saved(|_| Some(77), |_| None).corner, Corner::TopLeft);
    }

    #[test]
    fn devices_start_ticked_and_untick_sticks() {
        let mut s = Settings::default();
        assert!(s.ticked("new-device"));
        s.toggle_device("mouse");
        assert!(!s.ticked("mouse") && s.ticked("headset"));
        s.toggle_device("mouse");
        assert!(s.ticked("mouse"));
    }

    #[test]
    fn games_are_remembered_newest_first() {
        let mut s = Settings::default();
        assert!(s.found_game("a.exe"));
        assert!(!s.found_game("a.exe"));
        assert!(s.found_game("b.exe"));
        assert!(s.found_game("a.exe"));
        assert_eq!(s.games, ["a.exe", "b.exe"]);
        for i in 0..20 {
            s.found_game(&format!("g{i}.exe"));
        }
        assert_eq!(s.games.len(), MAX_GAMES);
        s.toggle_game("g19.exe");
        assert!(s.skipped("g19.exe") && !s.skipped("g18.exe"));
    }

    #[test]
    fn alerts_orange_at_low_then_red_once_each() {
        let mut a = Alerts::default();
        let low = 20;
        assert_eq!(a.update("m", 60, false, low), None);
        assert_eq!(a.update("m", 21, false, low), None);
        assert_eq!(a.update("m", 20, false, low), Some(Alert::Orange));
        assert_eq!(a.update("m", 19, false, low), None);
        assert_eq!(a.update("m", 21, false, low), None, "a wobble doesn't repeat it");
        assert_eq!(a.update("m", 20, false, low), None);
        assert_eq!(a.update("m", 10, false, low), Some(Alert::Red));
        assert_eq!(a.update("m", 9, false, low), None);
        assert_eq!(a.update("m", 11, false, low), None);
        assert_eq!(a.update("m", 10, false, low), None, "red wobble");
        // Charging re-arms both.
        assert_eq!(a.update("m", 12, true, low), None);
        assert_eq!(a.update("m", 9, false, low), Some(Alert::Red), "straight to red: only red");
        assert_eq!(a.update("m", 9, false, low), None);
        // Back above low + 3 re-arms orange.
        assert_eq!(a.update("m", 24, false, low), None);
        assert_eq!(a.update("m", 18, false, low), Some(Alert::Orange));
        // Each device on its own.
        assert_eq!(a.update("h", 15, false, low), Some(Alert::Orange));
        // Another --low: orange follows it.
        let mut b = Alerts::default();
        assert_eq!(b.update("m", 30, false, 30), Some(Alert::Orange));
        assert_eq!(b.update("x", 4, false, 5), Some(Alert::Red), "red never above low");
    }

    #[test]
    fn queue_keeps_the_latest_per_device() {
        let mut p = Vec::new();
        queue(&mut p, "m", Alert::Orange);
        queue(&mut p, "h", Alert::Orange);
        queue(&mut p, "m", Alert::Red);
        assert_eq!(p, [("h".to_string(), Alert::Orange), ("m".to_string(), Alert::Red)]);
    }

    #[test]
    fn tones_match_the_taskbar() {
        assert_eq!(tone_rgb(Tone::Info), [0x4c, 0xc2, 0xff]);
        assert_eq!(tone(80, false, 20), Tone::Normal);
        assert_eq!(tone(21, false, 20), Tone::Normal);
        assert_eq!(tone(20, false, 20), Tone::Orange);
        assert_eq!(tone(10, false, 20), Tone::Red);
        assert_eq!(tone(5, true, 20), Tone::Charging);
        assert_eq!(tone_rgb(Tone::Orange), [0xff, 0x9a, 0x1f]);
    }

    #[test]
    fn animation() {
        assert_eq!(slide(0.0), 0.0);
        assert!(slide(SLIDE_SECS / 2.0) > 0.5);
        assert_eq!(slide(5.0), 1.0);
        assert!(slide(ALERT_SECS - 0.01) < 0.1);
        assert_eq!(progress(0.0), 1.0);
        assert!((progress(5.0) - 0.5).abs() < 1e-6);
        assert_eq!(progress(12.0), 0.0);
        assert_eq!(pulse(0.0), 0.0);
        assert!(pulse(PULSE_START + PULSE_SECS / 2.0) > 0.99);
        assert_eq!(pulse(3.0), 0.0);
        assert!(!alert_done(9.9) && alert_done(10.0));
        assert!(sliding(0.1) && !sliding(5.0) && sliding(9.8));
    }

    #[test]
    fn alert_cards() {
        let mut d = dev("m", Kind::Mouse, Some(18), false);
        d.name = "PRO Wireless".into();
        let i = alert_item(&d, Alert::Orange, 1.0, 20);
        assert_eq!((i.title.as_str(), i.sub.as_str(), i.tone), ("Mouse \u{b7} 18%", "PRO Wireless", Tone::Orange));
        assert_eq!(i.glow, 0.0, "only red pulses");
        d.level = Some(9);
        d.left = Some("About 15 min left".into());
        let i = alert_item(&d, Alert::Red, PULSE_START + PULSE_SECS / 2.0, 20);
        assert_eq!((i.sub.as_str(), i.tone), ("About 15 min left \u{b7} plug it in", Tone::Red));
        assert!(i.glow > 0.9);
        // Plugged in while the alert shows: green, no "plug it in".
        d.charging = true;
        let i = alert_item(&d, Alert::Red, 2.0, 20);
        assert_eq!((i.sub.as_str(), i.tone), ("About 15 min left", Tone::Charging));
    }

    #[test]
    fn always_view_shows_ticked_devices_that_answer() {
        let mut s = Settings::default();
        let devices = vec![
            dev("h", Kind::Headset, Some(80), false),
            dev("m", Kind::Mouse, Some(18), false),
            dev("k", Kind::Keyboard, None, false),
            dev("c", Kind::Controller, Some(61), true),
        ];
        s.toggle_device("h");
        let items = always_items(&devices, &s, |k| (k == "m").then_some(PULSE_START + 0.3));
        let kinds: Vec<Kind> = items.iter().map(|i| i.kind).collect();
        assert_eq!(kinds, [Kind::Mouse, Kind::Controller]);
        assert_eq!((items[0].tone, items[1].tone), (Tone::Orange, Tone::Charging));
        assert!(items[0].glow > 0.0 && items[1].glow == 0.0);
        assert_eq!(items[1].sub, "Charging");
    }

    #[test]
    fn corners() {
        let screen = Rect { l: 1920, t: 0, r: 3840, b: 1080 };
        assert_eq!(place(Corner::TopLeft, screen, 200, 60, 24), (1944, 24));
        assert_eq!(place(Corner::TopRight, screen, 200, 60, 24), (3840 - 224, 24));
        assert_eq!(place(Corner::BottomLeft, screen, 200, 60, 24), (1944, 1080 - 84));
        assert_eq!(place(Corner::BottomRight, screen, 200, 60, 24), (3840 - 224, 1080 - 84));
    }

    #[test]
    fn what_counts_as_a_game() {
        let screen = Rect { l: 0, t: 0, r: 2560, b: 1440 };
        assert!(fills_screen(screen, screen, false, false));
        // Borderless windows are often a pixel or so bigger than the screen.
        assert!(fills_screen(Rect { l: -8, t: -8, r: 2568, b: 1448 }, screen, false, true));
        assert!(!fills_screen(Rect { l: 0, t: 0, r: 2560, b: 1392 }, screen, false, false), "taskbar visible");
        assert!(!fills_screen(Rect { l: -8, t: -8, r: 2568, b: 1448 }, screen, true, true), "maximised app, auto-hidden taskbar");
        assert!(never_a_game("chrome.exe", "Chrome_WidgetWin_1"));
        assert!(never_a_game("explorer.exe", "CabinetWClass"));
        assert!(never_a_game("anything.exe", "WorkerW"));
        assert!(never_a_game("ribbons.scr", "WindowsScreenSaverClass"));
        assert!(never_a_game("gamebar.exe", "ApplicationFrameWindow"));
        assert!(never_a_game("claude.exe", "Chrome_WidgetWin_1"));
        assert!(!never_a_game("eldenring.exe", "ELDEN RING™"));
        assert_eq!(exe_name(r"C:\Games\Some Game\Game-Win64-Shipping.EXE"), "game-win64-shipping.exe");
        assert_eq!(exe_name("game.exe"), "game.exe");
    }

    #[test]
    fn screen_numbers() {
        assert_eq!(display_number(r"\\.\DISPLAY1"), Some(1));
        assert_eq!(display_number(r"\\.\DISPLAY12"), Some(12));
        assert_eq!(display_number(r"\\.\DISPLAY0"), None);
        assert_eq!(display_number("garbage"), None);
    }

    #[test]
    fn intersect() {
        let a = Rect { l: -40, t: -40, r: 300, b: 120 };
        let s = Rect { l: 0, t: 0, r: 1920, b: 1080 };
        assert_eq!(a.intersect(&s), Rect { l: 0, t: 0, r: 300, b: 120 });
        assert_eq!((a.w(), a.h()), (340, 160));
    }

    #[test]
    fn charge_reminder_once_per_game() {
        let mut g = GameStart::default();
        assert!(!g.tick(None, 0.0));
        assert!(!g.tick(Some("cs2.exe"), 10.0));
        assert!(!g.tick(Some("cs2.exe"), 12.0));
        assert!(g.waiting());
        assert!(g.tick(Some("cs2.exe"), 14.5));
        assert!(!g.waiting());
        assert!(!g.tick(Some("cs2.exe"), 20.0));
        // Alt+Tab out and back: the same game.
        assert!(!g.tick(None, 100.0));
        assert!(!g.tick(Some("CS2.exe"), 300.0));
        assert!(!g.tick(Some("cs2.exe"), 310.0));
        // Another game: a reminder of its own.
        assert!(!g.tick(Some("eldenring.exe"), 320.0));
        assert!(g.tick(Some("eldenring.exe"), 324.0));
        // The same game after a long break: a new session.
        assert!(!g.tick(Some("eldenring.exe"), 324.0 + SAME_GAME_SECS + 1.0));
        assert!(g.tick(Some("eldenring.exe"), 324.0 + SAME_GAME_SECS + 6.0));
        // Only in front for a moment, then back later: counts from its return.
        let mut g = GameStart::default();
        assert!(!g.tick(Some("x.exe"), 0.0));
        assert!(!g.tick(Some("x.exe"), 20.0));
        assert!(!g.tick(Some("x.exe"), 22.0));
        assert!(g.tick(Some("x.exe"), 24.0));
    }

    #[test]
    fn charge_reminder_lists_what_to_plug_in() {
        let mut devices = sample_devices();
        devices[0].level = Some(28);
        devices.push(Device { key: "k".into(), kind: Kind::Keyboard, name: "Keyboard".into(), level: None, charging: false, left: None, low: 20 });
        let s = Settings::default();
        // Under 30%: the mouse (18%) then the headset (28%); the controller charges, the keyboard is off.
        let r = reminder_devices(&devices, &s, 30);
        assert_eq!(r.iter().map(|d| d.key.as_str()).collect::<Vec<_>>(), ["sample:m", "sample:h"]);
        assert!(reminder_devices(&devices, &s, 15).is_empty());
        // Unticked in the overlay's device list: left out.
        let mut s2 = Settings::default();
        s2.toggle_device("sample:m");
        assert_eq!(reminder_devices(&devices, &s2, 30).len(), 1);

        let it = reminder_item(&r, 2.0).unwrap();
        assert_eq!(it.title, "Charge before you play");
        assert_eq!(it.tone, Tone::Info);
        assert_eq!(it.rows.len(), 2);
        assert_eq!((it.rows[0].name.as_str(), it.rows[0].pct.as_str(), it.rows[0].tone), ("Mouse", "18%", Tone::Orange));
        assert_eq!(it.rows[0].sub, "About 40 min left");
        // Above its own warning level the row is still orange: it's on the list for a reason.
        assert_eq!(it.rows[1].tone, Tone::Orange);
        assert!(it.progress.unwrap() < 1.0 && it.slide == 1.0);
        assert!(reminder_item(&[], 0.0).is_none());
    }
}
