//! What the hub (the main window) shows, as plain data and text: the devices
//! lowest first, the tip at the top, the chart lines, the figures on a
//! device's page. Tested on any OS; drawn by hub_draw.rs.

pub use crate::estimate::duration_text;
use crate::catalog::never_says_charging;
use crate::estimate::{amount, left_text};
use crate::i18n::{lower_first, pct, tr, trf};
use crate::health::{self, Quality, Summary};
use crate::history::{self, Sample, GAP_MIN};
use crate::look::{Look, SortBy};
use crate::unread::Unread;
use crate::model::{Buds, Kind, Side};
use crate::panel_model::{Tone, CRITICAL};
use crate::prefs::{Answer, Defaults, Effective, Pref};
use crate::tried::tried;

#[derive(Clone, Debug)]
pub struct Device {
    pub key: String,
    /// The name and kind the device reports ("Detected as …").
    pub model: String,
    pub kind: Kind,
    /// Where it's read from: "Logitech G HUB", "Bluetooth"…
    pub source: String,
    /// Its name, icon, colour and alerts, the user's choices applied.
    pub e: Effective,
    /// The current level, or the last one seen while it's off.
    pub level: Option<u8>,
    pub online: bool,
    /// Connected, but it doesn't say its level.
    pub silent: bool,
    /// Its level needs the switch on its page, and whether that's on
    /// (PlayStation controllers over Bluetooth).
    pub asks: Option<bool>,
    pub charging: bool,
    /// Charging was guessed from the level going up (the device doesn't say).
    pub charging_guessed: bool,
    pub hours_left: Option<f64>,
    /// Left, right and case, for earbuds that tell them apart.
    pub buds: Option<Buds>,
    /// The last 8 days.
    pub history: Vec<Sample>,
    /// The same battery read a second way (the vendor app and the dongle), to double-check.
    pub check: Option<Check>,
    /// How long a full charge lasts, month by month (its page only).
    pub health: Option<Summary>,
}

/// A second reading of the same battery, from somewhere other than `source`:
/// where it came from ("SteelSeries dongle", "SteelSeries GG", "Logitech
/// receiver"…) and its level, None when that gave no number this time.
pub use crate::model::Check;

/// The mark after a "How it's read" line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mark {
    None,
    /// Confirmed: a green tick.
    Ok,
    /// The two readings differ: an amber dot.
    Differs,
}

/// One earbud's level, or the case's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gauge {
    pub label: &'static str,
    /// None: away.
    pub level: Option<u8>,
    pub tone: Tone,
}

fn side_tone(s: Side, warn: u8) -> Tone {
    match s.level {
        _ if s.charging => Tone::Charging,
        l if l <= CRITICAL.min(warn) => Tone::Critical,
        l if l <= warn => Tone::Low,
        _ => Tone::Normal,
    }
}

/// "Left 80%, right 65%"; one that's in its case or out of reach is "away".
pub fn buds_text(b: &Buds) -> String {
    let side = |s: Option<Side>| match s {
        Some(s) if s.charging => trf("{} \u{2013} charging", &[&pct(s.level)]),
        Some(s) => pct(s.level),
        None => tr("away").to_string(),
    };
    trf("Left {}, right {}", &[&side(b.left), &side(b.right)])
}

/// The app a device's maker ships, when Voltray can compare with it.
pub fn vendor_app(source: &str) -> Option<&'static str> {
    match source {
        "SteelSeries dongle" | "SteelSeries GG" => Some("SteelSeries GG"),
        "Logitech receiver" | "Logitech (USB cable)" | "Logitech G HUB" => Some("Logitech G HUB"),
        _ => None,
    }
}

/// "The dongle", "SteelSeries GG": a source as the subject of a sentence.
fn who(source: &str) -> String {
    match source {
        "SteelSeries dongle" => tr("The dongle").to_string(),
        "Logitech receiver" => tr("The receiver").to_string(),
        "Logitech (USB cable)" => tr("The cable").to_string(),
        "Logitech G HUB" => "G HUB".to_string(),
        s => s.to_string(),
    }
}

/// The same in the middle of a sentence: "the dongle", "SteelSeries GG".
fn who_mid(source: &str) -> String {
    match source {
        "SteelSeries dongle" => tr("the dongle").to_string(),
        "Logitech receiver" => tr("the receiver").to_string(),
        "Logitech (USB cable)" => tr("the cable").to_string(),
        s => who(s),
    }
}

/// Where a device is read from, as the user sees it ("SteelSeries dongle",
/// "Dongle SteelSeries"). `source` itself stays in English: it's a key.
pub fn source_label(source: &str) -> String {
    match source {
        "SteelSeries dongle" => tr("SteelSeries dongle").to_string(),
        "Logitech receiver" => tr("Logitech receiver").to_string(),
        "Logitech (USB cable)" => tr("Logitech (USB cable)").to_string(),
        "Xbox wireless" => tr("Xbox wireless").to_string(),
        "Learned" => tr("Learned").to_string(),
        "USB cable" => tr("USB cable").to_string(),
        s if s.ends_with(" (USB cable)") => trf("{} (USB cable)", &[&s.trim_end_matches(" (USB cable)")]),
        s if s.ends_with(" (dongle)") => trf("{} dongle", &[&s.trim_end_matches(" (dongle)")]),
        s => s.to_string(),
    }
}

impl Device {
    pub fn tone(&self) -> Tone {
        match (self.online, self.level) {
            (false, _) | (true, None) => Tone::Off,
            (true, Some(level)) => side_tone(Side { level, charging: self.charging }, self.e.warn),
        }
    }

    /// Left, right and, when it's known, the case, as the panel shows them.
    pub fn gauges(&self) -> Vec<Gauge> {
        let Some(b) = self.buds.filter(|_| self.e.kind == Kind::Earbuds) else { return Vec::new() };
        let gauge = |label, s: Option<Side>| Gauge { label, level: s.map(|s| s.level), tone: s.map_or(Tone::Off, |s| side_tone(s, self.e.warn)) };
        let mut out = vec![gauge(tr("Left"), b.left), gauge(tr("Right"), b.right)];
        out.extend(b.case.map(|c| gauge(tr("Case"), Some(c))));
        out
    }

    pub fn pct(&self) -> String {
        self.level.map_or_else(|| "\u{2014}".to_string(), pct)
    }

