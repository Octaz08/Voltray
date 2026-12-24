//! Devices that are connected but have no level: each gets a card on the
//! Devices page, so nothing is silently missing, and "Help add it" writes the
//! text someone needs to add it. Plain logic with no Windows calls, so it's
//! tested on any OS; `bluetooth.rs` and `scan.rs` collect the facts.
//!
//! Only looked for while the main window is open. Nothing is asked of the
//! devices: these are facts Windows already has.

use crate::bluetooth::kind_from_name;
use crate::found::{self, HidInfo};
use crate::i18n::{tr, trf};
use crate::model::Kind;
use crate::scan::{self, Added, Rule};
use crate::{catalog, logitech, playstation, razer, steelseries};

/// Why there's no level.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Why {
    /// It has a way to say its level that Voltray doesn't know.
    Unknown,
    /// USB, with nothing that says whether it's wireless or on a cable.
    Unsure,
    /// Only standard sound or keys: nothing that could carry a level.
    NoLevel,
    /// A model Voltray reads, but it doesn't answer.
    Silent,
}

/// A connected device without a level.
#[derive(Clone, Debug, PartialEq)]
pub struct Unread {
    /// "hid:258a:0150" or "bt:<address>". Never leaves the PC.
    pub key: String,
    /// As Windows shows it. A Bluetooth name never leaves the PC either.
    pub name: String,
    pub kind: Kind,
    pub why: Why,
    /// "Hide" in its menu.
    pub hidden: bool,
}

impl Unread {
    pub fn bluetooth(&self) -> bool {
        self.key.starts_with("bt:")
    }

    /// Under its name.
    pub fn sub(&self) -> &'static str {
        if self.bluetooth() {
            "Bluetooth"
        } else if self.why == Why::Unsure {
            "USB"
        } else {
            tr("USB receiver")
        }
    }

    /// The two lines next to its empty ring.
    pub fn words(&self) -> (&'static str, &'static str) {
        match self.why {
            Why::Unknown => (tr("Not readable yet"), tr("Connected. Voltray doesn't know how to ask it.")),
            Why::Unsure => (tr("Is it wireless?"), tr("Voltray can't tell. If it's on a cable, hide it.")),
            Why::NoLevel => (tr("No level shared"), tr("Connected. It doesn't seem to share its level with PCs.")),
            Why::Silent => (tr("No answer yet"), tr("Voltray knows this model. Is it turned on?")),
        }
    }
}

/// What Windows knows about a connected Bluetooth device it has no level for.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BtInfo {
    /// 12 hex digits. For its key only.
    pub addr: String,
    pub name: String,
    pub classic: bool,
    pub low_energy: bool,
    pub ids: Option<Ids>,
    /// "Class of device": what it says it is, classic Bluetooth only.
    pub class: Option<u32>,
    /// Its services: "110b", or the whole UUID for a maker's own.
    pub services: Vec<String>,
    /// From the keyboard, mouse or sound device Windows made for it.
    pub kind: Option<Kind>,
    /// Its HID interfaces, if it has some.
    pub hid: Vec<(u16, u16)>,
}

/// Maker and product numbers. Bluetooth has its own list of makers besides USB's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ids {
    pub vid: u16,
    pub pid: u16,
    pub usb: bool,
}

const BASE: &str = "-0000-1000-8000-00805f9b34fb";
const BATTERY: &str = "180f";

/// The service in a device id such as `BTHENUM\{0000110b-0000-1000-8000-00805f9b34fb}_VID&...`.
/// One that holds the device's address is left out.
pub fn service(id: &str, addr: &str) -> Option<String> {
    let uuid = id.split_once("\\{")?.1.split_once('}')?.0.to_ascii_lowercase();
    if uuid.len() != 36 || !uuid.chars().all(|c| c.is_ascii_hexdigit() || c == '-') {
        return None;
    }
    if uuid.replace('-', "").contains(&addr.to_ascii_lowercase()) {
        return None;
    }
    match uuid.strip_suffix(BASE).and_then(|s| s.strip_prefix("0000")) {
        Some(short) => Some(short.to_string()),
        None => Some(uuid),
    }
}

/// The numbers in a service's device id: `_VID&0002054C_PID&0D58` (classic) or
/// `_DEV_VID&02046D_PID&B034` (low energy). In front of the maker, where its
/// number comes from: 1 is Bluetooth's list, 2 is USB's.
pub fn ids(id: &str) -> Option<Ids> {
    let up = id.to_ascii_uppercase();
    let hex = |after: &str| {
        let rest = up.split_once(after)?.1;
        let end = rest.find(|c: char| !c.is_ascii_hexdigit()).unwrap_or(rest.len());
        u32::from_str_radix(&rest[..end], 16).ok()
    };
    let (v, p) = (hex("VID&")?, hex("PID&")?);
    Some(Ids { vid: v as u16, pid: p as u16, usb: v >> 16 == 2 })
}

