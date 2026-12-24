//! Types shared by the device providers and the tray UI.

use crate::i18n::tr;

/// What kind of device a battery belongs to. The order is the order icons
/// appear in: headset, mouse, keyboard, controller, then anything else.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    Headset,
    Earbuds,
    Mouse,
    Keyboard,
    Controller,
    Speaker,
    Other,
}

impl Kind {
    /// In English, for the diagnostics report.
    pub fn en(self) -> &'static str {
        match self {
            Kind::Headset => "Headset",
            Kind::Earbuds => "Earbuds",
            Kind::Mouse => "Mouse",
            Kind::Keyboard => "Keyboard",
            Kind::Controller => "Controller",
            Kind::Speaker => "Speaker",
            Kind::Other => "Device",
        }
    }

    /// "Mouse", "Souris": in the app's language.
    pub fn label(self) -> &'static str {
        match self {
            Kind::Headset => tr("Headset"),
            Kind::Earbuds => tr("Earbuds"),
            Kind::Mouse => tr("Mouse"),
            Kind::Keyboard => tr("Keyboard"),
            Kind::Controller => tr("Controller"),
            Kind::Speaker => tr("Speaker"),
            Kind::Other => tr("Device"),
        }
    }

    /// "the mouse", "la souris": for the middle of a sentence.
    pub fn the(self) -> &'static str {
        match self {
            Kind::Headset => tr("the headset"),
            Kind::Earbuds => tr("the earbuds"),
            Kind::Mouse => tr("the mouse"),
            Kind::Keyboard => tr("the keyboard"),
            Kind::Controller => tr("the controller"),
            Kind::Speaker => tr("the speaker"),
            Kind::Other => tr("the device"),
        }
    }

    /// "your mouse", "votre souris".
    pub fn your(self) -> &'static str {
        match self {
            Kind::Headset => tr("your headset"),
            Kind::Earbuds => tr("your earbuds"),
            Kind::Mouse => tr("your mouse"),
            Kind::Keyboard => tr("your keyboard"),
            Kind::Controller => tr("your controller"),
            Kind::Speaker => tr("your speaker"),
            Kind::Other => tr("your device"),
        }
    }

    /// "this mouse", "cette souris".
    pub fn this(self) -> &'static str {
        match self {
            Kind::Headset => tr("this headset"),
            Kind::Earbuds => tr("these earbuds"),
            Kind::Mouse => tr("this mouse"),
            Kind::Keyboard => tr("this keyboard"),
            Kind::Controller => tr("this controller"),
            Kind::Speaker => tr("this speaker"),
            Kind::Other => tr("this device"),
        }
    }

    pub const ALL: [Kind; 7] = [Kind::Headset, Kind::Earbuds, Kind::Mouse, Kind::Keyboard, Kind::Controller, Kind::Speaker, Kind::Other];

    /// Name of the saved "show this kind" setting, its default, and the menu label.
    pub fn show_setting(self) -> (&'static str, bool, &'static str) {
        match self {
            Kind::Headset => ("ShowHeadset", true, tr("Headsets")),
            Kind::Earbuds => ("ShowEarbuds", true, tr("Earbuds")),
            Kind::Mouse => ("ShowMouse", true, tr("Mice")),
            Kind::Keyboard => ("ShowKeyboard", true, tr("Keyboards")),
            Kind::Controller => ("ShowController", true, tr("Controllers")),
            Kind::Speaker => ("ShowSpeaker", true, tr("Speakers")),
            Kind::Other => ("ShowOther", false, tr("Other Bluetooth devices")),
        }
    }

    /// Where a device's icon goes among the others: headsets first, then
    /// mice, keyboards, controllers (+1 for a second device of a kind).
    pub fn order_base(self) -> u32 {
        match self {
            Kind::Headset => 100,
            Kind::Earbuds => 150,
            Kind::Mouse => 200,
            Kind::Keyboard => 300,
            Kind::Controller => 400,
            Kind::Speaker => 450,
            Kind::Other => 500,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// The device answered: battery level in percent.
    Online { level: u8, charging: bool },
    /// The receiver/dongle is there but the device itself is off or asleep.
    Offline,
    /// Connected and in use, but it doesn't say its level (a PlayStation
    /// controller over Bluetooth, until it's asked: `playstation.rs`).
    Silent,
}

/// One earbud, or the case of a pair.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Side {
    pub level: u8,
    pub charging: bool,
}