    pub fn status(&self) -> &'static str {
        if self.e.hidden {
            return tr("Hidden");
        }
        match self.tone() {
            Tone::Charging if self.level == Some(100) => tr("Full"),
            Tone::Charging => tr("Charging"),
            Tone::Critical => tr("Very low"),
            Tone::Low => tr("Low"),
            Tone::Off if self.silent => tr("Connected"),
            Tone::Off => tr("Asleep"),
            Tone::Normal => tr("In use"),
        }
    }

    /// Minutes until it's full, from how fast it charges.
    pub fn minutes_to_full(&self, now: u32) -> Option<u32> {
        let level = self.level.filter(|&l| self.charging && l < 100)?;
        let minutes = history::minutes_to_full(&self.history, level, now)?;
        Some((minutes / 5.0).ceil() as u32 * 5)
    }

    /// The card's bottom line: time left, or what's going on.
    pub fn footer(&self, now: u32, tz: i32) -> String {
        if self.silent {
            return tr("Level not shown yet").to_string();
        }
        if !self.online {
            return match history::last_seen(&self.history) {
                Some((t, l)) => format!("{} {}", pct(l), ago_text(t, now, tz)),
                None => match self.level {
                    Some(l) => trf("Last seen at {}", &[&pct(l)]),
                    None => tr("Not seen on yet").to_string(),
                },
            };
        }
        if self.charging {
            return match (self.level, self.minutes_to_full(now)) {
                (Some(100), _) => tr("Full").to_string(),
                (_, Some(m)) => trf("Full in {}", &[&lower_first(&duration_text(m as f64 / 60.0))]),
                _ => tr("Charging").to_string(),
            };
        }
        self.hours_left.map_or_else(|| tr("Learning how long it lasts").to_string(), left_text)
    }

    /// The card's bottom-right corner (when the pointer isn't on it).
    pub fn footer_right(&self, now: u32) -> String {
        if !self.online {
            if let Some((hours, _)) = self.full_charge() {
                return if hours >= 24.0 * 14.0 {
                    tr("Lasts weeks").to_string()
                } else {
                    trf("Lasts {}", &[&lower_first(&duration_text(hours))])
                };
            }
        }
        match card_chart(self, now).minutes {
            0 => String::new(),
            m => trf("Last {} of use", &[&amount(m as f64 / 60.0)]),
        }
    }

    /// It doesn't say when it charges: that's guessed from the level going up.
    fn guesses_charging(&self) -> bool {
        // AirPods, heard one by one, do say it.
        (self.source == "Bluetooth" && self.buds.is_none()) || self.source == "Learned" || never_says_charging(&self.key)
    }

    /// Read the way its protocol is documented, and nobody has said yet that
    /// it works on this model.
    fn unconfirmed(&self) -> bool {
        !tried(&self.source, &self.key, &self.model)
            && match self.source.as_str() {
                "Logitech G HUB" | "SteelSeries GG" | "Logitech receiver" | "Logitech (USB cable)" | "Learned" => false,
                // Windows' own reading. PlayStation controllers and AirPods are read straight.
                "Bluetooth" => self.key.starts_with("ps:") || self.buds.is_some(),
                _ => true,
            }
    }

    /// "Is this level right?" goes on its page: a level to compare, on a model
    /// nobody has confirmed, until it's answered or closed.
    pub fn asks_right(&self) -> bool {
        self.online && self.level.is_some() && self.e.right.is_none() && self.unconfirmed()
    }

    /// How it's read, on its page: (label, text, mark).
    pub fn how(&self) -> Vec<(&'static str, String, Mark)> {
        let the = self.kind.the();
        let source = match self.source.as_str() {
            "SteelSeries dongle" => trf("SteelSeries dongle, straight from {}", &[&the]),
            "Logitech G HUB" => tr("Logitech G HUB, the level G HUB shows").to_string(),
            "SteelSeries GG" => tr("SteelSeries GG, the level GG shows").to_string(),
            "Logitech receiver" => trf("Logitech receiver, straight from {}", &[&the]),
            s if s.ends_with(" (dongle)") => trf("{} dongle, straight from {}", &[&s.trim_end_matches(" (dongle)"), &the]),
            "Xbox wireless" => tr("Xbox Wireless, through Windows").to_string(),
            "Bluetooth" => trf("Bluetooth, the battery level {} reports", &[&the]),
            "Learned" => tr("Learned with a scan on this PC").to_string(),
            s if s.contains("USB cable") => trf("USB cable, straight from {}", &[&the]),
            s => s.to_string(),
        };
        let charging = if self.charging_guessed {
            tr("Guessed from the level going up").to_string()
        } else if self.guesses_charging() {
            tr("Not reported: guessed when the level goes up").to_string()
        } else {
            trf("Shown by {}", &[&the])
        };
        // The tick is only for models someone has really tried (tried.rs).
        let tried = tried(&self.source, &self.key, &self.model);
        let works = match self.source.as_str() {
            _ if tried => tr("Confirmed on this model"),
            _ if self.unconfirmed() => match self.e.right {
                Some(Answer::Yes) => tr("Works on yours"),
                _ => tr("Not confirmed on this model yet"),
            },
            "Logitech G HUB" => tr("Any device G HUB shows"),
            "SteelSeries GG" => tr("Arctis Nova 5 and 5X"),
            "Logitech receiver" | "Logitech (USB cable)" => tr("Logitech devices that report a battery"),
            "Learned" => tr("This PC: found by your scan"),
            _ => tr("Devices with the standard Bluetooth battery report"),
        };
        let mut rows = vec![
            (tr("Source"), source, Mark::None),
            (tr("Charging"), charging, Mark::None),
            (tr("Works on"), works.to_string(), if tried { Mark::Ok } else { Mark::None }),
        ];
        if let Some(row) = self.checked() {
            rows.push((tr("Checked"), row.0, row.1));
        }
        if let Some(h) = &self.health {
            rows.push((tr("Battery health"), quality_text(h.quality, self.guesses_charging()), Mark::None));
        }
        rows
    }

    /// The "Checked" line: the second reading, or why there's none.
    pub fn checked(&self) -> Option<(String, Mark)> {
        let app = vendor_app(&self.source)?;
        let Some(c) = &self.check else {
            if self.source == app {
                return None;
            }
            return Some((trf("Only {}: {} isn't open", &[&who_mid(&self.source), &app]), Mark::None));
        };
        let other = who(c.from);
        Some(match (c.level, self.level) {
            (Some(o), Some(s)) if o == s => (trf("{} says {} too", &[&other, &pct(o)]), Mark::Ok),
            (Some(o), Some(s)) => {
                let shown = who_mid(&self.source).replace("SteelSeries ", "");
                (trf("{} says {}; showing {}'s {}", &[&other, &pct(o), &shown, &pct(s)]), Mark::Differs)
            }
            _ => (trf("No number from {} this time", &[&who_mid(c.from), &other]), Mark::None),
        })
    }


    pub fn drain(&self) -> Option<f32> {
        history::drain_per_hour(&self.history)
    }

    /// How long a full charge lasts, in hours, the same figure everywhere:
    /// battery health's (true) once a month has enough use, else worked out
    /// from the last days (false).
    pub fn full_charge(&self) -> Option<(f64, bool)> {
        let measured = self.health.as_ref().and_then(|h| h.latest).map(|(_, h)| (h as f64, true));
        measured.or_else(|| self.drain().map(|r| (100.0 / r as f64, false)))
    }
}

trait LowerFirst {
    fn to_lowercase_first(&self) -> String;
}

impl LowerFirst for String {
    /// "Today 14:20" → "today 14:20"; weekdays keep their capital.
    fn to_lowercase_first(&self) -> String {
        if (0..7).any(|d| self.starts_with(day_name(d))) {
            self.clone()
        } else {
            lower_first(self)
        }
    }
}

#[derive(Clone, Debug)]
pub struct View {
    /// In the user's order (see `arrange`), hidden ones last.
    pub devices: Vec<Device>,
    /// Minutes since 1970, UTC.
    pub now: u32,
    /// Local time minus UTC, in minutes.
    pub tz: i32,
    /// Seconds since the devices were last read.
    pub updated_secs: u64,
    pub look: Look,
    /// The app-wide alert settings each device follows until it has its own.
    pub defaults: Defaults,
    pub autostart: bool,
    /// The in-game overlay's choices (`on` is "Show batteries in games").
    pub overlay: crate::overlay_model::Settings,
    /// The "Add a device" page: what's found and how the scan goes.
    pub add: AddView,
    /// Connected devices without a level.
    pub unread: Vec<Unread>,
    /// The devices answered at least once: before that, any of them could look unread.
    pub polled: bool,
    /// "Help add this device".
    pub help: Option<crate::ask::Help>,
    /// "My device isn't recognised": what's picked and what GitHub would get.
    pub ask: crate::ask::View,
    /// A new version: ready, being installed, or failed.
    pub update: UpdateView,
    /// Which kinds of device are listed at all, as in `Kind::ALL`.
    pub show: [bool; Kind::ALL.len()],
    /// Devices that are off have no taskbar icon.
    pub hide_offline: bool,
    /// "Fix a problem": what the check found.
    pub fix: crate::fix::View,
}