impl BtInfo {
    fn has(&self, service: &[&str]) -> bool {
        self.services.iter().any(|s| service.contains(&s.as_str()))
    }

    fn plays_sound(&self) -> bool {
        self.has(&["110b", "111e", "1108"])
    }

    fn is_input(&self) -> bool {
        self.has(&["1124", "1812"])
    }

    /// Phones, PCs, watches, printers and TVs aren't what Voltray is for.
    fn is_something_else(&self) -> bool {
        let Some(c) = self.class else { return false };
        let (major, minor) = (c >> 8 & 0x1f, c >> 2 & 0x3f);
        match major {
            // Audio and video: headsets, speakers... but not cars, set-top boxes, cameras and screens.
            4 => matches!(minor, 8..=17),
            // 0 and 31: it doesn't say.
            0 | 5 | 8 | 31 => false,
            _ => true,
        }
    }

    pub fn kind(&self) -> Option<Kind> {
        // Loudspeakers and portable ones say so.
        let speaker = self.class.is_some_and(|c| c >> 8 & 0x1f == 4 && matches!(c >> 2 & 0x3f, 5 | 7));
        let sound = || self.plays_sound().then_some(if speaker { Kind::Speaker } else { Kind::Headset });
        kind_from_name(&self.name).or_else(sound).or(self.kind).or_else(|| self.is_input().then_some(Kind::Other))
    }

    /// Something that isn't plain sound, calls or keys: a level could come that way.
    fn could_say(&self) -> bool {
        let own = |s: &String| {
            // Serial port, battery, a maker's own service or one of the numbers makers buy.
            s.len() > 4 || s == "1101" || s == BATTERY || s.starts_with("fc") || s.starts_with("fd") || s.starts_with("fe")
        };
        self.services.iter().any(own) || self.hid.iter().any(|h| h.0 >= 0xff00)
    }

    /// For the report: what the known ones are, the others as they are.
    pub fn services_line(&self) -> String {
        let named = |s: &str| {
            Some(match s {
                "110b" => "sound",
                "1108" | "111e" => "calls",
                "110c" | "110e" => "remote control",
                "1101" => "serial",
                "1124" | "1812" => "keys or movement",
                "180a" => "details",
                BATTERY => "battery",
                _ => return None,
            })
        };
        let mut list: Vec<&String> = self.services.iter().filter(|s| !matches!(s.as_str(), "1200" | "1800" | "1801")).collect();
        list.sort_by_key(|s| (s.len() > 4, s.as_str()));
        let all: Vec<String> = list
            .iter()
            .map(|s| match named(s) {
                Some(n) => format!("{n} ({s})"),
                None if s.len() > 4 => format!("its maker's own {s}"),
                None => s.to_string(),
            })
            .collect();
        if all.is_empty() { "none seen".into() } else { all.join(", ") }
    }

    pub fn has_battery_service(&self) -> bool {
        self.has(&[BATTERY])
    }
}

/// Connected Bluetooth devices without a level. `read`: the names of the ones
/// that have one (earbuds can be there twice, once for each kind of Bluetooth).
pub fn bluetooth(infos: &[BtInfo], read: &[String], added: &[Added]) -> Vec<Unread> {
    let mut out: Vec<Unread> = Vec::new();
    for b in infos {
        let key = format!("bt:{}", b.addr);
        let same = |n: &str| n.trim().eq_ignore_ascii_case(b.name.trim());
        if b.is_something_else()
            || added.iter().any(|a| a.0.eq_ignore_ascii_case(&key) || same(&a.1))
            || read.iter().any(|n| same(n))
            || out.iter().any(|u| same(&u.name))
        {
            continue;
        }
        let Some(kind) = b.kind() else { continue };
        if let Some(i) = b.ids.filter(|i| i.usb) {
            // These have their own readers, and their own cards.
            let playstation = i.vid == playstation::VID && playstation::model_for(i.pid).is_some();
            let xbox = i.vid == 0x045e && kind == Kind::Controller && added.iter().any(|a| a.2 == crate::xbox::SOURCE_WIRELESS || a.2 == crate::xbox::SOURCE_CABLE);
            if playstation || xbox {
                continue;
            }
        }
        let why = if b.could_say() { Why::Unknown } else { Why::NoLevel };
        out.push(Unread { key, name: b.name.clone(), kind, why, hidden: false });
    }
    out
}