/// Earbuds that give a level for each one. None: that one is away (in its case,
/// or out of reach). The case only when it's known.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Buds {
    pub left: Option<Side>,
    pub right: Option<Side>,
    pub case: Option<Side>,
}

impl Buds {
    /// Both as one device: the lower level, charging when every known one is.
    pub fn status(&self) -> Status {
        let sides: Vec<Side> = [self.left, self.right].into_iter().flatten().collect();
        match sides.iter().map(|s| s.level).min() {
            Some(level) => Status::Online { level, charging: sides.iter().all(|s| s.charging) },
            None => Status::Offline,
        }
    }

    /// Nothing to show when neither is known.
    pub fn known(self) -> Option<Buds> {
        (self.left.is_some() || self.right.is_some()).then_some(self)
    }
}

#[derive(Clone, Debug)]
pub struct Reading {
    /// Stable identifier, used to keep the same tray icon for the same device.
    pub key: String,
    pub kind: Kind,
    pub name: String,
    pub status: Status,
    /// Human-readable origin, shown in the diagnostics report.
    pub source: &'static str,
    /// Left and right, for earbuds that tell them apart (`status` has the lower).
    pub buds: Option<Buds>,
    /// The same battery read a second way, to double-check `status`.
    pub check: Option<Check>,
}

/// A second reading of a battery: the dongle's when the vendor app gives the
/// level, or the vendor app's when it couldn't (`level: None`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Check {
    pub from: &'static str,
    pub level: Option<u8>,
}

/// Linear re-mapping with integer maths (same as HeadsetControl's `map`).
pub fn map_range(x: i32, in_min: i32, in_max: i32, out_min: i32, out_max: i32) -> i32 {
    if in_max == in_min {
        return out_min;
    }
    (x - in_min) * (out_max - out_min) / (in_max - in_min) + out_min
}

pub fn clamp_pct(x: i32) -> u8 {
    x.clamp(0, 100) as u8
}

/// Command-line options.
#[derive(Clone, Debug)]
pub struct Options {
    /// Seconds between two polls.
    pub interval: u64,
    /// Percentage at or below which the icon turns amber and a notification fires.
    pub low: u8,
    /// Print a diagnostics report and exit.
    pub list: bool,
    /// With `--list`: keep folder paths and names (for the developer's own PC).
    pub full: bool,
    /// Draw the click panel with sample devices into this folder and exit.
    pub snapshot: Option<String>,
    /// With `--snapshot`: every screen at this scale, in percent, instead of
    /// each at its own (100% or 125%).
    pub scale: Option<u32>,
    /// With `--snapshot`: in this language ("de"), not the user's.
    pub lang: Option<String>,
    /// Show a sample low-battery and a sample charged notification and exit.
    pub test_alerts: bool,
    /// Open the main window once started; if Voltray is already running,
    /// that copy opens it (a second start always does).
    pub open: bool,
    /// Started from a link (`--link URI`, the "Update now" button of the
    /// update notification): only `voltray:update` means anything.
    pub link: bool,
    /// The link asked to install the new version now.
    pub update_now: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options { interval: 20, low: 20, list: false, full: false, snapshot: None, scale: None, lang: None, test_alerts: false, open: false, link: false, update_now: false }
    }
}

/// The scheme of Voltray's one link, registered only while updates are on.
pub const SCHEME: &str = "voltray";

/// Is this `voltray:update` (as Windows may pass it: any case, with
/// slashes)? Every other link is ignored.
pub fn is_update_link(uri: &str) -> bool {
    let Some((scheme, rest)) = uri.trim().split_once(':') else { return false };
    scheme.eq_ignore_ascii_case(SCHEME) && rest.trim_matches('/').eq_ignore_ascii_case("update")
}

pub const USAGE: &str = "voltray [--interval SECONDS] [--low PERCENT] [--list [--full]]\n\n\
--interval   seconds between battery checks (default 20, minimum 10)\n\
--low        warn at or below this percentage (default 20)\n\
--list       write a diagnostics report of every detected device and exit\n\
             (paths and names removed, safe to share; add --full to keep them)\n\
--snapshot DIR   draw the click panel, tray icons, in-game overlay and main window into DIR and exit\n\
             (add --scale PERCENT, such as 200, for all of them at that size,\n\
             and --lang CODE, such as de, for another language)\n\
--test-alerts    show a sample low-battery and charged notification and exit\n\
--open       open the main window once started\n\n\
Which device types get an icon is set from the tray menu (Show).";