/// One-click updates, as the main window shows them.
#[derive(Clone, Debug, PartialEq, Default)]
pub enum UpdateView {
    #[default]
    None,
    /// A newer version is out: its number ("0.18.1").
    Ready(String),
    /// Being installed: the version and the step ("Downloading").
    Working(String, &'static str),
    /// It didn't work: the version and why, in one sentence.
    Failed(String, &'static str),
}

impl UpdateView {
    /// The banner's line and whether it offers "Update now" ("Try again").
    pub fn banner(&self) -> Option<(String, Option<&'static str>)> {
        match self {
            UpdateView::None => None,
            UpdateView::Ready(v) => Some((trf("Voltray {} is ready. Your settings and history stay.", &[v]), Some(tr("Update now")))),
            UpdateView::Working(v, step) => Some((trf("Updating to {}: {}\u{2026}", &[v, &lower_first(step)]), None)),
            UpdateView::Failed(v, why) => Some((trf("Couldn't update to {}. {}", &[v, why]), Some(tr("Try again")))),
        }
    }
}

impl View {
    pub fn shown(&self) -> impl Iterator<Item = &Device> {
        self.devices.iter().filter(|d| !d.e.hidden)
    }

    pub fn hidden_count(&self) -> usize {
        self.devices.iter().filter(|d| d.e.hidden).count() + self.unread_cards(true).filter(|u| u.hidden).count()
    }

    /// The connected devices without a level that have a card: hidden ones
    /// only when `hidden`.
    pub fn unread_cards(&self, hidden: bool) -> impl Iterator<Item = &Unread> {
        self.unread
            .iter()
            .filter(move |u| self.polled && (hidden || !u.hidden))
    }
}

/// A device that's off, for the one icon left when they all are.
#[derive(Clone, Debug, PartialEq)]
pub struct Asleep {
    pub key: String,
    pub kind: Kind,
    pub name: String,
    /// Its last level.
    pub level: Option<u8>,
    /// Connects to Windows by itself (Bluetooth): when it doesn't, it's off.
    pub paired: bool,
}

/// The one the icon shows: the lowest last level.
pub fn asleep_first(list: &[Asleep]) -> Option<&Asleep> {
    list.iter().filter(|d| d.level.is_some()).min_by_key(|d| d.level)
}

/// The icon's tooltip, lowest first: "Headset 47%, asleep". A name instead of
/// the kind when there are two of a kind. As many whole lines as Windows shows.
pub fn asleep_tip(list: &[Asleep]) -> String {
    let mut order: Vec<&Asleep> = list.iter().collect();
    order.sort_by_key(|d| d.level.map_or(101, u16::from));
    let mut tip = String::new();
    for d in order {
        let alone = d.kind != Kind::Other && list.iter().filter(|o| o.kind == d.kind).count() == 1;
        let what = if alone { d.kind.label() } else { &d.name };
        let state = if d.paired { tr("off") } else { tr("asleep") };
        let line = match d.level {
            Some(l) => format!("{what} {}, {state}", pct(l)),
            None => format!("{what}, {state}"),
        };
        let sep = if tip.is_empty() { "" } else { "\n" };
        if tip.encode_utf16().count() + sep.len() + line.encode_utf16().count() > 127 {
            break;
        }
        tip += sep;
        tip += &line;
    }
    tip
}

/// A device seen on this PC, for "Add a device".
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    /// "hid:258a:0150" for one that can be scanned, the device key for one already added.
    pub key: String,
    pub name: String,
    pub sub: String,
    pub kind: Kind,
    pub added: bool,
}

/// Where the scan is.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    /// Pick a device, then "Start the scan".
    Ready,
    Listening { secs_left: u32, caught: u32 },
    /// "Which number looks like your battery?"
    Pick,
    /// Learned: it shows with the other devices.
    Saved,
}

/// A number the scan found, and what it seems to be.
#[derive(Clone, Debug, PartialEq)]
pub struct Candidate {
    pub value: u8,
    pub title: String,
    pub sub: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AddView {
    pub found: Vec<Found>,
    /// The device picked in "Found on this PC".
    pub target: Option<String>,
    pub step: Step,
    pub candidates: Vec<Candidate>,
    /// A line under the step, when something needs saying ("Nothing was caught…").
    pub note: Option<String>,
}

impl Default for AddView {
    fn default() -> AddView {
        AddView { found: Vec::new(), target: None, step: Step::Ready, candidates: Vec::new(), note: None }
    }
}

/// Lowest first: devices that are on by level, then the ones that are off by
/// the last level seen (never seen: last).
pub fn sort(devices: &mut [Device]) {
    devices.sort_by(|a, b| {
        let level = |d: &Device| match d.online {
            true => d.level.unwrap_or(0),
            false => history::last_seen(&d.history).map(|(_, l)| l).or(d.level).unwrap_or(u8::MAX),
        };
        let k = |d: &Device| (!d.online, level(d), d.e.name.to_lowercase());
        k(a).cmp(&k(b))
    });
}

/// In the order the user chose; hidden devices go last.
pub fn arrange(devices: &mut [Device], look: &Look) {
    sort(devices);
    match look.sort {
        SortBy::Urgent => {}
        SortBy::Name => devices.sort_by_key(|d| d.e.name.to_lowercase()),
        SortBy::Mine => devices.sort_by_key(|d| look.order.iter().position(|k| *k == d.key).unwrap_or(usize::MAX)),
    }
    devices.sort_by_key(|d| d.e.hidden);
}

/// "20 min ago", "3 h ago", "yesterday 21:05", "Mon 09:12".
pub fn ago_text(t: u32, now: u32, tz: i32) -> String {
    let m = now.saturating_sub(t);
    match m {
        0..=1 => tr("just now").to_string(),
        2..=59 => trf("{} min ago", &[&m]),
        60..=359 => trf("{} h ago", &[&(m / 60)]),
        _ => when_text(t, now, tz).to_lowercase_first(),
    }
}

pub fn subtitle(v: &View) -> String {
    let n = v.shown().count();
    let count = if n == 1 { tr("1 device").to_string() } else { trf("{} devices", &[&n]) };
    let updated = match v.updated_secs {
        0..=59 => tr("updated just now").to_string(),
        s if s < 3600 => trf("updated {} min ago", &[&(s / 60)]),
        _ => tr("updated over an hour ago").to_string(),
    };
    let order = match v.look.sort {
        SortBy::Urgent => tr("lowest first"),
        SortBy::Name => tr("by name"),
        SortBy::Mine => tr("in your order"),
    };
    if n > 1 {
        format!("{count} \u{b7} {order} \u{b7} {updated}")
    } else {
        format!("{count} \u{b7} {updated}")
    }
}

/// The banner at the top of the main window and the panel.
#[derive(Clone, Debug, PartialEq)]
pub struct Tip {
    pub key: String,
    /// "Your mouse won't last the evening: about 3 h left. Plug it in now and it's full by 20:10."
    pub text: String,
    /// The panel's shorter one: "Plug in your mouse now: about 3 h left, and it's full by 20:10."
    pub short: String,
}

/// "your mouse", or its name when there are two mice.
fn called(v: &View, d: &Device) -> String {
    let same = v.shown().filter(|x| x.e.kind == d.e.kind).count();
    if same > 1 || d.e.kind == Kind::Other {
        d.e.name.clone()
    } else {
        d.e.kind.your().to_string()
    }
}

/// The device that will be empty first: a mouse with 6 h left comes before
/// earbuds at a lower level that last 3 more days. Until a device's time left
/// is learned, it's compared as if a full charge lasted 50 h.
pub fn empty_first<'a>(devices: impl Iterator<Item = &'a Device>) -> Option<&'a Device> {
    let hours = |d: &Device| d.hours_left.unwrap_or(d.level.unwrap_or(100) as f64 / 2.0);
    devices
        .filter(|d| d.online && !d.charging && d.level.is_some())
        .min_by(|a, b| hours(a).total_cmp(&hours(b)).then(a.level.cmp(&b.level)))
}

/// When a device needs charging soon: which one, and what to say.
pub fn tip(v: &View) -> Option<Tip> {
    let soon = |d: &&Device| matches!(d.tone(), Tone::Low | Tone::Critical) || d.hours_left.is_some_and(|h| h < 3.0);
    let d = empty_first(v.shown().filter(soon))?;
    let level = d.level?;
    let who = called(v, d);
    let mut cap = who.clone();
    if let Some(f) = cap.get_mut(0..1) {
        f.make_ascii_uppercase();
    }
    let local_min = (v.now as i64 + v.tz as i64).rem_euclid(1440) as f64;
    let to_midnight = (1440.0 - local_min) / 60.0;
    let left = d.hours_left.map(|h| lower_first(&left_text(h)));
    let first = match (&left, d.hours_left) {
        (Some(l), Some(h)) if h < to_midnight && local_min >= 12.0 * 60.0 => trf("{} won't last the evening: {}.", &[&cap, l]),
        (Some(l), _) => trf("{} is at {}: {}.", &[&cap, &pct(level), l]),
        _ => trf("{} is at {}.", &[&cap, &pct(level)]),
    };
    let full_by = history::charge_per_hour(&d.history).map(|r| {
        let t = v.now + ((100 - level.min(100)) as f32 / r * 60.0).round() as u32;
        clock(t, v.tz)
    });
    let text = match &full_by {
        Some(c) => trf("{} Plug it in now and it's full by {}.", &[&first, c]),
        None => trf("{} Plug it in soon.", &[&first]),
    };
    let short = match (&left, &full_by) {
        (Some(l), Some(c)) => trf("Plug in {} now: {}, and it's full by {}.", &[&who, l, c]),
        (Some(l), None) => trf("Plug in {} soon: {}.", &[&who, l]),
        (None, Some(c)) => trf("Plug in {} now: it's at {}, and full by {}.", &[&who, &pct(level), c]),
        (None, None) => trf("Plug in {} soon: it's at {}.", &[&who, &pct(level)]),
    };
    Some(Tip { key: d.key.clone(), text, short })
}

