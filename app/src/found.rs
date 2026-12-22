//! What Voltray finds on this PC: the gaming devices it can't read yet
//! (for "Add a device"), the checks of "Fix a problem…", and the cleaning of
//! the diagnostics report (folders, user and PC names, Bluetooth names out).
//! Plain logic with no Windows calls, so all of it is tested on any OS.
//! Nothing here is ever sent anywhere.

use crate::model::{Kind, Reading, Status};
use crate::{catalog, logitech, razer, scrub, steelseries};

/// One HID interface, as the diagnostics report lists them.
#[derive(Clone, Debug, Default)]
pub struct HidInfo {
    pub vid: u16,
    pub pid: u16,
    pub usage_page: u16,
    pub usage: u16,
    pub product: String,
}

/// A Bluetooth device Windows knows a battery level for.
#[derive(Clone, Debug)]
pub struct BtDevice {
    pub name: String,
    pub level: u8,
    pub connected: bool,
}

/// One line of the device-compatibility list.
#[derive(Clone, Debug, PartialEq)]
pub struct CompatEntry {
    pub vid: u16,
    pub pid: u16,
    pub kind: &'static str,
    pub product: String,
    pub source: &'static str,
    pub status: &'static str,
}

pub fn kind_key(k: Kind) -> &'static str {
    match k {
        // Earbuds count with headsets, speakers with the rest.
        Kind::Headset | Kind::Earbuds => "headset",
        Kind::Mouse => "mouse",
        Kind::Keyboard => "keyboard",
        Kind::Controller => "controller",
        Kind::Speaker | Kind::Other => "other",
    }
}

/// Brands whose wireless devices use their own battery protocol: the ones
/// worth listing as "not supported yet". Other USB devices are never listed.
pub const GAMING_VENDORS: &[(u16, &str)] = &[
    (0x1038, "SteelSeries"),
    (0x046d, "Logitech"),
    (0x1532, "Razer"),
    (0x1b1c, "Corsair"),
    (0x0951, "HyperX"),
    (0x03f0, "HyperX"),
    (0x10f5, "Turtle Beach"),
    (0x0b05, "ASUS"),
    (0x1e7d, "ROCCAT"),
    (0x258a, "Sinowealth-based (G-LAB, Glorious and others)"),
    (0x3434, "Keychron"),
    (0x2dc8, "8BitDo"),
    (0x2516, "Cooler Master"),
    (0x054c, "Sony"),
    (0x057e, "Nintendo"),
    (0x0ecb, "JBL"),
    (0x3329, "Audeze"),
    (0x1e71, "NZXT"),
    (0x3554, "CompX-based (VXE, VGN, Pulsar and others)"),
    (0x373b, "ATK"),
    (0x391d, "VGN"),
    (0x3710, "Pulsar"),
    (0x37b0, "LAMZU"),
    (0x373e, "DriverCore-based (LAMZU, Attack Shark and others)"),
    (0x36a7, "WLmouse"),
    (0x33e4, "G-Wolves"),
    (0x3770, "Hitscan"),
    (0x3057, "VAXEE"),
    (0x361d, "Finalmouse"),
    (0x1d57, "Attack Shark"),
    (0x41e4, "MCHOSE"),
    (0x379a, "HATOR"),
    (0x260d, "DAREU"),
    (0x3367, "Endgame Gear"),
    (0x3837, "MCHOSE"),
    (0x5253, "MCHOSE"),
    (0x0b0e, "Jabra"),
    (0x37d7, "FlyDigi"),
    (0x3537, "GameSir"),
    (0x20bc, "BEITONG"),
    (0x372e, "BeiYing-based (EWEADN, Royal Kludge, AULA and others)"),
    (0x19f5, "NuPhy"),
];

pub fn vendor_name(vid: u16) -> Option<&'static str> {
    GAMING_VENDORS.iter().find(|v| v.0 == vid).map(|v| v.1)
}

fn status_key(s: Status) -> &'static str {
    match s {
        Status::Online { .. } => "working",
        Status::Offline => "offline",
        Status::Silent => "no level",
    }
}