/// Words a receiver or a wireless device has in its name.
fn says_wireless(product: &str) -> bool {
    let p = product.to_lowercase();
    ["wireless", "2.4g", "2.4 g", "receiver", "dongle", "transceiver", "lightspeed", "hyperspeed", "slipstream"].iter().any(|w| p.contains(w))
}

fn kind_of(product: &str, usages: &[(u16, u16)]) -> Kind {
    match found::guess_kind(product, usages) {
        "headset" => Kind::Headset,
        "mouse" => Kind::Mouse,
        "keyboard" => Kind::Keyboard,
        "controller" => Kind::Controller,
        _ => Kind::Other,
    }
}

/// With a Logitech device read already: is this one something else? G HUB and
/// the receivers don't say which USB device theirs is, so only one of another
/// kind that says it's wireless. A second receiver looks the same as the first.
fn another_logitech(product: &str, usages: &[(u16, u16)], added: &[Added]) -> bool {
    let kind = kind_of(product, usages);
    let receiver = product.to_lowercase().contains("receiver");
    !receiver && says_wireless(product) && kind != Kind::Other && !added.iter().any(|a| a.2.starts_with("Logitech") && a.3 == kind)
}

/// USB receivers and devices without a level. `taken`: the ids of the ones
/// that have a card already.
pub fn usb(hid: &[HidInfo], taken: &[(u16, u16)], added: &[Added], rules: &[Rule]) -> Vec<Unread> {
    let mut out: Vec<Unread> = Vec::new();
    let mut seen: Vec<(u16, u16)> = Vec::new();
    let logitech_read = added.iter().any(|a| a.2.starts_with("Logitech"));
    for h in hid {
        let id = (h.vid, h.pid);
        if seen.contains(&id) {
            continue;
        }
        seen.push(id);
        let all: Vec<&HidInfo> = hid.iter().filter(|o| (o.vid, o.pid) == id).collect();
        let product = all.iter().map(|o| o.product.trim()).find(|p| !p.is_empty()).unwrap_or("");
        let usages: Vec<(u16, u16)> = all.iter().map(|o| (o.usage_page, o.usage)).collect();
        // Xbox and PlayStation controllers have their own readers. G HUB and the
        // receivers say which Logitech devices are there.
        let pad = h.vid == 0x045e && usages.iter().any(|u| matches!(u, (1, 4) | (1, 5)));
        let playstation = h.vid == playstation::VID && playstation::model_for(h.pid).is_some();
        if taken.contains(&id)
            || rules.iter().any(|r| (r.vid, r.pid) == id)
            || pad
            || playstation
            || found::is_lighting(product)
            || (h.vid == logitech::VID && logitech_read && !another_logitech(product, &usages, added))
        {
            continue;
        }
        // The same mouse can be there twice: its receiver and its cable.
        let mut add = |name: String, kind: Kind, why: Why| {
            if !out.iter().any(|u| u.name == name) {
                out.push(Unread { key: scan::scan_key(h.vid, h.pid), name, kind, why, hidden: false });
            }
        };
        // A model Voltray knows: shown by its reader, unless it never answered.
        let model = catalog::known(h.vid, h.pid, product)
            .map(|m| (catalog::key_for(m), m.name, m.kind))
            .or_else(|| razer::model_for(h.pid).filter(|_| h.vid == razer::VID).map(|m| (razer::key_for(m), m.name, m.kind)));
        if let Some((key, name, kind)) = model {
            if !added.iter().any(|a| a.0 == key) {
                add(name.to_string(), kind, Why::Silent);
            }
            continue;
        }
        if h.vid == steelseries::VID && steelseries::model_for(h.pid).is_some() {
            continue;
        }
        if h.vid == logitech::VID && logitech::receiver_slots(h.pid).is_some() {
            add(if product.is_empty() { trf("{} device", &[&"Logitech"]) } else { format!("Logitech {product}") }, Kind::Other, Why::Silent);
            continue;
        }
        if !usages.iter().any(|(p, u)| found::input_or_audio(*p, *u)) {
            continue;
        }
        let talks = usages.iter().any(|u| u.0 >= 0xff00);
        let kind = kind_of(product, &usages);
        let brand = found::vendor_name(h.vid);
        let short = brand.filter(|n| !n.contains('('));
        let name = if product.is_empty() { trf("{} device", &[&short.unwrap_or("USB")]) } else { product.to_string() };
        if says_wireless(product) {
            add(name, kind, if talks { Why::Unknown } else { Why::NoLevel });
        } else if brand.is_some() && talks && kind != Kind::Other {
            add(name, kind, Why::Unsure);
        }
    }
    out
}