/// The tip's button: "Remind me at 22:00", or what's already set.
pub fn remind_label(v: &View) -> String {
    match v.look.remind_at {
        Some(t) if t > v.now => trf("Reminder set for {}", &[&clock(t, v.tz)]),
        _ => {
            let local_min = (v.now as i64 + v.tz as i64).rem_euclid(1440);
            if local_min < 21 * 60 + 30 {
                tr("Remind me at 22:00").to_string()
            } else {
                tr("Remind me in 1 hour").to_string()
            }
        }
    }
}

/// When "Remind me…" fires, from now.
pub fn remind_time(now: u32, tz: i32) -> u32 {
    let local_min = (now as i64 + tz as i64).rem_euclid(1440);
    if local_min < 21 * 60 + 30 {
        crate::look::next_local(now, tz, 22)
    } else {
        now + 60
    }
}

// ------------------------------------------------------------------ time

/// Days from 1970-01-01 to a date (proleptic Gregorian).
pub fn days_from_civil(y: i32, m: u32, d: u32) -> i32 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m as i32 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d as i32 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

fn local(t: u32, tz: i32) -> i64 {
    t as i64 + tz as i64
}

pub fn clock(t: u32, tz: i32) -> String {
    let m = local(t, tz).rem_euclid(1440);
    format!("{:02}:{:02}", m / 60, m % 60)
}

/// "Sun", "Mon"… (0 is Sunday).
fn day_name(d: i64) -> &'static str {
    match d.rem_euclid(7) {
        0 => tr("Sun"),
        1 => tr("Mon"),
        2 => tr("Tue"),
        3 => tr("Wed"),
        4 => tr("Thu"),
        5 => tr("Fri"),
        _ => tr("Sat"),
    }
}

fn weekday(t: u32, tz: i32) -> &'static str {
    // 1970-01-01 was a Thursday.
    day_name(local(t, tz).div_euclid(1440) + 4)
}

/// "Today 14:20", "Yesterday 21:05", "Mon 09:12", "12 days ago".
pub fn when_text(t: u32, now: u32, tz: i32) -> String {
    let (day, today) = (local(t, tz).div_euclid(1440), local(now, tz).div_euclid(1440));
    match today - day {
        0 => trf("Today {}", &[&clock(t, tz)]),
        1 => trf("Yesterday {}", &[&clock(t, tz)]),
        2..=6 => format!("{} {}", weekday(t, tz), clock(t, tz)),
        n => trf("{} days ago", &[&n]),
    }
}

pub fn drain_text(per_hour: f32) -> String {
    if per_hour < 1.0 {
        trf("Under {} an hour", &[&pct(1)])
    } else {
        trf("{} an hour", &[&pct(per_hour.round() as u32)])
    }
}

// ------------------------------------------------------------------ charts

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Range {
    Day,
    Week,
}

impl Range {
    pub fn minutes(self) -> u32 {
        match self {
            Range::Day => 24 * 60,
            Range::Week => 7 * 24 * 60,
        }
    }
}

/// How a stretch of the line is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ink {
    Normal,
    Low,
    Charging,
    Off,
}

/// A piece of the chart line: x from 0 (start) to 1 (now, or last on),
/// y from 0 (empty) to 1 (full).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seg {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
    pub ink: Ink,
}

/// The readings kept, cut where Voltray saw nothing (device off, PC asleep);
/// the last stretch reaches "now" while the device is on.
fn stretches(d: &Device, now: u32) -> Vec<Vec<(u32, u8, bool)>> {
    let mut out = Vec::new();
    let mut pts: Vec<(u32, u8, bool)> = Vec::new();
    for s in &d.history {
        match s.level {
            Some(l) => {
                if pts.last().is_some_and(|&(t, _, _)| s.t - t > GAP_MIN) {
                    out.push(std::mem::take(&mut pts));
                }
                pts.push((s.t, l, s.charging));
            }
            None => out.push(std::mem::take(&mut pts)),
        }
    }
    if d.online {
        if let (Some(&(t, _, c)), Some(level)) = (pts.last(), d.level) {
            if now > t && now - t <= GAP_MIN {
                pts.push((now, level, c && d.charging));
            }
        }
    }
    out.push(pts);
    out.retain(|p| p.len() > 1);
    out
}

fn ink(d: &Device, charging: bool, lowest: u8) -> Ink {
    if !d.online {
        Ink::Off
    } else if charging {
        Ink::Charging
    } else if lowest <= d.e.warn {
        Ink::Low
    } else {
        Ink::Normal
    }
}

/// The most time in use a card's chart shows, in minutes.
const USE_MAX: u32 = 24 * 60;

/// A stretch of use on a chart: from when to when, and where (x from 0 to 1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Span {
    pub t0: u32,
    pub t1: u32,
    pub x0: f32,
    pub x1: f32,
}

/// A chart of time in use: one use after the other over the whole width, the
/// time the device was off takes no room.
#[derive(Clone, Debug, Default)]
pub struct UseChart {
    pub segs: Vec<Seg>,
    pub spans: Vec<Span>,
    /// Minutes in use from one side to the other.
    pub minutes: u32,
}

/// On a card: the last hours of use, up to `USE_MAX` of them.
pub fn card_chart(d: &Device, now: u32) -> UseChart {
    use_chart(d, now, 0, USE_MAX)
}

/// On a device's page: its use in the last day or week.
pub fn page_chart(d: &Device, range: Range, now: u32) -> UseChart {
    use_chart(d, now, now.saturating_sub(range.minutes()), u32::MAX)
}

/// The use since `from`, only the latest `max` minutes of it. A level that
/// changed while the device was off (charged) is a straight step.
fn use_chart(d: &Device, now: u32, from: u32, max: u32) -> UseChart {
    let mut all = stretches(d, now);
    all.retain(|p| p[p.len() - 1].0 > from.max(p[0].0));
    let minutes = all.iter().map(|p| p[p.len() - 1].0 - p[0].0.max(from)).sum::<u32>().min(max);
    let x = |after: u32| 1.0 - after as f32 / minutes as f32;
    let (mut segs, mut spans): (Vec<Seg>, Vec<Span>) = (Vec::new(), Vec::new());
    // From the latest backwards: `after` is how many minutes in use came later.
    let mut after = 0u32;
    for pts in all.iter().rev() {
        if after >= minutes {
            break;
        }
        let end = pts[pts.len() - 1].0;
        let mut span = Span { t0: end, t1: end, x0: x(after), x1: x(after) };
        for w in pts.windows(2).rev() {
            let ((ta, la, ca), (tb, lb, _)) = (w[0], w[1]);
            // Cut at the start of the chart.
            let take = (tb - ta).min(tb.saturating_sub(from)).min(minutes - after);
            if take == 0 {
                continue;
            }
            let (x1, y1) = (x(after), lb as f32 / 100.0);
            if let Some(next) = segs.last().copied().filter(|n| n.y0 != y1) {
                let low = lb.min((next.y0 * 100.0).round() as u8);
                segs.push(Seg { x0: x1, y0: y1, x1, y1: next.y0, ink: ink(d, false, low) });
            }
            after += take;
            let y0 = (lb as f32 + (la as f32 - lb as f32) * take as f32 / (tb - ta) as f32) / 100.0;
            segs.push(Seg { x0: x(after), y0, x1, y1, ink: ink(d, ca, la.min(lb)) });
            (span.t0, span.x0) = (tb - take, x(after));
        }
        spans.push(span);
    }
    segs.reverse();
    spans.reverse();
    UseChart { segs, spans, minutes }
}

/// Joins neighbouring pieces of the line until each spans at least `min_dx`,
/// so a level read every 10 minutes in 1% steps doesn't draw as a staircase.
/// Every piece still starts and ends on a real reading.
pub fn simplify(segs: &[Seg], min_dx: f32) -> Vec<Seg> {
    let mut out: Vec<Seg> = Vec::new();
    for s in segs {
        if let Some(last) = out.last_mut() {
            let joined = (last.x1 - s.x0).abs() < 1e-6 && (last.y1 - s.y0).abs() < 1e-6 && last.ink == s.ink;
            if joined && s.x1 - last.x0 < min_dx {
                last.x1 = s.x1;
                last.y1 = s.y1;
                continue;
            }
        }
        out.push(*s);
    }
    out
}