/// Best guess of a device's kind from its name, then its HID usages.
pub fn guess_kind(product: &str, usages: &[(u16, u16)]) -> &'static str {
    let p = product.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| p.contains(w));
    if has(&["headset", "headphone", "arctis", "kraken", "cloud", "virtuoso", "buds", "audio", "nova"]) {
        "headset"
    } else if has(&["controller", "gamepad", "joy-con", "dualsense", "dualshock", "8bitdo"]) {
        "controller"
    } else if has(&["mouse", "viper", "deathadder", "basilisk", "naga", "pro wireless", "superlight", "model o", "model d"]) {
        "mouse"
    } else if has(&["keyboard", "kb", "keys", "huntsman", "blackwidow", "apex"]) {
        "keyboard"
    } else if usages.contains(&(1, 4)) || usages.contains(&(1, 5)) {
        "controller"
    } else if usages.contains(&(1, 2)) {
        "mouse"
    } else if usages.contains(&(1, 6)) {
        "keyboard"
    } else {
        "other"
    }
}

/// A battery device is also a mouse, keyboard, gamepad, or audio/telephony
/// device to Windows.
pub fn input_or_audio(page: u16, usage: u16) -> bool {
    (page == 1 && matches!(usage, 2 | 4 | 5 | 6)) || page == 0x0c || page == 0x0b
}

/// RGB and LED controllers (a motherboard's AURA chip) only have a vendor
/// page, or say so in their name.
pub fn is_lighting(product: &str) -> bool {
    let p = product.to_lowercase();
    ["aura", "led controller", "rgb controller", "lighting"].iter().any(|w| p.contains(w))
}

/// A USB device: VID, PID, product name, and its (usage page, usage) pairs.
type UsbDevice = (u16, u16, String, Vec<(u16, u16)>);

fn is_logitech_source(source: &str) -> bool {
    source.starts_with("Logitech")
}

/// The device-compatibility list: supported devices with how they're read and
/// whether that worked, plus gaming devices the app can't read yet. Bluetooth
/// devices are never included.
pub fn compat_entries(readings: &[Reading], hid: &[HidInfo]) -> Vec<CompatEntry> {
    // One entry per VID:PID, with all its usages and the first product name.
    let mut ids: Vec<UsbDevice> = Vec::new();
    for h in hid {
        match ids.iter_mut().find(|d| d.0 == h.vid && d.1 == h.pid) {
            Some(d) => {
                d.3.push((h.usage_page, h.usage));
                if d.2.is_empty() {
                    d.2 = h.product.trim().to_string();
                }
            }
            None => ids.push((h.vid, h.pid, h.product.trim().to_string(), vec![(h.usage_page, h.usage)])),
        }
    }
    let vendor_page = |u: &[(u16, u16)]| u.iter().any(|(page, _)| *page >= 0xff00);
    let input = |u: &[(u16, u16)]| u.iter().any(|(page, usage)| input_or_audio(*page, *usage));

    let mut out: Vec<CompatEntry> = Vec::new();
    for (vid, pid, product, usages) in &ids {
        // On a receiver with a mouse and a keyboard, the one that answers.
        let known = catalog::models_for(*vid, *pid)
            .find(|m| readings.iter().any(|r| r.key == catalog::key_for(m)))
            .or_else(|| catalog::known(*vid, *pid, product));
        if known.is_none() && (vendor_name(*vid).is_none() || *vid == logitech::VID) {
            continue;
        }
        if *vid == steelseries::VID {
            if let Some(m) = steelseries::model_for(*pid) {
                let key = format!("ss:{pid:04x}");
                let status = readings.iter().find(|r| r.key == key).map_or("offline", |r| status_key(r.status));
                out.push(CompatEntry { vid: *vid, pid: *pid, kind: "headset", product: m.name.to_string(), source: "steelseries", status });
                continue;
            }
        }
        if *vid == razer::VID {
            if let Some(m) = razer::model_for(*pid) {
                // No reading at all: it didn't answer the way the table says.
                let key = razer::key_for(m);
                let status = readings.iter().find(|r| r.key == key).map_or("unsupported", |r| status_key(r.status));
                out.push(CompatEntry { vid: *vid, pid: *pid, kind: kind_key(m.kind), product: m.name.to_string(), source: "hid", status });
                continue;
            }
        }
        if let Some(m) = known {
            // No reading yet: it didn't answer the way the table says.
            let key = catalog::key_for(m);
            let status = readings.iter().find(|r| r.key == key).map_or("unsupported", |r| status_key(r.status));
            out.push(CompatEntry { vid: *vid, pid: *pid, kind: kind_key(m.kind), product: m.name.to_string(), source: "hid", status });
            continue;
        }
        if vendor_page(usages) && input(usages) && !is_lighting(product) {
            out.push(CompatEntry {
                vid: *vid,
                pid: *pid,
                kind: guess_kind(product, usages),
                product: product.clone(),
                source: "hid",
                status: "unsupported",
            });
        }
    }

    // Logitech: the devices behind the receiver, from G HUB or HID++.
    let lg_hid: Vec<&UsbDevice> =
        ids.iter()
            .filter(|d| d.0 == logitech::VID && d.3.iter().any(|(page, _)| *page == 0xff00) && catalog::model_for(d.0, d.1).is_none())
            .collect();
    let receiver_pid = lg_hid
        .iter()
        .find(|d| logitech::receiver_slots(d.1).is_some())
        .or(lg_hid.first())
        .map_or(0, |d| d.1);
    // (The catalog's Logitech headsets are listed above, with their own id.)
    let lg_readings: Vec<&Reading> =
        readings.iter().filter(|r| is_logitech_source(r.source) && !r.key.starts_with("cat:")).collect();
    for r in &lg_readings {
        out.push(CompatEntry {
            vid: logitech::VID,
            pid: receiver_pid,
            kind: kind_key(r.kind),
            product: r.name.clone(),
            source: if r.source.contains("G HUB") { "ghub" } else { "logitech" },
            status: status_key(r.status),
        });
    }
    if lg_readings.is_empty() {
        for d in &lg_hid {
            out.push(CompatEntry {
                vid: d.0,
                pid: d.1,
                kind: guess_kind(&d.2, &d.3),
                product: d.2.clone(),
                source: "logitech",
                status: "offline",
            });
        }
    }

    for e in &mut out {
        e.product = scrub::scrub(&e.product, &[]).chars().take(64).collect();
    }
    out.dedup();
    out.truncate(32);
    out
}

