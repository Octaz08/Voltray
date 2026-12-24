//! "Fix a problem": what Voltray checks on this PC, and one button per thing
//! it finds. Plain logic with no Windows calls, so it's tested on any OS.
//! Nothing here is ever sent anywhere.

use crate::found::{compat_entries, BtDevice, HidInfo};
use crate::hub_model::Device;
use crate::i18n::{tr, trf};
use crate::logitech;
use crate::model::{Kind, Reading, Status};

/// What a row's button does.
#[derive(Clone, Debug, PartialEq)]
pub enum Fix {
    /// Look again, after turning this device on (its key; "" for all of them).
    Check(String),
    /// Show a kind of device that's left out.
    ShowKind(Kind),
    /// Keep the icons of devices that are off.
    ShowOff,
    /// "My device isn't recognised", on this one.
    Ask(String),
    /// Windows' Bluetooth settings (the device's name keeps two rows apart).
    Bluetooth(String),
    /// Windows' taskbar settings.
    Taskbar,
    /// The device's page.
    Open(String),
    AddDevice,
}

/// Something found, why, and its button.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub kind: Kind,
    pub title: String,
    pub body: String,
    pub button: &'static str,
    pub fix: Fix,
}

/// What the check read, from the thread that asks the devices.
#[derive(Clone, Debug, Default)]
pub struct Seen {
    pub readings: Vec<Reading>,
    pub hid: Vec<HidInfo>,
    pub bt: Vec<BtDevice>,
}

/// The page, ready to draw.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct View {
    /// The devices are being asked.
    pub checking: bool,
    /// The first check isn't done yet: nothing to say.
    pub first: bool,
    pub rows: Vec<Row>,
    /// The devices that answer, by name.
    pub answering: Vec<String>,
}

fn online(r: &Reading) -> bool {
    matches!(r.status, Status::Online { .. })
}

/// The page from what was read, the names given in Voltray, and the choices
/// that leave devices out.
pub fn view(seen: Option<&Seen>, checking: bool, devices: &[Device], show: [bool; Kind::ALL.len()], hide_offline: bool) -> View {
    let Some(s) = seen else { return View { checking, first: true, ..View::default() } };
    let name = |r: &Reading| devices.iter().find(|d| d.key == r.key).map_or_else(|| r.name.clone(), |d| d.e.name.clone());
    let mut answering: Vec<String> = Vec::new();
    for r in s.readings.iter().filter(|r| online(r)) {
        let n = name(r);
        if !answering.contains(&n) {
            answering.push(n);
        }
    }
    View { checking, first: false, rows: rows(s, devices, name, show, hide_offline), answering }
}