/// Labels under a page's chart: (x from 0 to 1, text). The day: when each use
/// started, every 6 hours on the clock in a long one, and "Now" (or when it was
/// last on). The week: each day's name, in the middle of its use.
pub fn ticks(spans: &[Span], online: bool, range: Range, now: u32, tz: i32) -> Vec<(f32, String)> {
    let mut out = Vec::new();
    match range {
        Range::Day => {
            for s in spans {
                out.push((s.x0, clock(s.t0, tz)));
                let (a, b) = (local(s.t0, tz), local(s.t1, tz));
                let mut t = (a.div_euclid(360) + 1) * 360;
                while t < b {
                    let x = s.x0 + (s.x1 - s.x0) * (t - a) as f32 / (b - a) as f32;
                    if x - s.x0 > 0.12 && s.x1 - x > 0.06 {
                        let m = t.rem_euclid(1440);
                        out.push((x, format!("{:02}:{:02}", m / 60, m % 60)));
                    }
                    t += 360;
                }
            }
            if let Some(last) = spans.last() {
                out.push((1.0, if online { tr("Now").to_string() } else { clock(last.t1, tz) }));
            }
        }
        Range::Week => {
            let today = local(now, tz).div_euclid(1440);
            for (day, x0, x1) in days(spans, tz) {
                let name = if day == today { tr("Today") } else { day_name(day + 4) };
                out.push(((x0 + x1) / 2.0, name.to_string()));
            }
        }
    }
    out
}

/// Each day with some use: (local day, where it starts, where it ends).
fn days(spans: &[Span], tz: i32) -> Vec<(i64, f32, f32)> {
    let mut out: Vec<(i64, f32, f32)> = Vec::new();
    for s in spans {
        let (a, b) = (local(s.t0, tz), local(s.t1, tz));
        let x = |t: i64| s.x0 + (s.x1 - s.x0) * (t - a) as f32 / (b - a) as f32;
        for day in a.div_euclid(1440)..=(b - 1).div_euclid(1440) {
            let (x0, x1) = (x((day * 1440).max(a)), x(((day + 1) * 1440).min(b)));
            match out.last_mut() {
                Some(last) if last.0 == day => last.2 = x1,
                _ => out.push((day, x0, x1)),
            }
        }
    }
    out
}

/// Faint lines on a page's chart (x from 0 to 1): where a use starts after a
/// time off, or where a day starts on the week's.
pub fn breaks(spans: &[Span], range: Range, tz: i32) -> Vec<f32> {
    match range {
        Range::Day => spans.iter().skip(1).map(|s| s.x0).collect(),
        Range::Week => days(spans, tz).iter().skip(1).map(|d| d.1).collect(),
    }
}

/// The four figures on a device's page: (label, value).
pub fn stats(d: &Device, now: u32, tz: i32) -> [(&'static str, String); 4] {
    let unknown = || tr("Not known yet").to_string();
    let rate = d.drain();
    let left = if !d.online {
        "\u{2014}".to_string()
    } else if d.charging {
        tr("Charging").to_string()
    } else {
        d.hours_left.map_or_else(unknown, duration_text)
    };
    let charged = if d.online && d.charging {
        tr("Charging now").to_string()
    } else {
        history::last_charged(&d.history).map_or_else(|| tr("Not seen yet").to_string(), |t| when_text(t, now, tz))
    };
    [
        (tr("Time left"), left),
        (tr("Uses"), rate.map_or_else(unknown, drain_text)),
        (tr("Last charged"), charged),
        (tr("A full charge lasts"), d.full_charge().map_or_else(unknown, |(h, _)| duration_text(h))),
    ]
}

/// How far the battery health figure can be trusted, for "How it's read".
/// `guessed`: the device doesn't say when it charges.
pub fn quality_text(q: Quality, guessed: bool) -> String {
    match q {
        Quality::Precise => tr("Precise: exact levels and charging").to_string(),
        Quality::Good => tr("Good: the level comes from the battery's voltage").to_string(),
        Quality::Rough if guessed => tr("Rough: charging is only guessed").to_string(),
        Quality::Rough => tr("Rough: the level moves in big steps").to_string(),
    }
}

/// Battery health on a device's page.
#[derive(Clone, Debug, PartialEq)]
pub struct HealthText {
    /// "About 31 h", or "Not known yet".
    pub value: String,
    /// "3 h less than in May".
    pub compare: String,
    /// "Normal wear", and its colour.
    pub label: &'static str,
    pub tone: Tone,
    /// The line at the bottom: what the figure comes from.
    pub note: String,
}

fn hours_text(h: f32) -> String {
    let h = h.round().max(1.0) as u32;
    trf("{} h", &[&h])
}

/// `full`: the device's `full_charge`.
pub fn health_text(s: &Summary, full: Option<(f64, bool)>, kind: Kind) -> HealthText {
    let the = kind.the();
    let value = full.map_or_else(|| tr("Not known yet").to_string(), |(h, _)| duration_text(h));
    let compare = match (s.ratio(), s.latest, s.first) {
        (Some(r), Some((_, lh)), Some((fm, fh))) => {
            let month = health::month_name(fm);
            if (r - 1.0).abs() < 0.05 {
                trf("About the same as in {}", &[&month])
            } else if lh < fh {
                trf("{} less than in {}", &[&hours_text(fh - lh), &month])
            } else {
                trf("{} more than in {}", &[&hours_text(lh - fh), &month])
            }
        }
        (_, Some(_), _) => tr("Compared after two months of use").to_string(),
        _ if full.is_some() => tr("A first estimate, from the last few days").to_string(),
        _ => tr("Needs about a week of normal use").to_string(),
    };
    let (label, tone) = match s.ratio() {
        Some(r) if r >= 0.8 => (tr("Normal wear"), Tone::Charging),
        Some(r) if r >= 0.6 => (tr("Wearing"), Tone::Low),
        Some(_) => (tr("Worn"), Tone::Critical),
        None => (tr("Learning"), Tone::Off),
    };
    let used = s.this_month.minutes as f32 / 60.0;
    let month = health::month_name(s.month);
    let note = if s.this_month.enough() {
        trf("From {} of use in {}. Only time {} is on and not charging counts.", &[&hours_text(used), &month, &the])
    } else if used >= 1.0 {
        trf("{} so far: {} of use. A month counts after about a week of normal use.", &[&month, &hours_text(used)])
    } else {
        trf("Only time {} is on and not charging counts. A month needs about a week of normal use.", &[&the])
    };
    HealthText { value, compare, label, tone, note }
}

/// A device's alerts in a few words: "Low at 20%, and charged", or "No alerts".
pub fn alerts_text(e: &crate::prefs::Effective) -> String {
    match (e.low_alert, e.charged_alert) {
        (true, true) => trf("Low at {}, and charged", &[&pct(e.warn)]),
        (true, false) => trf("Low at {}", &[&pct(e.warn)]),
        (false, true) => tr("When charged").to_string(),
        (false, false) => tr("No alerts").to_string(),
    }
}

/// "Alerts for this mouse".
pub fn alerts_title(kind: Kind) -> String {
    trf("Alerts for {}", &[&kind.this()])
}

/// The sample headset's key: the model that has been tried, so it has its tick.
pub const SAMPLE_HEADSET: &str = "ss:2232";

/// The level `h` hours ago of a device at `level` that uses `per_hour` and is
/// plugged in at 40%, back at 100% in 2 and a half hours; and whether it was
/// charging then.
fn sample_level(level: u8, charging: bool, per_hour: f32, h: f32) -> (u8, bool) {
    const LOW: f32 = 40.0;
    const CHARGE: f32 = 60.0 / 2.5;
    // Everything in hours since it was last full: how long until 40%, a whole
    // cycle with its charge, where it is now, and where it was then.
    let drain = 60.0 / per_hour;
    let cycle = drain + 60.0 / CHARGE;
    let now = if charging { drain + (level as f32 - LOW) / CHARGE } else { (100.0 - level as f32) / per_hour };
    let since = h <= now;
    let t = if since { now - h } else { (now - h).rem_euclid(cycle) };
    // On battery now, it may have gone under 40%.
    if t <= drain || (since && !charging) {
        ((100.0 - t * per_hour).round() as u8, false)
    } else {
        ((LOW + (t - drain) * CHARGE).round() as u8, true)
    }
}

/// The devices in `--snapshot` and the previews, the same in the window and in
/// the panel, lowest first, with a week of history. The headset lasts as long
/// as its battery health says (`health::sample`).
pub fn sample_devices(now: u32) -> Vec<Device> {
    let defaults = Defaults { warn: 20, low_alerts: true, charged_alerts: false };
    let dev = |key: &str, kind: Kind, name: &str, source: &str, level: u8, online: bool, charging: bool, per_hour: f32| Device {
        key: key.into(),
        kind,
        model: name.into(),
        source: source.into(),
        e: Pref::default().effective(name, kind, defaults),
        level: Some(level),
        online,
        silent: false,
        asks: None,
        charging,
        charging_guessed: false,
        hours_left: (online && !charging).then(|| level as f64 / per_hour as f64),
        buds: None,
        // One that's off was last seen 10 minutes ago.
        history: (u32::from(!online)..=7 * 144)
            .rev()
            .map(|i| {
                let (level, charging) = sample_level(level, charging, per_hour, i as f32 / 6.0);
                Sample { t: now - i * 10, level: Some(level), charging }
            })
            .collect(),
        check: None,
        health: (kind == Kind::Headset).then(|| health::sample(now, 60)),
    };
    vec![
        dev("m", Kind::Mouse, "PRO Wireless", "Logitech G HUB", 18, true, false, 3.0),
        dev("c", Kind::Controller, "Xbox Wireless Controller", "Bluetooth", 61, true, true, 2.0),
        dev(SAMPLE_HEADSET, Kind::Headset, "Arctis Nova 5", "SteelSeries dongle", 80, true, false, 3.2),
        dev("k", Kind::Keyboard, "Desk keyboard", "Bluetooth", 64, false, false, 1.0),
    ]
}

/// The left button going down in the name box.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Press {
    /// The box didn't have the keyboard yet.
    First,
    Again,
    Double,
    /// Right after a double click.
    Triple,
}