impl Options {
    pub fn parse<I: Iterator<Item = String>>(mut args: I) -> Result<Options, String> {
        let mut o = Options::default();
        while let Some(a) = args.next() {
            match a.as_str() {
                "--interval" => {
                    let v = args.next().ok_or("--interval needs a value")?;
                    let n: u64 = v.parse().map_err(|_| format!("invalid --interval value: {v}"))?;
                    o.interval = n.max(10);
                }
                "--low" => {
                    let v = args.next().ok_or("--low needs a value")?;
                    let n: u8 = v.parse().map_err(|_| format!("invalid --low value: {v}"))?;
                    o.low = n.min(99);
                }
                "--list" => o.list = true,
                "--full" => o.full = true,
                "--snapshot" => o.snapshot = Some(args.next().ok_or("--snapshot needs a folder")?),
                "--lang" => o.lang = Some(args.next().ok_or("--lang needs a language, such as de")?),
                "--scale" => {
                    let v = args.next().ok_or("--scale needs a value")?;
                    let n: u32 = v.parse().map_err(|_| format!("invalid --scale value: {v}"))?;
                    o.scale = Some(n.clamp(100, 400));
                }
                "--test-alerts" => o.test_alerts = true,
                "--open" => o.open = true,
                "--link" => {
                    o.link = true;
                    o.update_now = is_update_link(&args.next().unwrap_or_default());
                    // Any web page or document can open a link, and a quote in one
                    // would end the argument: whatever follows never counts.
                    return Ok(o);
                }
                "-h" | "--help" | "/?" => return Err(String::new()),
                other => return Err(format!("unknown option: {other}")),
            }
        }
        Ok(o)
    }

    /// Arguments to store in the "Start with Windows" entry.
    pub fn to_args(&self) -> String {
        let d = Options::default();
        let mut s = String::new();
        if self.interval != d.interval {
            s += &format!(" --interval {}", self.interval);
        }
        if self.low != d.low {
            s += &format!(" --low {}", self.low);
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_options() {
        let o = Options::parse(["--interval", "5", "--low", "15"].iter().map(|s| s.to_string())).unwrap();
        assert_eq!(o.interval, 10); // clamped to the minimum
        assert_eq!(o.low, 15);
        assert_eq!(o.to_args(), " --interval 10 --low 15");
        assert!(Options::parse(["--nope".to_string()].into_iter()).is_err());
        let o = Options::parse(["--snapshot", "out", "--scale", "200"].iter().map(|s| s.to_string())).unwrap();
        assert_eq!((o.snapshot.as_deref(), o.scale, o.to_args().as_str()), (Some("out"), Some(200), ""));
        // Opening the window is for this start only, never kept for "Start with Windows".
        let o = Options::parse(["--open".to_string()].into_iter()).unwrap();
        assert!(o.open);
        assert_eq!(o.to_args(), "");
        // The update link, as Windows passes it; anything else does nothing.
        for (uri, now) in [("voltray:update", true), ("VOLTRAY://update/", true), ("voltray:delete", false), ("https://x/update", false), ("", false)] {
            let o = Options::parse(["--link".to_string(), uri.to_string()].into_iter()).unwrap();
            assert!(o.link);
            assert_eq!(o.update_now, now, "{uri}");
            assert_eq!(o.to_args(), "");
        }
        // A link with a quote in it can't add options of its own.
        let o = Options::parse(["--link", "voltray:x", "--snapshot", r"\\server\share", "--list", "--nope"].iter().map(|s| s.to_string())).unwrap();
        assert!(o.link && !o.update_now && !o.list && o.snapshot.is_none());
    }

    #[test]
    fn maps_ranges() {
        assert_eq!(map_range(2, 0, 4, 0, 100), 50);
        assert_eq!(map_range(0x9A, 0x64, 0x9A, 0, 100), 100);
        assert_eq!(clamp_pct(140), 100);
    }
}