fn rows(s: &Seen, devices: &[Device], name: impl Fn(&Reading) -> String, show: [bool; Kind::ALL.len()], hide_offline: bool) -> Vec<Row> {
    let mut out: Vec<Row> = Vec::new();

    // Devices that are there but don't answer. One seen twice (receiver and
    // cable) is fine as long as one of the two does.
    let mut off: Vec<&Reading> = Vec::new();
    for r in s.readings.iter().filter(|r| r.status == Status::Offline && !r.source.starts_with("Bluetooth")) {
        if !s.readings.iter().any(|x| x.key == r.key && online(x)) && !off.iter().any(|x| x.key == r.key) {
            off.push(r);
        }
    }
    for r in &off {
        let (title, body) = if r.source.ends_with("dongle") || r.source.ends_with("(dongle)") {
            (
                trf("{} doesn't answer", &[&name(r)]),
                trf(
                    "Its dongle is plugged in. Turn {} on. If it's already on, unplug the dongle and plug it back in, straight into the PC rather than a hub.",
                    &[&r.kind.the()],
                ),
            )
        } else {
            (trf("{} is asleep or off", &[&name(r)]), tr("Move it or press a button to wake it up.").to_string())
        };
        out.push(Row { kind: r.kind, title, body, button: tr("Check again"), fix: Fix::Check(r.key.clone()) });
    }

    // Connected, but it doesn't say its level: a PlayStation controller on Bluetooth.
    for r in s.readings.iter().filter(|r| r.status == Status::Silent && crate::playstation::waits_for_switch(&r.key, r.source)) {
        let asked = devices.iter().any(|d| d.key == r.key && d.asks == Some(true));
        let title = trf("{} doesn't give its level", &[&name(r)]);
        out.push(if asked {
            Row {
                kind: r.kind,
                title,
                body: tr("Turn it off and on again, or plug in its USB cable.").into(),
                button: tr("Check again"),
                fix: Fix::Check(r.key.clone()),
            }
        } else {
            Row {
                kind: r.kind,
                title,
                body: tr("Over Bluetooth it has to be asked first. Its page has a switch for that.").into(),
                button: tr("Open its page"),
                fix: Fix::Open(r.key.clone()),
            }
        });
    }

    // A Logitech receiver nothing answers through.
    // (Logitech headsets of the table have a dongle of their own.)
    let receiver = s.hid.iter().any(|h| h.vid == logitech::VID && h.usage_page == 0xff00);
    if receiver && !s.readings.iter().any(|r| r.source.starts_with("Logitech") && !r.key.starts_with("cat:")) {
        out.push(Row {
            kind: Kind::Mouse,
            title: tr("Nothing answers the Logitech receiver").into(),
            body: tr("Move the mouse to wake it. If it still doesn't show, plug the receiver into another USB port, or start G HUB once.").into(),
            button: tr("Check again"),
            fix: Fix::Check("receiver".into()),
        });
    }

    // Paired with Windows, but not connected.
    for d in s.bt.iter().filter(|d| !d.connected) {
        let seen = s.readings.iter().find(|r| r.name == d.name && r.source.starts_with("Bluetooth"));
        let shown = seen.map_or_else(|| d.name.clone(), &name);
        out.push(Row {
            kind: seen.map_or(Kind::Other, |r| r.kind),
            title: trf("{} isn't connected", &[&shown]),
            body: tr("It's paired with Windows, but off or too far away. Turn it on to see its battery.").into(),
            button: tr("Bluetooth settings"),
            fix: Fix::Bluetooth(d.name.clone()),
        });
    }

    // Gaming devices that can't be read yet.
    let mut asked: Vec<String> = Vec::new();
    for e in compat_entries(&s.readings, &s.hid).iter().filter(|e| e.status == "unsupported") {
        let key = format!("hid:{:04x}:{:04x}", e.vid, e.pid);
        if asked.contains(&key) {
            continue;
        }
        let what = if e.product.is_empty() { format!("{:04X}:{:04X}", e.vid, e.pid) } else { e.product.clone() };
        let kind = match e.kind {
            "headset" => Kind::Headset,
            "mouse" => Kind::Mouse,
            "keyboard" => Kind::Keyboard,
            "controller" => Kind::Controller,
            _ => Kind::Other,
        };
        out.push(Row {
            kind,
            title: trf("{} can't be read yet", &[&what]),
            body: tr("Send its details to the project so it can be added. You see everything first.").into(),
            button: tr("Ask for support"),
            fix: Fix::Ask(key.clone()),
        });
        asked.push(key);
    }

    // Left out by a choice.
    for (i, kind) in Kind::ALL.iter().enumerate() {
        if !show[i] && s.readings.iter().any(|r| r.kind == *kind) {
            out.push(Row {
                kind: *kind,
                title: trf("Hidden: {}", &[&kind.show_setting().2]),
                body: tr("Voltray found one, but this type of device is left out.").into(),
                button: tr("Show them"),
                fix: Fix::ShowKind(*kind),
            });
        }
    }
    if hide_offline && s.readings.iter().any(|r| r.status == Status::Offline) {
        out.push(Row {
            kind: Kind::Other,
            title: tr("Icons of devices that are off are hidden").into(),
            body: tr("They come back when the device wakes up. You can also keep them on the taskbar, in grey.").into(),
            button: tr("Keep them"),
            fix: Fix::ShowOff,
        });
    }

    if s.readings.is_empty() && out.is_empty() {
        out.push(Row {
            kind: Kind::Other,
            title: tr("No device found").into(),
            body: tr("Turn one on, or plug in its dongle. Bluetooth devices show up when Windows knows their battery level.").into(),
            button: tr("Add a device"),
            fix: Fix::AddDevice,
        });
    }
    out
}

/// "1 thing to look at", "3 things to look at", or that all is well.
pub fn headline(v: &View) -> String {
    match v.rows.len() {
        _ if v.first => tr("Checking your devices\u{2026}").to_string(),
        0 => tr("Everything looks fine").to_string(),
        1 => tr("1 thing to look at").to_string(),
        n => trf("{} things to look at", &[&n]),
    }
}