/// Does this press select the whole name, so that typing replaces it? The
/// first one does on a name nobody typed (`untouched`: a device's USB name on
/// "Help add this device"); the others put the caret where they land.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn selects_all(press: Press, untouched: bool) -> bool {
    match press {
        Press::First => untouched,
        Press::Again => false,
        Press::Double | Press::Triple => true,
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// Asked once, only with a level to compare and on a model nobody confirmed.
    #[test]
    fn is_this_level_right() {
        let razer = || Device { source: "Razer (dongle)".into(), model: "Razer Viper V3 Pro".into(), ..device("rz:razer viper v3 pro", Kind::Mouse, "Viper", Some(62), true, false) };
        let works = |d: &Device| d.how().into_iter().find(|r| r.0 == "Works on").unwrap();
        let mut d = razer();
        assert!(d.asks_right() && works(&d).1 == "Not confirmed on this model yet");
        for (answer, text) in [(Answer::Yes, "Works on yours"), (Answer::No, "Not confirmed on this model yet"), (Answer::Closed, "Not confirmed on this model yet")] {
            d.e.right = Some(answer);
            // No tick: that's for models in tried.rs.
            assert_eq!((d.asks_right(), works(&d)), (false, ("Works on", text.to_string(), Mark::None)));
        }
        assert!(!Device { online: false, ..razer() }.asks_right());
        assert!(!Device { level: None, ..razer() }.asks_right());
        // Confirmed, or read by something that knows every model.
        let nova = Device { source: "SteelSeries dongle".into(), ..device("ss:2232", Kind::Headset, "Arctis Nova 5", Some(80), true, false) };
        assert!(!nova.asks_right());
        for source in ["Logitech G HUB", "SteelSeries GG", "Logitech receiver", "Logitech (USB cable)", "Learned", "Bluetooth"] {
            assert!(!Device { source: source.into(), ..razer() }.asks_right(), "{source}");
        }
        // Read straight, over Bluetooth.
        assert!(Device { source: "Bluetooth".into(), key: "ps:dualshock 4".into(), model: "DualShock 4".into(), ..razer() }.asks_right());
        assert!(Device { source: "Bluetooth".into(), key: "bt:a1b2c3d4e5f6".into(), buds: Some(Buds::default()), ..razer() }.asks_right());
    }

    /// "A full charge lasts" never says two things on one page.
    #[test]
    fn one_figure_for_a_full_charge() {
        let now = 30_000_000;
        let mut d = sample_devices(now).into_iter().find(|d| d.key == SAMPLE_HEADSET).unwrap();
        let shown = |d: &Device| health_text(d.health.as_ref().unwrap(), d.full_charge(), d.e.kind);
        let (hours, measured) = d.full_charge().unwrap();
        assert!(measured);
        assert_eq!(stats(&d, now, 0)[3].1, shown(&d).value);
        // Too little use for battery health yet: both show the last days' figure.
        d.health = Some(health::Health::default().summary(&d.key, &d.source, now, 0));
        let (recent, measured) = d.full_charge().unwrap();
        assert!(!measured && recent != hours);
        assert_eq!(stats(&d, now, 0)[3].1, shown(&d).value);
        assert!(shown(&d).compare.starts_with("A first estimate"));
        d.history.clear();
        assert_eq!(stats(&d, now, 0)[3].1, "Not known yet");
        assert_eq!(shown(&d).value, "Not known yet");
    }

    #[test]
    fn everything_asleep() {
        let d = |key: &str, kind, name: &str, level, paired| Asleep { key: key.into(), kind, name: name.into(), level, paired };
        let mut list = vec![
            d("h", Kind::Headset, "Arctis Nova 5", Some(47), false),
            d("m", Kind::Mouse, "PRO Wireless", None, false),
            d("c", Kind::Controller, "Xbox Wireless Controller", Some(30), true),
        ];
        assert_eq!(asleep_tip(&list), "Controller 30%, off\nHeadset 47%, asleep\nMouse, asleep");
        assert_eq!(asleep_first(&list).unwrap().key, "c");
        // Two of a kind go by name.
        list.push(d("h2", Kind::Headset, "Cloud III", Some(12), false));
        assert!(asleep_tip(&list).starts_with("Cloud III 12%, asleep\n"));
        // Windows cuts a tooltip at 127: whole lines only.
        let many: Vec<Asleep> = (0..9u8).map(|i| d(&i.to_string(), Kind::Headset, "SteelSeries Arctis Nova 7 Wireless", Some(i), false)).collect();
        let tip = asleep_tip(&many);
        assert!(tip.encode_utf16().count() <= 127 && tip.ends_with(", asleep"));
        assert_eq!(asleep_tip(&[]), "");
        assert_eq!(asleep_first(&[]), None);
    }
    use crate::prefs::{Defaults, Pref};

    pub const NOW: u32 = 29_000_000; // a Wednesday, 21:20 UTC

    pub fn device(key: &str, kind: Kind, name: &str, level: Option<u8>, online: bool, charging: bool) -> Device {
        let e = Pref::default().effective(name, kind, Defaults { warn: 20, low_alerts: false, charged_alerts: false });
        Device {
            key: key.into(),
            model: name.into(),
            kind,
            source: "Logitech G HUB".into(),
            e,
            level,
            online,
            silent: false,
            asks: None,
            charging,
            charging_guessed: false,
            hours_left: None,
            buds: None,
            history: Vec::new(),
            check: None,
            health: None,
        }
    }

    pub fn view(devices: Vec<Device>) -> View {
        View {
            devices,
            now: NOW,
            tz: 60,
            updated_secs: 5,
            look: Look::default(),
            defaults: Defaults { warn: 20, low_alerts: false, charged_alerts: false },
            autostart: true,
            overlay: Default::default(),
            add: AddView::default(),
            ask: Default::default(),
            unread: Vec::new(),
            polled: true,
            help: None,
            update: UpdateView::None,
            show: [true; Kind::ALL.len()],
            hide_offline: true,
            fix: Default::default(),
        }
    }

    fn s(t: u32, level: Option<u8>, charging: bool) -> Sample {
        Sample { t, level, charging }
    }

    #[test]
    fn earbuds_with_a_level_each() {
        let side = |level, charging| Some(Side { level, charging });
        let mut d = device("b", Kind::Earbuds, "AirPods Pro", Some(15), true, false);
        assert!(d.gauges().is_empty(), "one level: one bar");
        d.buds = Some(Buds { left: side(70, false), right: side(15, false), case: None });
        assert_eq!(buds_text(&d.buds.unwrap()), "Left 70%, right 15%");
        let tones = |d: &Device| d.gauges().iter().map(|g| (g.label, g.level, g.tone)).collect::<Vec<_>>();
        assert_eq!(tones(&d), [("Left", Some(70), Tone::Normal), ("Right", Some(15), Tone::Low)]);
        d.buds = Some(Buds { left: side(9, true), right: None, case: side(8, false) });
        assert_eq!(tones(&d), [("Left", Some(9), Tone::Charging), ("Right", None, Tone::Off), ("Case", Some(8), Tone::Critical)]);
        assert_eq!(buds_text(&d.buds.unwrap()), "Left 9% \u{2013} charging, right away");
        // Shown as something else than earbuds: one bar.
        d.e.kind = Kind::Headset;
        assert!(d.gauges().is_empty());
    }

    #[test]
    fn sample_devices_make_sense() {
        let devices = sample_devices(NOW);
        let levels: Vec<_> = devices.iter().map(|d| d.level).collect();
        assert_eq!(levels, [Some(18), Some(61), Some(80), Some(64)]);
        for d in &devices {
            let last = d.history.last().unwrap();
            assert_eq!((last.t, last.level, last.charging), (NOW - if d.online { 0 } else { 10 }, d.level, d.charging), "{}: ends with now", d.model);
            assert!(d.history.iter().all(|s| (18..=100).contains(&s.level.unwrap())), "{}", d.model);
            assert!(d.history.iter().any(|s| s.charging), "{}: charged in the week", d.model);
        }
        // The headset's page says the same in its figures and in its health.
        let h = devices.iter().find(|d| d.key == SAMPLE_HEADSET).unwrap();
        assert_eq!(duration_text(100.0 / h.drain().unwrap() as f64), "About 31 h");
        assert_eq!(h.hours_left.map(duration_text).as_deref(), Some("About 25 h"));
    }

    #[test]
    fn the_tick_is_for_models_someone_tried() {
        let works = |key: &str, model: &str, source: &str| {
            let mut d = device(key, Kind::Headset, model, Some(68), true, false);
            d.source = crate::panel_model::source_label(source).to_string();
            let (_, text, mark) = d.how().into_iter().find(|r| r.0 == "Works on").unwrap();
            (text, mark)
        };
        let not_yet = ("Not confirmed on this model yet".to_string(), Mark::None);
        assert_eq!(works("ss:2232", "SteelSeries Arctis Nova 5", "SteelSeries dongle"), ("Confirmed on this model".into(), Mark::Ok));
        assert_eq!(works("ss:12ad", "SteelSeries Arctis 7", "SteelSeries dongle"), not_yet);
        assert_eq!(works("ps:dualsense", "DualSense", "USB cable"), not_yet);
        assert_eq!(works("ps:dualshock 4", "DualShock 4", "Bluetooth (PlayStation)"), not_yet);
        assert_eq!(works("xb:1", "Xbox Wireless Controller", "Xbox wireless"), not_yet);
        assert_eq!(works("hid:1b1c:0a6b", "Corsair Virtuoso", "Corsair (dongle)"), not_yet);
        // A source or a protocol nobody listed: never a tick by default.
        assert_eq!(works("x", "Something new", "New brand (radio)"), not_yet);
        assert_eq!(works("lg:g915", "G915", "Logitech G HUB"), ("Any device G HUB shows".into(), Mark::None));
        assert_eq!(works("bt:a1b2c3d4e5f6", "Some speaker", "Bluetooth (Windows)").1, Mark::None);
    }

    #[test]
    fn checked_line() {
        let mut d = device("h", Kind::Headset, "Arctis Nova 5", Some(68), true, false);
        d.source = "SteelSeries GG".into();
        d.check = Some(Check { from: "SteelSeries dongle", level: Some(68) });
        assert_eq!(d.checked(), Some(("The dongle says 68% too".into(), Mark::Ok)));
        d.check = Some(Check { from: "SteelSeries dongle", level: Some(66) });
        assert_eq!(d.checked(), Some(("The dongle says 66%; showing GG's 68%".into(), Mark::Differs)));
        d.source = "SteelSeries dongle".into();
        d.check = Some(Check { from: "SteelSeries GG", level: None });
        assert_eq!(d.checked(), Some(("No number from SteelSeries GG this time".into(), Mark::None)));
        d.check = None;
        assert_eq!(d.checked(), Some(("Only the dongle: SteelSeries GG isn't open".into(), Mark::None)));
        assert_eq!(d.how().len(), 4);
        // Nothing to compare with: no line.
        d.source = "Bluetooth".into();
        assert_eq!(d.checked(), None);
        assert_eq!(d.how().len(), 3);
        // G HUB without a receiver reading: no line either.
        d.source = "Logitech G HUB".into();
        assert_eq!(d.checked(), None);
    }

    #[test]
    fn dates() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(days_from_civil(2026, 12, 18), 20805);
        assert_eq!(clock(NOW, 0), "21:20");
        assert_eq!(clock(NOW, 60), "22:20");
        assert_eq!(weekday(NOW, 0), "Wed");
        assert_eq!(weekday(days_from_civil(2026, 12, 18) as u32 * 1440, 0), "Fri");
        assert_eq!(when_text(NOW - 30, NOW, 60), "Today 21:50");
        assert_eq!(when_text(NOW - 23 * 60, NOW, 60), "Yesterday 23:20");
        assert_eq!(when_text(NOW - 3 * 1440, NOW, 0), "Sun 21:20");
        assert_eq!(when_text(NOW - 9 * 1440, NOW, 0), "9 days ago");
        assert_eq!(duration_text(3.2), "About 3 h");
        assert_eq!(drain_text(0.4), "Under 1% an hour");
        assert_eq!(drain_text(5.4), "5% an hour");
    }

    #[test]
    fn order_tip_and_words() {
        let mut m = device("m", Kind::Mouse, "PRO Wireless", Some(18), true, false);
        m.hours_left = Some(0.7);
        let h = device("h", Kind::Headset, "Arctis Nova 5", Some(80), true, false);
        let c = device("c", Kind::Controller, "Xbox Wireless Controller", Some(61), true, true);
        let k = device("k", Kind::Keyboard, "G-LAB", Some(64), false, false);
        let mut v = view(vec![k, h, c, m]);
        arrange(&mut v.devices, &v.look);
        let keys: Vec<&str> = v.devices.iter().map(|d| d.key.as_str()).collect();
        assert_eq!(keys, ["m", "c", "h", "k"]);
        assert_eq!(subtitle(&v), "4 devices \u{b7} lowest first \u{b7} updated just now");
        let t = tip(&v).unwrap();
        assert_eq!(t.text, "Your mouse won't last the evening: about 40 min left. Plug it in soon.");
        assert_eq!(t.short, "Plug in your mouse soon: about 40 min left.");
        assert_eq!(v.devices[0].status(), "Low");
        assert_eq!(v.devices[1].status(), "Charging");
        assert_eq!(v.devices[2].status(), "In use");
        assert_eq!(v.devices[3].status(), "Asleep");
        assert_eq!(v.devices[3].footer(NOW, 60), "Last seen at 64%");
        assert_eq!(v.devices[0].footer(NOW, 60), "About 40 min left");
        // Charged before at 60 points an hour: when it's full.
        v.devices[0].history = (0..4).map(|i| s(NOW - 600 + i * 10, Some((40 + i * 10) as u8), true)).collect();
        assert!(tip(&v).unwrap().text.ends_with("Plug it in now and it's full by 23:42."), "{:?}", tip(&v));
        v.devices[1].history = v.devices[0].history.clone();
        assert_eq!(v.devices[1].footer(NOW, 60), "Full in about 40 min");
        // Asleep with a history: its last level and when.
        v.devices[3].history = vec![s(NOW - 20, Some(72), false)];
        assert_eq!(v.devices[3].footer(NOW, 60), "72% 20 min ago");
        // Two asleep: the one last seen lower comes first, whatever its name.
        let mut z = device("z", Kind::Headset, "Zebra", None, false, false);
        z.history = vec![s(NOW - 900, Some(47), false)];
        let mut asleep = vec![v.devices[3].clone(), device("a", Kind::Mouse, "Never seen", None, false, false), z];
        sort(&mut asleep);
        assert_eq!(asleep.iter().map(|d| d.key.as_str()).collect::<Vec<_>>(), ["z", "k", "a"]);
        // Hidden devices go last and don't count.
        v.devices[2].e.hidden = true;
        arrange(&mut v.devices, &v.look);
        assert_eq!(v.devices.last().unwrap().key, "h");
        assert_eq!(subtitle(&v), "3 devices \u{b7} lowest first \u{b7} updated just now");
        // Your order.
        v.look.reorder(&["k".into(), "m".into(), "c".into()], "k", None);
        arrange(&mut v.devices, &v.look);
        let keys: Vec<&str> = v.devices.iter().map(|d| d.key.as_str()).collect();
        assert_eq!(keys, ["m", "c", "k", "h"]);
        v.devices.retain(|d| d.key != "m");
        assert_eq!(tip(&v), None);
        assert_eq!(remind_label(&v), "Remind me in 1 hour");
        assert_eq!(alerts_title(Kind::Mouse), "Alerts for this mouse");
    }

    #[test]
    fn the_tip_is_for_the_device_that_runs_out_first() {
        let mut m = device("m", Kind::Mouse, "PRO Wireless", Some(18), true, false);
        let mut b = device("b", Kind::Earbuds, "Arctis GameBuds", Some(15), true, false);
        let mut h = device("h", Kind::Headset, "Arctis Nova 5", Some(40), true, false);
        let key = |list: &[&Device]| tip(&view(list.iter().map(|d| (*d).clone()).collect())).map(|t| t.key);
        // Nothing learned yet: the lowest.
        assert_eq!(key(&[&m, &b, &h]).as_deref(), Some("b"));
        // The lowest lasts days, the other one hours.
        m.hours_left = Some(6.0);
        b.hours_left = Some(72.0);
        assert_eq!(key(&[&m, &b, &h]).as_deref(), Some("m"));
        // Not low, but empty in two hours.
        h.hours_left = Some(2.0);
        assert_eq!(key(&[&m, &b, &h]).as_deref(), Some("h"));
        // Charging or off: never.
        h.charging = true;
        m.online = false;
        assert_eq!(key(&[&m, &b, &h]).as_deref(), Some("b"));
        // Very low and not learned yet comes before a low one with hours left.
        b.level = Some(5);
        b.hours_left = None;
        m.online = true;
        assert_eq!(key(&[&m, &b]).as_deref(), Some("b"));
    }

    #[test]
    fn page_chart_is_cut_at_its_start_and_reaches_now() {
        let mut d = device("m", Kind::Mouse, "PRO Wireless", Some(50), true, false);
        let start = NOW - 1440;
        d.history = vec![
            s(start - 10, Some(90), false), // before the range: cut at its start
            s(start + 10, Some(88), false),
            s(start + 20, Some(87), false),
            s(start + 30, None, false), // off
            s(start + 600, Some(30), true),
            s(start + 610, Some(32), true),
            s(start + 900, Some(19), false), // after a hole
            s(start + 910, Some(18), false),
            s(NOW - 10, Some(50), false),
        ];
        let c = page_chart(&d, Range::Day, NOW);
        assert_eq!((c.minutes, c.spans.len()), (50, 4));
        assert_eq!((c.segs[0].x0, c.segs.last().unwrap().x1), (0.0, 1.0));
        assert!((c.segs[0].y0 - 0.89).abs() < 0.001, "cut halfway: {}", c.segs[0].y0);
        assert_eq!(c.spans[0].t0, start);
        assert!(c.segs.iter().any(|s| s.ink == Ink::Charging) && c.segs.iter().any(|s| s.ink == Ink::Low));
        assert_eq!(breaks(&c.spans, Range::Day, 0).len(), 3);
        d.online = false;
        assert!(page_chart(&d, Range::Day, NOW).segs.iter().all(|s| s.ink == Ink::Off));
        // Joining keeps the ends.
        let few = simplify(&c.segs, 0.9);
        assert!(few.len() < c.segs.len());
        assert_eq!((few[0].x0, few[0].y0, few.last().unwrap().y1), (0.0, c.segs[0].y0, 0.5));
        // Nothing in the range, but some before.
        d.history.truncate(1);
        d.history.insert(0, s(start - 20, Some(91), false));
        assert!(page_chart(&d, Range::Day, NOW).segs.is_empty());
        assert_eq!(card_chart(&d, NOW).minutes, 10);
    }

    #[test]
    fn a_card_shows_time_in_use_without_holes() {
        let mut d = device("m", Kind::Headset, "Arctis Nova 5", Some(70), true, false);
        d.history = vec![
            s(NOW - 5000, Some(52), false),
            s(NOW - 4980, Some(50), false),
            s(NOW - 4970, None, false), // off, charged meanwhile
            s(NOW - 3000, Some(75), false),
            s(NOW - 2980, Some(73), false),
            s(NOW - 500, Some(72), false), // alone: no time in use known
            s(NOW - 20, Some(72), false),
        ];
        let segs = card_chart(&d, NOW).segs;
        assert_eq!((segs[0].x0, segs.last().unwrap().x1), (0.0, 1.0));
        assert!(segs.windows(2).all(|w| (w[0].x1 - w[1].x0).abs() < 1e-6 && w[0].y1 == w[1].y0), "no hole: {segs:#?}");
        assert!((segs[0].x1 - 1.0 / 3.0).abs() < 1e-6, "three uses of 20 minutes, a third each");
        assert_eq!((segs[1].x0, segs[1].y0, segs[1].y1), (segs[1].x1, 0.50, 0.75), "the charge is a step");
        assert_eq!(d.footer_right(NOW), "Last 1 h of use");
        // More than a day of use: the last 24 hours of it, cut at its start.
        d.history = (0..=200).map(|i| s(NOW - (200 - i) * 10, Some(90 - (i / 10) as u8), false)).collect();
        let segs = card_chart(&d, NOW).segs;
        assert_eq!(segs[0].x0, 0.0);
        assert_eq!(segs.len(), 144);
        assert_eq!(d.footer_right(NOW), "Last 24 h of use");
        d.history.clear();
        assert!(card_chart(&d, NOW).segs.is_empty());
        assert_eq!(d.footer_right(NOW), "");
    }

    #[test]
    fn chart_labels() {
        let texts = |t: Vec<(f32, String)>| t.into_iter().map(|t| t.1).collect::<Vec<_>>();
        // On all the time.
        let mut d = device("m", Kind::Mouse, "PRO Wireless", Some(50), true, false);
        d.history = (0..=7 * 144).rev().map(|i| s(NOW - i * 10, Some(50), false)).collect();
        let day = page_chart(&d, Range::Day, NOW);
        let t = ticks(&day.spans, true, Range::Day, NOW, 60);
        assert!(t.windows(2).all(|w| w[0].0 < w[1].0));
        let t = texts(t);
        assert_eq!((t[0].clone(), t.last().unwrap().as_str()), (clock(NOW - 1440, 60), "Now"));
        assert!(t.iter().any(|t| t == "12:00"), "{t:?}");
        let week = page_chart(&d, Range::Week, NOW);
        let t = texts(ticks(&week.spans, true, Range::Week, NOW, 60));
        assert_eq!((t.len(), t.last().unwrap().as_str()), (8, "Today"), "{t:?}");
        assert_eq!(breaks(&week.spans, Range::Week, 60).len(), 7);
        // Two short uses, then off: when each started, and when it was last on.
        d.online = false;
        d.history = vec![s(NOW - 700, Some(60), false), s(NOW - 680, Some(59), false), s(NOW - 100, Some(58), false), s(NOW - 80, Some(57), false)];
        let day = page_chart(&d, Range::Day, NOW);
        let t = ticks(&day.spans, false, Range::Day, NOW, 60);
        assert_eq!(t, [(0.0, clock(NOW - 700, 60)), (0.5, clock(NOW - 100, 60)), (1.0, clock(NOW - 80, 60))]);
        assert_eq!(breaks(&day.spans, Range::Day, 60), [0.5]);
    }

    #[test]
    fn figures() {
        let mut d = device("m", Kind::Mouse, "PRO Wireless", Some(80), true, false);
        d.history = (0..=12).map(|i| s(NOW - 120 + i * 10, Some((90 - i * 10 / 12) as u8), false)).collect();
        d.history.insert(0, s(NOW - 130, Some(60), true));
        d.hours_left = Some(16.0);
        let st = stats(&d, NOW, 0);
        assert_eq!(st[0].1, "About 16 h");
        assert_eq!(st[1].1, "5% an hour");
        assert_eq!(st[2].1, "Today 19:20");
        assert_eq!(st[3].1, "About 20 h");
        let none = device("x", Kind::Mouse, "x", None, false, false);
        assert_eq!(stats(&none, NOW, 0)[1].1, "Not known yet");
    }

    #[test]
    fn typing_replaces_a_name_nobody_typed() {
        // "Gaming KB" + typing gave "Gaming KBThe G-LAB KEYZ ELITE 300".
        assert!(selects_all(Press::First, true));
        assert!(!selects_all(Press::First, false), "their own words: only the caret moves");
        assert!(!selects_all(Press::Again, true), "to correct one letter");
        for untouched in [true, false] {
            assert!(selects_all(Press::Double, untouched));
            assert!(selects_all(Press::Triple, untouched));
        }
    }
}