#[cfg(test)]
pub mod tests {
    use super::*;

    const ADDR: &str = "A1B2C3D4E5F6";

    /// Earbuds with a service of their own.
    pub fn earbuds() -> BtInfo {
        BtInfo {
            addr: ADDR.into(),
            name: "Camille's Soundwave Air 2".into(),
            classic: true,
            low_energy: false,
            ids: Some(Ids { vid: 0x1234, pid: 0x5678, usb: true }),
            class: Some(0x240404),
            services: ["110b", "111e", "1101", "1200", "9b26d8c0-a8ed-440b-95b0-c4714a518bcc"].map(String::from).to_vec(),
            kind: None,
            hid: Vec::new(),
        }
    }

    fn added(key: &str, name: &str, source: &str, kind: Kind) -> Added {
        (key.into(), name.into(), source.into(), kind)
    }

    fn hid(vid: u16, pid: u16, page: u16, usage: u16, product: &str) -> HidInfo {
        HidInfo { vid, pid, usage_page: page, usage, product: product.into() }
    }

    #[test]
    fn what_a_bluetooth_id_says() {
        let classic = r"BTHENUM\{0000110B-0000-1000-8000-00805F9B34FB}_VID&0002054C_PID&0D58\7&2A2B3C&0&A1B2C3D4E5F6_C00000000";
        assert_eq!(service(classic, ADDR).as_deref(), Some("110b"));
        assert_eq!(ids(classic), Some(Ids { vid: 0x054c, pid: 0x0d58, usb: true }));
        let low = r"BTHLEDEVICE\{0000180F-0000-1000-8000-00805F9B34FB}_DEV_VID&02046D_PID&B034_REV&0007_A1B2C3D4E5F6\8&1&0&0010";
        assert_eq!(service(low, ADDR).as_deref(), Some("180f"));
        assert_eq!(ids(low), Some(Ids { vid: 0x046d, pid: 0xb034, usb: true }));
        // A maker from Bluetooth's own list.
        assert_eq!(ids(r"BTHENUM\{0000110B-0000-1000-8000-00805F9B34FB}_VID&0001004C_PID&2014\7&1"), Some(Ids { vid: 0x004c, pid: 0x2014, usb: false }));
        assert_eq!(ids(r"BTHENUM\{0000110B-0000-1000-8000-00805F9B34FB}_LOCALMFG&0002\7&1"), None);
        assert_eq!(service(r"BTHENUM\{9B26D8C0-A8ED-440B-95B0-C4714A518BCC}_LOCALMFG&0002\7&1", ADDR).as_deref(), Some("9b26d8c0-a8ed-440b-95b0-c4714a518bcc"));
        // One made from the device's address stays here.
        assert_eq!(service(r"BTHENUM\{9B26D8C0-A8ED-440B-95B0-A1B2C3D4E5F6}_LOCALMFG&0002\7&1", ADDR), None);
        assert_eq!(service(r"BTHENUM\DEV_A1B2C3D4E5F6\7&1", ADDR), None);
    }

    #[test]
    fn a_connected_bluetooth_device_has_a_card() {
        let list = bluetooth(&[earbuds()], &[], &[]);
        assert_eq!(list.len(), 1);
        assert_eq!((list[0].key.as_str(), list[0].why, list[0].sub()), ("bt:A1B2C3D4E5F6", Why::Unknown, "Bluetooth"));
        // Plain sound only: it says so.
        let plain = BtInfo { services: vec!["110b".into(), "111e".into()], name: "Kitchen speaker".into(), ..earbuds() };
        let u = &bluetooth(&[plain], &[], &[])[0];
        assert_eq!((u.kind, u.why), (Kind::Speaker, Why::NoLevel));
        let unnamed = BtInfo { name: "Flip 6".into(), class: Some(0x240414), ..earbuds() };
        assert_eq!(bluetooth(&[unnamed], &[], &[])[0].kind, Kind::Speaker);
        // A mouse whose maker has a channel of its own.
        let mouse = BtInfo { name: "BT5.2".into(), kind: Some(Kind::Mouse), class: None, services: vec!["1812".into()], hid: vec![(1, 2), (0xff43, 0x202)], ..earbuds() };
        let u = &bluetooth(&[mouse], &[], &[])[0];
        assert_eq!((u.kind, u.why), (Kind::Mouse, Why::Unknown));
    }