/// The page in the previews and `--snapshot`: a headset that's off, a device
/// that isn't connected, one that can't be read.
pub fn sample(devices: &[Device]) -> View {
    let reading = |key: &str, kind, name: &str, status, source| Reading { key: key.into(), kind, name: name.into(), status, source, buds: None, check: None };
    let seen = Seen {
        readings: vec![
            reading(crate::hub_model::SAMPLE_HEADSET, Kind::Headset, "Arctis Nova 5", Status::Offline, "SteelSeries dongle"),
            reading("m", Kind::Mouse, "PRO Wireless", Status::Online { level: 18, charging: false }, "Logitech G HUB"),
        ],
        hid: vec![
            HidInfo { vid: 0x258a, pid: 0x0150, usage_page: 1, usage: 6, product: "Gaming KB".into() },
            HidInfo { vid: 0x258a, pid: 0x0150, usage_page: 0xff00, usage: 1, product: "Gaming KB".into() },
        ],
        bt: vec![BtDevice { name: "WH-1000XM4".into(), level: 80, connected: false }],
    };
    view(Some(&seen), false, devices, [true; Kind::ALL.len()], true)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [bool; Kind::ALL.len()] = [true; Kind::ALL.len()];

    fn reading(key: &str, kind: Kind, name: &str, status: Status, source: &'static str) -> Reading {
        Reading { key: key.into(), kind, name: name.into(), status, source, buds: None, check: None }
    }

    fn hid(vid: u16, pid: u16, page: u16, usage: u16, product: &str) -> HidInfo {
        HidInfo { vid, pid, usage_page: page, usage, product: product.into() }
    }

    fn check(s: &Seen, show: [bool; Kind::ALL.len()], hide: bool) -> View {
        view(Some(s), false, &[], show, hide)
    }

    #[test]
    fn one_button_per_problem() {
        let on = Status::Online { level: 60, charging: false };
        let s = Seen {
            readings: vec![
                reading("ss:2232", Kind::Headset, "Arctis Nova 5", Status::Offline, "SteelSeries dongle"),
                reading("lg:pro", Kind::Mouse, "PRO WIRELESS", Status::Offline, "Logitech receiver"),
                reading("bt:1", Kind::Controller, "Xbox Wireless Controller", on, "Bluetooth (Windows)"),
                reading("bt:2", Kind::Keyboard, "KEYZ", Status::Offline, "Bluetooth (Windows)"),
            ],
            hid: vec![hid(0x046d, 0xc539, 0xff00, 1, "USB Receiver"), hid(0x258a, 0x0150, 1, 6, "Gaming KB"), hid(0x258a, 0x0150, 0xff00, 1, "Gaming KB")],
            bt: vec![BtDevice { name: "KEYZ".into(), level: 80, connected: false }],
        };
        let mut show = ALL;
        show[3] = false;
        let v = check(&s, show, true);
        let fixes: Vec<&Fix> = v.rows.iter().map(|r| &r.fix).collect();
        assert_eq!(
            fixes,
            [
                &Fix::Check("ss:2232".into()),
                &Fix::Check("lg:pro".into()),
                &Fix::Bluetooth("KEYZ".into()),
                &Fix::Ask("hid:258a:0150".into()),
                &Fix::ShowKind(Kind::Keyboard),
                &Fix::ShowOff
            ]
        );
        assert_eq!(v.rows[0].title, "Arctis Nova 5 doesn't answer");
        assert!(v.rows[0].body.contains("Turn the headset on"));
        assert_eq!(v.rows[2].kind, Kind::Keyboard);
        assert_eq!(v.answering, ["Xbox Wireless Controller"]);
        assert_eq!(headline(&v), "6 things to look at");
        // No two rows share a button: each lights up and gets the keyboard alone.
        for (i, a) in fixes.iter().enumerate() {
            assert!(!fixes[i + 1..].contains(a));
        }
    }

    #[test]
    fn a_silent_controller_leads_to_its_page() {
        let s = Seen {
            readings: vec![reading("ps:dualsense", Kind::Controller, "DualSense", Status::Silent, "Bluetooth (PlayStation)")],
            ..Seen::default()
        };
        // Connected: not one of the devices that are off.
        let v = check(&s, ALL, true);
        assert_eq!(v.rows.len(), 1);
        assert_eq!(v.rows[0].fix, Fix::Open("ps:dualsense".into()));
        // Asked already: nothing left to switch on.
        let mut d = crate::hub_model::tests::device("ps:dualsense", Kind::Controller, "DualSense", None, false, false);
        d.asks = Some(true);
        let v = view(Some(&s), false, &[d], ALL, true);
        assert_eq!(v.rows[0].fix, Fix::Check("ps:dualsense".into()));
    }

    #[test]
    fn answering_one_way_is_enough() {
        let s = Seen {
            readings: vec![
                reading("lg:pro", Kind::Mouse, "PRO WIRELESS", Status::Offline, "Logitech receiver"),
                reading("lg:pro", Kind::Mouse, "PRO WIRELESS", Status::Online { level: 90, charging: true }, "Logitech (USB cable)"),
            ],
            ..Seen::default()
        };
        let v = check(&s, ALL, false);
        assert!(v.rows.is_empty(), "{:?}", v.rows);
        assert_eq!(headline(&v), "Everything looks fine");
    }

    #[test]
    fn nothing_found_and_not_checked_yet() {
        assert_eq!(check(&Seen::default(), ALL, true).rows[0].fix, Fix::AddDevice);
        let s = Seen { hid: vec![hid(0x046d, 0xc539, 0xff00, 1, "USB Receiver")], ..Seen::default() };
        assert_eq!(check(&s, ALL, true).rows[0].fix, Fix::Check("receiver".into()));
        let v = view(None, true, &[], ALL, true);
        assert!(v.first && v.rows.is_empty());
        assert_eq!(headline(&v), "Checking your devices\u{2026}");
    }
}