/// Hide what identifies a person in a report: the user and PC names, user
/// folders, Bluetooth names and addresses, and the "Running from" line.
pub fn mask_report(text: &str, bt_names: &[String], user: &str, pc: &str) -> String {
    let kept: Vec<&str> = text.lines().filter(|l| !l.trim_start().starts_with("Running from:")).collect();
    let mut s = kept.join("\n");
    // Longest first, so "Camille's AirPods Pro" goes before "Camille".
    let mut names: Vec<&String> = bt_names.iter().filter(|n| n.chars().count() >= 3).collect();
    names.sort_by_key(|n| std::cmp::Reverse(n.len()));
    for n in names {
        s = s.replace(n.as_str(), "<bluetooth device>");
    }
    scrub::scrub(&s, &[(pc, "<pc>"), (user, "<user>")])
}

// ---------------------------------------------------------------- offline checks

/// Days since 1970-01-01 (UTC), for "once a day".
pub fn day_number() -> u32 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| (d.as_secs() / 86400) as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reading(key: &str, kind: Kind, name: &str, status: Status, source: &'static str) -> Reading {
        Reading { key: key.into(), kind, name: name.into(), status, source, buds: None, check: None }
    }

    fn hid(vid: u16, pid: u16, page: u16, usage: u16, product: &str) -> HidInfo {
        HidInfo { vid, pid, usage_page: page, usage, product: product.into() }
    }

    fn sample() -> (Vec<Reading>, Vec<HidInfo>) {
        let readings = vec![
            reading("ss:2232", Kind::Headset, "Arctis Nova 5", Status::Offline, "SteelSeries dongle"),
            reading("lg:pro wireless", Kind::Mouse, "PRO WIRELESS", Status::Online { level: 39, charging: false }, "Logitech G HUB"),
            reading("bt:a1b2c3d4e5f6", Kind::Controller, "Xbox Wireless Controller", Status::Online { level: 60, charging: false }, "Bluetooth (Windows)"),
        ];
        let hid = vec![
            hid(0x1038, 0x2232, 0xff00, 1, "Arctis Nova 5"),
            hid(0x1038, 0x2232, 0x000c, 1, "Arctis Nova 5"),
            hid(0x046d, 0xc539, 0xff00, 1, "USB Receiver"),
            hid(0x046d, 0xc539, 0x0001, 2, "USB Receiver"),
            hid(0x258a, 0x0150, 0x0001, 6, "Gaming KB"),
            hid(0x258a, 0x0150, 0xff00, 1, "Gaming KB"),
            hid(0x045e, 0x0b12, 0xff00, 1, "Xbox thing"), // not a listed vendor: never sent
            hid(0x1532, 0x0099, 0x0001, 2, "Razer Basilisk V3"), // no vendor page: nothing to add
            hid(0x0b05, 0x19af, 0xff72, 0xa1, "AURA LED Controller"), // motherboard lighting: never listed
            hid(0x1b1c, 0x1b2e, 0x0001, 2, "CORSAIR RGB mouse"),
            hid(0x1b1c, 0x1b2e, 0xff42, 1, "CORSAIR RGB mouse"), // a mouse with RGB in its name is still listed
        ];
        (readings, hid)
    }

    #[test]
    fn compat_list() {
        let (r, h) = sample();
        let e = compat_entries(&r, &h);
        assert_eq!(e.len(), 4, "{e:#?}");
        assert!(!format!("{e:?}").contains("AURA"));
        assert!(e.iter().any(|x| x.product == "CORSAIR RGB mouse" && x.kind == "mouse" && x.status == "unsupported"));
        assert_eq!(e[0], CompatEntry { vid: 0x1038, pid: 0x2232, kind: "headset", product: "SteelSeries Arctis Nova 5".into(), source: "steelseries", status: "offline" });
        assert_eq!(e[1], CompatEntry { vid: 0x258a, pid: 0x0150, kind: "keyboard", product: "Gaming KB".into(), source: "hid", status: "unsupported" });
        assert_eq!(e[3], CompatEntry { vid: 0x046d, pid: 0xc539, kind: "mouse", product: "PRO WIRELESS".into(), source: "ghub", status: "working" });
        // Bluetooth never appears.
        assert!(!format!("{e:?}").contains("Xbox"));
    }

    #[test]
    fn small_brands_in_the_table() {
        let hid = vec![
            hid(0x046d, 0x0af7, 0xffa0, 1, "PRO X 2 LIGHTSPEED"),
            hid(0x046d, 0x0af7, 0xff00, 1, "PRO X 2 LIGHTSPEED"),
            hid(0x3151, 0x402d, 0xffff, 2, "2.4G Wireless Receiver"),
            hid(0x3151, 0x9999, 0xffff, 2, "2.4G Wireless Receiver"), // not in the table, and no brand of ours
        ];
        let working = Status::Online { level: 80, charging: false };
        let readings = vec![reading("cat:logitech g pro x 2 lightspeed", Kind::Headset, "Logitech G PRO X 2 LIGHTSPEED", working, "Logitech (dongle)")];
        let e = compat_entries(&readings, &hid);
        let short: Vec<_> = e.iter().map(|x| (x.pid, x.product.as_str(), x.source, x.status)).collect();
        assert_eq!(short, [(0x0af7, "Logitech G PRO X 2 LIGHTSPEED", "hid", "working"), (0x402d, "AJAZZ AJ159 Pro", "hid", "unsupported")]);
    }

    #[test]
    fn razer_in_the_table() {
        let hid = vec![
            hid(0x1532, 0x00C1, 0x0001, 2, "Razer Viper V3 Pro"),
            hid(0x1532, 0x025C, 0x0001, 6, "Razer BlackWidow V3 Pro"),
        ];
        let readings = vec![reading(
            "rz:razer viper v3 pro",
            Kind::Mouse,
            "Razer Viper V3 Pro",
            Status::Online { level: 80, charging: false },
            "Razer (dongle)",
        )];
        let e = compat_entries(&readings, &hid);
        assert_eq!(e[0], CompatEntry { vid: 0x1532, pid: 0x00C1, kind: "mouse", product: "Razer Viper V3 Pro".into(), source: "hid", status: "working" });
        // Listed but no answer: "My device isn't recognised" asks for it.
        assert_eq!(e[1].kind, "keyboard");
        assert_eq!(e[1].status, "unsupported");
    }

    #[test]
    fn masking() {
        let full = "Voltray 0.7.0 - diagnostics report\n\
                    Running from: C:\\Users\\Camille\\Downloads\\Voltray\\voltray.exe\n\
                    \n  Controller Camille's Xbox Controller 60% via Bluetooth (Windows)\n\
                    Notes: PC-CAMILLE found BTHENUM\\Dev_A1B2C3D4E5F6 at C:\\Users\\Camille\\AppData\n";
        let m = mask_report(full, &["Camille's Xbox Controller".into()], "Camille", "PC-CAMILLE");
        assert!(!m.contains("Running from"));
        assert!(!m.to_lowercase().contains("camille"), "{m}");
        assert!(m.contains("<bluetooth device>") && m.contains("<pc>") && m.contains("<bt-address>") && m.ends_with("at <path>"), "{m}");

        // A Turkish user name, a path on another drive and a Kelvin sign elsewhere.
        let full = "Notes: 300\u{212A} İLKER's mouse on PC-İLKER, log in D:\\Games\\ilker\\bt.log\n";
        let m = mask_report(full, &[], "İlker", "PC-İlker");
        assert_eq!(m.trim_end(), "Notes: 300\u{212A} <user>'s mouse on <pc>, log in <path>");
    }
}