    #[test]
    fn what_has_no_card() {
        // A phone, a PC, a watch and a TV.
        for class in [0x5a020c, 0x2a010c, 0x000704, 0x08043c] {
            assert!(bluetooth(&[BtInfo { class: Some(class), ..earbuds() }], &[], &[]).is_empty(), "{class:06x}");
        }
        // Low energy, and nothing says it's for sound or input.
        assert!(bluetooth(&[BtInfo { name: "Band 8".into(), class: None, services: vec!["180f".into()], ..earbuds() }], &[], &[]).is_empty());
        // It has a card already, or its other half has.
        assert!(bluetooth(&[earbuds()], &[], &[added("bt:A1B2C3D4E5F6", "Mine", "Bluetooth", Kind::Earbuds)]).is_empty());
        assert!(bluetooth(&[earbuds()], &["Camille's Soundwave Air 2".into()], &[]).is_empty());
        assert_eq!(bluetooth(&[earbuds(), BtInfo { addr: "0000000000AA".into(), ..earbuds() }], &[], &[]).len(), 1);
        // A DualSense.
        let pad = BtInfo { name: "DualSense Wireless Controller".into(), ids: Some(Ids { vid: 0x054c, pid: 0x0ce6, usb: true }), class: Some(0x002508), ..earbuds() };
        assert!(bluetooth(&[pad], &[], &[]).is_empty());
    }

    #[test]
    fn usb_receivers() {
        let list = [
            hid(0x258a, 0x0150, 1, 6, "Gaming KB"),
            hid(0x258a, 0x0150, 0xff00, 1, "Gaming KB"),
            hid(0x9999, 0x0001, 1, 2, "2.4G Wireless Receiver"),
            hid(0x9999, 0x0001, 0xff02, 1, "2.4G Wireless Receiver"),
            hid(0x9999, 0x0002, 1, 6, "Wireless Keyboard"),
            // Nothing says they're wireless, and no brand of ours.
            hid(0x9999, 0x0003, 1, 6, "Office keyboard"),
            hid(0x9999, 0x0003, 0xff00, 1, "Office keyboard"),
            hid(0x0b05, 0x19af, 0xff72, 0xa1, "AURA LED Controller"),
            hid(0x054c, 0x0ce6, 1, 5, "DualSense Wireless Controller"),
            hid(0x045e, 0x02ff, 1, 5, "Xbox Wireless Controller"),
            hid(0x1532, 0x00c1, 1, 2, "Razer Viper V3 Pro"),
        ];
        let got: Vec<(String, Kind, Why)> = usb(&list, &[], &[], &[]).into_iter().map(|u| (u.name, u.kind, u.why)).collect();
        assert_eq!(
            got,
            [
                ("Gaming KB".into(), Kind::Keyboard, Why::Unsure),
                ("2.4G Wireless Receiver".into(), Kind::Mouse, Why::Unknown),
                ("Wireless Keyboard".into(), Kind::Keyboard, Why::NoLevel),
                ("Razer Viper V3 Pro".into(), Kind::Mouse, Why::Silent),
            ]
        );
        // Read already: no second card.
        let viper = [added("rz:razer viper v3 pro", "My mouse", "Razer (dongle)", Kind::Mouse)];
        assert!(usb(&list, &[(0x258a, 0x0150)], &viper, &[]).iter().all(|u| u.name != "Gaming KB" && u.kind != Kind::Mouse || u.why == Why::Unknown));
    }

    #[test]
    fn logitech_shows_only_when_nothing_of_theirs_is_read() {
        let list = [hid(0x046d, 0xc539, 1, 2, "USB Receiver"), hid(0x046d, 0xc539, 0xff00, 1, "USB Receiver"), hid(0x046d, 0xc088, 0xff00, 1, "PRO Wireless Gaming Mouse"), hid(0x046d, 0xc088, 1, 2, "PRO Wireless Gaming Mouse")];
        let mouse = [added("lg:pro wireless", "PRO Wireless", "Logitech G HUB", Kind::Mouse)];
        assert!(usb(&list, &[], &mouse, &[]).is_empty());
        assert_eq!(usb(&list[..2], &[], &[], &[])[0].why, Why::Silent);
        // A headset next to the mouse, on its own dongle.
        let mut both = list.to_vec();
        both.extend([hid(0x046d, 0x0aff, 0x0c, 1, "G522 LIGHTSPEED Wireless Gaming Headset"), hid(0x046d, 0x0aff, 0xffa0, 1, "G522 LIGHTSPEED Wireless Gaming Headset")]);
        let got = usb(&both, &[], &mouse, &[]);
        assert_eq!(got.len(), 1);
        assert_eq!((got[0].kind, got[0].why), (Kind::Headset, Why::Unknown));
    }
}
