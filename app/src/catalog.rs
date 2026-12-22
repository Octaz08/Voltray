//! Headsets and mice that answer a battery question with a short reply:
//! Corsair and HyperX headsets, SteelSeries and ASUS ROG mice here, and the
//! many more of `models.rs`, whose questions are in `recipe.rs`.
//!
//! Every request here only asks; nothing is ever set on a device. Product ids,
//! which HID collection takes the request, the request bytes and where the
//! answer sits follow the projects that documented each protocol: the Linux
//! kernel's hid-corsair-void driver and HeadsetControl
//! (github.com/Sapd/HeadsetControl) for the headsets, rivalcfg
//! (github.com/flozz/rivalcfg) for SteelSeries mice, G-Helper
//! (github.com/seerge/g-helper) for ASUS ROG mice.
//!
//! None of them has been tried on real hardware yet: the device page says so
//! ("Not confirmed on this model yet"), and the diagnostics report shows what
//! each device answered.

use crate::model::{clamp_pct, Kind, Status};
use crate::models::{BRANDS, MORE};
use crate::recipe::{Recipe, Talk};

pub const CORSAIR: u16 = 0x1b1c;
pub const HYPERX_HP: u16 = 0x03f0;
pub const HYPERX_KINGSTON: u16 = 0x0951;
pub const STEELSERIES: u16 = 0x1038;
pub const ASUS: u16 = 0x0b05;

/// Which HID collection takes the requests; a model lists them in order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Open {
    /// The collection with this usage page and usage.
    Usage(u16, u16),
    /// Any collection with this usage page.
    Page(u16),
    /// Any collection of this USB interface.
    Iface(i32),
    /// The collection of this interface whose path has this "&colNN".
    IfaceCol(i32, &'static str),
    /// Any vendor-defined collection (usage page 0xFF00 and up).
    Vendor,
    /// The collection with this usage page and usage, when the product's name
    /// has this in it: for ids that other devices carry too.
    Named(u16, u16, &'static str),
    /// A controller's own collection, not on Bluetooth (Windows reads those).
    /// Never the one Windows made for XInput ("&ig_"): opening it stops games.
    Pad,
}

/// How a model is asked, and where its answer sits.
#[derive(Clone, Copy, Debug)]
pub enum Proto {
    /// Corsair VOID family and HS70: `C9 64` asks for report 0x64.
    CorsairVoid,
    /// Corsair "Bragi" headsets: get property 0x0F (level, 0 to 1000) and
    /// 0x10 (1: charging). `prefix` comes before the target byte; `wake` asks
    /// the receiver its firmware and heartbeat first (VOID Wireless V2,
    /// Virtuoso MAX, HS80 MAX).
    CorsairBragi { prefix: &'static [u8], target: u8, wake: bool },
    /// HyperX Cloud II Wireless: `06 FF BB 02` level, `06 FF BB 03` charging.
    HyperxCloud2,
    /// HyperX Cloud Alpha Wireless: `21 BB 03` link, `21 BB 0C` charging, `21 BB 0B` level.
    HyperxAlpha,
    /// HyperX Cloud Alpha 2 Wireless: `52 01` link, `50 02` battery.
    HyperxAlpha2,
    /// HyperX Cloud III S Wireless: `0C 02 03 01 00 op`, op 02 link, 06 level, 48 charging.
    HyperxCloud3s,
    /// HyperX Cloud Flight: `21 FF 05`, the battery's voltage.
    HyperxFlight,
    /// SteelSeries Aerox and Prime Wireless: `92` on the cable, `D2` on the dongle.
    SsAerox { cmd: u8 },
    /// SteelSeries Rival 3 Wireless and Rival 650: `AA 01`.
    SsRival,
    /// ASUS mice: `12 07` with this report id, padded to `len` bytes; older
    /// mice give the level in quarters, at byte `at`.
    Rog { report: u8, len: usize, quarters: bool, at: usize },
    /// Fixed questions, written down in `recipe.rs`.
    Recipe(&'static Recipe),
    /// A conversation from `recipe.rs`; `charging`: it says when it charges.
    Talk { ask: Talk, charging: bool },
    /// A conversation where the answers come on another collection (usage page, usage).
    Split { ask: Talk, hear: (u16, u16) },
    /// Nothing is asked: the mouse sends its level every few seconds.
    Announced,
}

#[derive(Debug)]
pub struct Model {
    pub vid: u16,
    pub pids: &'static [u16],
    pub name: &'static str,
    pub kind: Kind,
    /// The product ids of the device on its cable (so it charges).
    pub wired: bool,
    pub open: &'static [Open],
    pub proto: Proto,
}

const VOID_OPEN: &[Open] = &[Open::Usage(0xffc5, 0x0001), Open::Iface(3)];
const fn void(pids: &'static [u16], name: &'static str) -> Model {
    Model { vid: CORSAIR, pids, name, kind: Kind::Headset, wired: false, open: VOID_OPEN, proto: Proto::CorsairVoid }
}

const BRAGI_XT: &[Open] = &[Open::Usage(0xff42, 0x0001), Open::Iface(3)];
const BRAGI_V2: &[Open] = &[Open::Iface(4)];
const fn bragi(pids: &'static [u16], name: &'static str, wired: bool, open: &'static [Open], proto: Proto) -> Model {
    Model { vid: CORSAIR, pids, name, kind: Kind::Headset, wired, open, proto }
}
const XT_HEADSET: Proto = Proto::CorsairBragi { prefix: &[0x02], target: 0x09, wake: false };
const XT_SELF: Proto = Proto::CorsairBragi { prefix: &[0x02], target: 0x08, wake: false };
const V2: Proto = Proto::CorsairBragi { prefix: &[0x00, 0x02], target: 0x09, wake: true };

const fn hyperx(vid: u16, pids: &'static [u16], name: &'static str, open: &'static [Open], proto: Proto) -> Model {
    Model { vid, pids, name, kind: Kind::Headset, wired: false, open, proto }
}

const SS_IFACE3: &[Open] = &[Open::Iface(3)];
const fn aerox(pids: &'static [u16], name: &'static str, wired: bool) -> Model {
    let cmd = if wired { 0x92 } else { 0xd2 };
    Model { vid: STEELSERIES, pids, name, kind: Kind::Mouse, wired, open: SS_IFACE3, proto: Proto::SsAerox { cmd } }
}

const MI_00: &[Open] = &[Open::Iface(0)];
const MI_01: &[Open] = &[Open::Iface(1)];
const MI_02: &[Open] = &[Open::Iface(2)];
const MI_03: &[Open] = &[Open::Iface(3)];
const OMNI: &[Open] = &[Open::IfaceCol(2, "&col03")];
const ROG: Proto = Proto::Rog { report: 0x00, len: 65, quarters: false, at: 5 };
const ROG_64: Proto = Proto::Rog { report: 0x00, len: 64, quarters: false, at: 5 };
const ROG_QUARTERS: Proto = Proto::Rog { report: 0x00, len: 65, quarters: true, at: 5 };
const ROG_OMNI: Proto = Proto::Rog { report: 0x03, len: 64, quarters: false, at: 5 };
const fn rog(pids: &'static [u16], name: &'static str, wired: bool, open: &'static [Open], proto: Proto) -> Model {
    Model { vid: ASUS, pids, name, kind: Kind::Mouse, wired, open, proto }
}

/// Wireless models only: a wired-only headset or mouse has no battery. The
/// same mouse on its cable and on its dongle has two entries and one name,
/// so it keeps one icon.
pub static MODELS: &[Model] = &[
    // Corsair, from the kernel's list of wireless VOIDs, plus the HS70.
    void(&[0x0a0c, 0x0a2b, 0x1b23, 0x1b25, 0x1b27], "Corsair VOID Wireless"),
    void(&[0x0a14, 0x0a16, 0x0a1a], "Corsair VOID PRO Wireless"),
    void(&[0x0a51, 0x0a55, 0x0a75], "Corsair VOID ELITE Wireless"),
    void(&[0x0a38], "Corsair HS70 Wireless"),
    void(&[0x0a4f], "Corsair HS70 PRO Wireless"),
    bragi(&[0x0a64], "Corsair Virtuoso XT", false, BRAGI_XT, XT_HEADSET),
    bragi(&[0x0a62], "Corsair Virtuoso XT", true, BRAGI_XT, XT_SELF),
    bragi(&[0x0a3e], "Corsair Virtuoso SE", false, BRAGI_XT, XT_HEADSET),
    bragi(&[0x0a3d], "Corsair Virtuoso SE", true, BRAGI_XT, XT_HEADSET),
    bragi(&[0x2a08], "Corsair VOID Wireless V2", false, BRAGI_V2, V2),
    bragi(&[0x2a02], "Corsair Virtuoso MAX Wireless", false, BRAGI_V2, V2),
    bragi(&[0x0a97], "Corsair HS80 MAX Wireless", false, BRAGI_V2, V2),
    // HyperX.
    hyperx(HYPERX_HP, &[0x0696, 0x018b], "HyperX Cloud II Wireless", &[Open::Usage(0xff90, 0x0303)], Proto::HyperxCloud2),
    hyperx(HYPERX_HP, &[0x098d], "HyperX Cloud Alpha Wireless", &[Open::Vendor], Proto::HyperxAlpha),
    hyperx(HYPERX_HP, &[0x08be], "HyperX Cloud Alpha 2 Wireless", &[Open::Usage(0xff13, 0xff00), Open::Iface(2)], Proto::HyperxAlpha2),
    hyperx(HYPERX_HP, &[0x02cc], "HyperX Cloud III S Wireless", &[Open::Usage(0x01c0, 0x0001), Open::Iface(3)], Proto::HyperxCloud3s),
    hyperx(HYPERX_KINGSTON, &[0x16c4, 0x1723], "HyperX Cloud Flight", &[Open::Vendor], Proto::HyperxFlight),
    // SteelSeries mice.
    aerox(&[0x1838, 0x1878], "SteelSeries Aerox 3 Wireless", false),
    aerox(&[0x183a, 0x187a], "SteelSeries Aerox 3 Wireless", true),
    aerox(&[0x1852, 0x185c, 0x1860], "SteelSeries Aerox 5 Wireless", false),
    aerox(&[0x1854, 0x185e, 0x1862], "SteelSeries Aerox 5 Wireless", true),
    aerox(&[0x1858, 0x1874], "SteelSeries Aerox 9 Wireless", false),
    aerox(&[0x185a, 0x1876], "SteelSeries Aerox 9 Wireless", true),
    aerox(&[0x1840], "SteelSeries Prime Wireless", false),
    aerox(&[0x1842], "SteelSeries Prime Wireless", true),
    aerox(&[0x1848], "SteelSeries Prime Mini Wireless", false),
    aerox(&[0x184a], "SteelSeries Prime Mini Wireless", true),
    Model { vid: STEELSERIES, pids: &[0x1830], name: "SteelSeries Rival 3 Wireless", kind: Kind::Mouse, wired: false, open: SS_IFACE3, proto: Proto::SsRival },
    Model { vid: STEELSERIES, pids: &[0x1872], name: "SteelSeries Rival 3 Wireless Gen 2", kind: Kind::Mouse, wired: false, open: SS_IFACE3, proto: Proto::SsRival },
    Model { vid: STEELSERIES, pids: &[0x1726], name: "SteelSeries Rival 650 Wireless", kind: Kind::Mouse, wired: false, open: MI_00, proto: Proto::SsRival },
    Model { vid: STEELSERIES, pids: &[0x172b], name: "SteelSeries Rival 650 Wireless", kind: Kind::Mouse, wired: true, open: MI_00, proto: Proto::SsRival },
    // ASUS ROG and TUF mice.
    rog(&[0x18e5], "ROG Chakram", false, MI_00, ROG_QUARTERS),
    rog(&[0x18e3], "ROG Chakram", true, MI_00, ROG_QUARTERS),
    rog(&[0x1a1a], "ROG Chakram X", false, MI_00, ROG),
    rog(&[0x1a18], "ROG Chakram X", true, MI_00, ROG),
    rog(&[0x1a72], "ROG Gladius III Aimpoint", false, MI_00, ROG),
    rog(&[0x1a70], "ROG Gladius III Aimpoint", true, MI_00, ROG),
    rog(&[0x1b0c], "ROG Gladius III Aimpoint EVA-02", false, MI_00, ROG),
    rog(&[0x1b0a], "ROG Gladius III Aimpoint EVA-02", true, MI_00, ROG),
    rog(&[0x197f], "ROG Gladius III Wireless", false, MI_00, ROG),
    rog(&[0x197d], "ROG Gladius III Wireless", true, MI_00, ROG),
    rog(&[0x18a0], "ROG Gladius II Wireless", false, MI_02, ROG_QUARTERS),
    rog(&[0x1a94], "ROG Harpe Ace Aim Lab Edition", false, MI_00, ROG),
    rog(&[0x1a92], "ROG Harpe Ace Aim Lab Edition", true, MI_00, ROG),
    rog(&[0x1b67], "ROG Harpe Ace Extreme", true, MI_00, ROG),
    rog(&[0x1b63], "ROG Harpe Ace Mini", true, MI_00, ROG_64),
    rog(&[0x1ad0], "ROG Harpe II Ace", false, OMNI, ROG_OMNI),
    rog(&[0x1c69], "ROG Harpe II Ace", true, MI_00, ROG_64),
    rog(&[0x1b16], "ROG Keris II Ace", true, MI_00, ROG),
    rog(&[0x1c0c, 0x1d4c], "ROG Keris II Origin", true, MI_00, ROG_64),
    rog(&[0x1960], "ROG Keris Wireless", false, MI_00, ROG_QUARTERS),
    rog(&[0x195e], "ROG Keris Wireless", true, MI_00, ROG_QUARTERS),
    rog(&[0x1a59], "ROG Keris Wireless EVA Edition", false, MI_00, ROG_QUARTERS),
    rog(&[0x1a57], "ROG Keris Wireless EVA Edition", true, MI_00, ROG_QUARTERS),
    rog(&[0x1a68], "ROG Keris Wireless AimPoint", false, MI_00, ROG),
    rog(&[0x1a66], "ROG Keris Wireless AimPoint", true, MI_00, ROG),
    rog(&[0x1908], "ROG Pugio II", false, MI_00, ROG_QUARTERS),
    rog(&[0x1906], "ROG Pugio II", true, MI_00, ROG_QUARTERS),
    rog(&[0x1979], "ROG Spatha X", false, MI_00, ROG),
    rog(&[0x1977], "ROG Spatha X", true, MI_00, ROG),
    rog(&[0x18b4], "ROG Strix Carry", false, MI_01, Proto::Rog { report: 0x00, len: 65, quarters: true, at: 7 }),
    rog(&[0x1949], "ROG Strix Impact II Wireless", false, MI_00, ROG_QUARTERS),
    rog(&[0x1947], "ROG Strix Impact II Wireless", true, MI_00, ROG_QUARTERS),
    rog(&[0x19f4, 0x1a8d], "TUF Gaming M4 Wireless", false, MI_00, ROG),
    rog(&[0x1af5], "TX Gaming Mouse Mini", false, MI_00, ROG),
    rog(&[0x1af3], "TX Gaming Mouse Mini", true, MI_00, ROG),
    rog(&[0x1c57], "TUF Gaming Mini Miku Edition", false, MI_00, ROG),
    rog(&[0x1c56], "TUF Gaming Mini Miku Edition", true, MI_00, ROG),
    rog(&[0x1a24], "ASUS MD200", false, MI_02, ROG),
    rog(&[0x1cd3], "ProArt Mouse MD301", false, MI_03, ROG),
    rog(&[0x1cd5], "ProArt Mouse MD301", true, MI_03, ROG),
    // The ROG Omni receiver: several mice share it, so it says only "ROG mouse".
    rog(&[0x1ace], "ROG mouse (Omni receiver)", false, OMNI, ROG_OMNI),
];

/// Every model of both tables.
pub fn models() -> impl Iterator<Item = &'static Model> {
    MODELS.iter().chain(MORE)
}

pub fn model_for(vid: u16, pid: u16) -> Option<&'static Model> {
    models().find(|m| m.vid == vid && m.pids.contains(&pid))
}

/// The model of a USB device, unless its name says it's another one with the same id.
pub fn known(vid: u16, pid: u16, product: &str) -> Option<&'static Model> {
    models().find(|m| m.vid == vid && m.pids.contains(&pid) && m.open.iter().any(|o| fits(o, product)))
}

fn fits(open: &Open, product: &str) -> bool {
    match open {
        Open::Named(_, _, name) => product.to_ascii_lowercase().contains(&name.to_ascii_lowercase()),
        _ => true,
    }
}

/// Every model with this id: the ROG Omni receiver has a mouse and a keyboard.
pub fn models_for(vid: u16, pid: u16) -> impl Iterator<Item = &'static Model> {
    models().filter(move |m| m.vid == vid && m.pids.contains(&pid))
}

/// One icon per device, whether it's on its cable or its dongle.
pub fn key_for(m: &Model) -> String {
    format!("cat:{}", m.name.to_ascii_lowercase())
}

/// "Corsair (dongle)", "ASUS (USB cable)"…
pub fn source(m: &Model) -> &'static str {
    let brand = BRANDS.iter().find(|b| m.name.starts_with(b.0)).unwrap_or(&BRANDS[BRANDS.len() - 1]);
    if m.wired {
        brand.2
    } else {
        brand.1
    }
}

/// A source name that was saved, as readings use it.
pub fn known_source(s: &str) -> Option<&'static str> {
    BRANDS.iter().flat_map(|b| [b.1, b.2]).find(|known| *known == s)
}

/// This device never says when it charges (from its key).
pub fn never_says_charging(key: &str) -> bool {
    let silent = |m: &Model| match m.proto {
        Proto::Recipe(r) => !r.charging,
        Proto::Talk { charging, .. } => !charging,
        _ => false,
    };
    key.starts_with("cat:") && models().any(|m| silent(m) && key_for(m) == key)
}

/// What one answer says.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Answer {
    /// The level, when it gave one (some headsets don't while charging).
    On { level: Option<u8>, charging: bool },
    /// The dongle answered: the device is off or out of range.
    Off,
}

// ------------------------------------------------------------------ answers

/// Corsair VOID report 0x64: [id, buttons, level | mic up, link, state].
/// Link 177 is connected; state 1 normal, 2 low, 3 critical, 4 full, 5
/// charging (the level reads too high while charging, so it isn't used).
pub fn void_answer(r: &[u8]) -> Option<Answer> {
    if r.len() < 5 || r[0] != 0x64 {
        return None;
    }
    if r[3] != 177 {
        return Some(Answer::Off);
    }
    let level = Some((r[2] & 0x7f).min(100));
    Some(match r[4] {
        0 => Answer::Off,
        1..=3 => Answer::On { level, charging: false },
        4 => Answer::On { level: Some(100), charging: true },
        5 => Answer::On { level: None, charging: true },
        _ => return None,
    })
}

/// Corsair Bragi reply: [0x01, from, 0x02 (get), status, value (4 bytes LE)].
/// Some(Err(status)) when the device refused.
pub fn bragi_value(r: &[u8], from: u8) -> Option<Result<u32, u8>> {
    if r.len() < 8 || r[0] != 0x01 || r[1] != from || r[2] != 0x02 {
        return None;
    }
    if r[3] != 0 {
        return Some(Err(r[3]));
    }
    Some(Ok(u32::from_le_bytes([r[4], r[5], r[6], r[7]])))
}

/// Bragi's level is 0 to 1000; 0 or more than 1000 is something else.
pub fn bragi_level(v: u32) -> Option<u8> {
    (1..=1000).contains(&v).then(|| ((v + 5) / 10).min(100) as u8)
}

/// The request for a Bragi property.
pub fn bragi_request(prefix: &[u8], target: u8, property: u8) -> Vec<u8> {
    let mut r = prefix.to_vec();
    r.extend_from_slice(&[target, 0x02, property]);
    r
}

/// The device that answers a Bragi request: 0x01 when the receiver passes it
/// on to the headset, 0x00 when a wired headset answers for itself.
pub fn bragi_from(target: u8) -> u8 {
    if target == 0x08 {
        0x00
    } else {
        0x01
    }
}

/// HyperX Cloud II Wireless reply: [06 FF BB cmd, …]; level at 7, charging at 4.
pub fn cloud2_reply(r: &[u8], cmd: u8) -> bool {
    r.len() >= 8 && r[..4] == [0x06, 0xff, 0xbb, cmd]
}

/// HyperX Cloud Alpha Wireless reply: [21 BB cmd value].
pub fn alpha_reply(r: &[u8], cmd: u8) -> bool {
    r.len() >= 4 && r[0] == 0x21 && r[1] == 0xbb && r[2] == cmd
}

/// HyperX Cloud Alpha 2 Wireless: the answer to `cmd sub` is [cmd+1 sub …].
pub fn alpha2_reply(r: &[u8], cmd: u8, sub: u8) -> bool {
    r.len() >= 4 && r[0] == cmd.wrapping_add(1) && r[1] == sub
}

/// Its battery answer: [51 02 level charging …].
pub fn alpha2_answer(r: &[u8]) -> Option<Answer> {
    (r[2] <= 100).then_some(Answer::On { level: Some(r[2]), charging: r[3] == 0x01 })
}

/// HyperX Cloud III S Wireless request and reply: [0C 02 03 01 00 op] and
/// [0C · · 01 · op value].
pub fn cloud3s_request(op: u8) -> [u8; 6] {
    [0x0c, 0x02, 0x03, 0x01, 0x00, op]
}

pub fn cloud3s_reply(r: &[u8], op: u8) -> bool {
    r.len() >= 7 && r[0] == 0x0c && r[3] == 0x01 && r[5] == op
}

/// HyperX Cloud Flight: [21 FF 05 mV-high mV-low …], 15 or 20 bytes. Above
/// 4107 mV it's charging (and the voltage says nothing of the level).
pub fn flight_answer(r: &[u8]) -> Option<Answer> {
    if r.len() != 15 && r.len() != 20 {
        return None;
    }
    let mv = u16::from_be_bytes([r[3], r[4]]);
    if mv > 0x100b {
        return Some(Answer::On { level: None, charging: true });
    }
    Some(Answer::On { level: Some(flight_percent(mv)), charging: false })
}

/// HyperX's own curve for the Cloud Flight.
pub fn flight_percent(mv: u16) -> u8 {
    let v = mv as f64;
    let p = if mv <= 3648 {
        0.00125 * v
    } else if mv > 3975 {
        100.0
    } else {
        0.000_000_025_475_05 * v.powi(4) - 0.000_390_029_9 * v.powi(3) + 2.238_321 * v.powi(2) - 5706.256 * v + 5_452_299.0
    };
    clamp_pct(p.round() as i32)
}

/// SteelSeries Aerox / Prime: [·, level step | 0x80 charging]; the level in
/// 5% steps from 1 (0%) to 21 (100%).
pub fn aerox_answer(r: &[u8]) -> Option<Answer> {
    if r.len() < 2 {
        return None;
    }
    let step = r[1] & 0x7f;
    if !(1..=21).contains(&step) {
        return None;
    }
    Some(Answer::On { level: Some((step - 1) * 5), charging: r[1] & 0x80 != 0 })
}

/// SteelSeries Rival 3 Wireless, Rival 650: [level, ·, charging].
pub fn rival_answer(r: &[u8]) -> Option<Answer> {
    if r.len() < 3 || r[0] > 100 {
        return None;
    }
    Some(Answer::On { level: Some(r[0]), charging: r[2] != 0 })
}

/// ASUS mice, report id first: [id, 12, 07, …, level at `at`, …, charging at
/// 10]. A mouse that sleeps answers 0 and isn't charging; FF AA means the
/// mouse doesn't know the request.
pub fn rog_answer(r: &[u8], quarters: bool, at: usize) -> Option<Answer> {
    if r.len() < 11 || r[1] != 0x12 || r[2] != 0x07 {
        return None;
    }
    let level = if quarters { r[at].saturating_mul(25) } else { r[at] };
    let charging = r[10] > 0;
    if level == 0 && !charging {
        return Some(Answer::Off);
    }
    Some(Answer::On { level: Some(level.min(100)), charging })
}

/// A model that's plugged in.
type Id = (u16, u16, Kind);

/// What's kept between polls: the collection that answered, the last level
/// (for headsets that don't give one while charging), and which devices
/// answered at least once (only those are shown as off).
#[derive(Default)]
pub struct Cache {
    #[cfg_attr(not(windows), allow(dead_code))]
    paths: std::collections::HashMap<Id, std::ffi::CString>,
    pub last: std::collections::HashMap<String, u8>,
    pub seen: std::collections::HashSet<String>,
    /// The last answer of the devices that mustn't be asked at every poll.
    #[cfg_attr(not(windows), allow(dead_code))]
    rested: std::collections::HashMap<Id, (std::time::Instant, Option<Answer>)>,
    /// The mice that send their level by themselves.
    #[cfg(windows)]
    ears: io::Ears,
}

/// The same mouse on its cable and its dongle, one icon: what the second one
/// changes. A level wins over none, and charging over not charging.
pub fn both_ways(first: Status, second: Status) -> Option<Status> {
    match (first, second) {
        (Status::Offline, Status::Online { .. }) => Some(second),
        (Status::Online { charging: false, .. }, Status::Online { charging: true, .. }) => Some(second),
        _ => None,
    }
}

/// How many seconds an answer stays good for a device that rests between
/// questions: one that's off is asked again sooner, to see it come back.
pub fn good_for(m: &Model, answer: Option<Answer>) -> u64 {
    match (m.proto, answer) {
        (Proto::Recipe(r), Some(Answer::On { .. })) => r.rest,
        (Proto::Recipe(r), _) => r.rest.min(60),
        _ => 0,
    }
}

/// The status to show for an answer, or None to show nothing yet.
pub fn status(m: &Model, cache: &mut Cache, answer: Option<Answer>) -> Option<Status> {
    let key = key_for(m);
    match answer {
        Some(Answer::On { level, charging }) => {
            let level = match level {
                Some(l) => {
                    cache.last.insert(key.clone(), l);
                    l
                }
                None => *cache.last.get(&key)?,
            };
            cache.seen.insert(key);
            Some(Status::Online { level, charging: charging || (m.wired && level < 100) })
        }
        // Plugged in, and some mice stop answering then: it's charging.
        _ if m.wired && cache.last.contains_key(&key) => Some(Status::Online { level: cache.last[&key], charging: true }),
        Some(Answer::Off) | None if cache.seen.contains(&key) => Some(Status::Offline),
        _ => None,
    }
}

#[cfg(windows)]
pub use io::poll;

#[cfg(windows)]
mod io {
    use super::*;
    use crate::hid_wire::HidWire;
    use crate::model::Reading;
    use crate::recipe::{self, Heard, Pair};
    use hidapi::{DeviceInfo, HidApi, HidDevice};
    use std::ffi::CString;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    /// Throw away what the device sent before the request.
    fn drain(dev: &HidDevice) {
        let mut buf = [0u8; 128];
        for _ in 0..32 {
            match dev.read_timeout(&mut buf, 0) {
                Ok(n) if n > 0 => continue,
                _ => break,
            }
        }
    }

    /// Send `req` (report id first) padded to `len`, then read until `accept`
    /// likes a report or `ms` milliseconds pass.
    fn ask(dev: &HidDevice, req: &[u8], len: usize, ms: u64, accept: impl Fn(&[u8]) -> bool) -> Result<Vec<u8>, String> {
        drain(dev);
        let mut out = req.to_vec();
        if out.len() < len {
            out.resize(len, 0);
        }
        dev.write(&out).map_err(|e| format!("write: {e}"))?;
        let deadline = Instant::now() + Duration::from_millis(ms);
        let mut buf = [0u8; 128];
        loop {
            let left = deadline.saturating_duration_since(Instant::now()).as_millis() as i32;
            if left <= 0 {
                return Err("no answer".into());
            }
            match dev.read_timeout(&mut buf, left.min(50)) {
                Ok(n) if n > 0 && accept(&buf[..n]) => return Ok(buf[..n].to_vec()),
                Ok(_) => {}
                Err(e) => return Err(format!("read: {e}")),
            }
        }
    }

    /// Ask one device; Err when this collection didn't answer at all.
    fn read(dev: &HidDevice, m: &Model) -> Result<Answer, String> {
        match m.proto {
            Proto::CorsairVoid => {
                let r = ask(dev, &[0xc9, 0x64], 2, 500, |r| r.len() >= 5 && r[0] == 0x64)?;
                void_answer(&r).ok_or_else(|| format!("unknown state {:02x?}", &r[..5]))
            }
            Proto::CorsairBragi { prefix, target, wake } => {
                let len = prefix.len() + 63;
                let from = bragi_from(target);
                let get = |prop: u8, ms: u64| {
                    ask(dev, &bragi_request(prefix, target, prop), len, ms, |r| bragi_value(r, from).is_some())
                        .map(|r| bragi_value(&r, from))
                };
                if wake {
                    // Firmware and heartbeat from the receiver, then the
                    // headset's heartbeat: no answer means it's off.
                    let receiver = |prop: u8| ask(dev, &bragi_request(prefix, 0x08, prop), len, 300, |r| r.len() >= 4);
                    receiver(0x13)?;
                    let _ = receiver(0x12);
                    if get(0x12, 500).is_err() {
                        return Ok(Answer::Off);
                    }
                }
                // The receiver sometimes answers with something else: ask again.
                let mut level = None;
                for _ in 0..3 {
                    match get(0x0f, 500) {
                        Ok(Some(Ok(v))) => {
                            level = bragi_level(v);
                            if level.is_some() {
                                break;
                            }
                        }
                        Ok(Some(Err(status))) => return Err(format!("refused, status {status:02x}")),
                        Ok(None) => {}
                        // No answer: another collection, or the headset is off.
                        Err(e) => return Err(e),
                    }
                }
                let Some(level) = level else { return Ok(Answer::Off) };
                let charging = matches!(get(0x10, 500), Ok(Some(Ok(1))));
                Ok(Answer::On { level: Some(level), charging })
            }
            Proto::HyperxCloud2 => {
                let get = |cmd: u8| {
                    let r = ask(dev, &[0x06, 0xff, 0xbb, cmd], 52, 1000, |r| cloud2_reply(r, cmd));
                    std::thread::sleep(Duration::from_millis(20));
                    r
                };
                let level = get(0x02)?[7];
                let charging = get(0x03).map(|r| r[4] == 1).unwrap_or(false);
                Ok(if level <= 100 { Answer::On { level: Some(level), charging } } else { Answer::Off })
            }
            Proto::HyperxAlpha => {
                let get = |cmd: u8| ask(dev, &[0x21, 0xbb, cmd], 31, 1000, |r| alpha_reply(r, cmd)).map(|r| r[3]);
                if get(0x03)? == 0x01 {
                    return Ok(Answer::Off);
                }
                let charging = get(0x0c)? == 0x01;
                let level = get(0x0b).ok().filter(|l| (1..=100).contains(l));
                Ok(Answer::On { level, charging })
            }
            Proto::HyperxAlpha2 => {
                let link = ask(dev, &[0x52, 0x01], 64, 1000, |r| alpha2_reply(r, 0x52, 0x01))?;
                if link[2] == 0x00 {
                    return Ok(Answer::Off);
                }
                let r = ask(dev, &[0x50, 0x02], 64, 1000, |r| alpha2_reply(r, 0x50, 0x02))?;
                alpha2_answer(&r).ok_or_else(|| "level out of range".into())
            }
            Proto::HyperxCloud3s => {
                let get = |op: u8| ask(dev, &cloud3s_request(op), 64, 1000, |r| cloud3s_reply(r, op)).map(|r| r[6]);
                if get(0x02)? != 0x02 {
                    return Ok(Answer::Off);
                }
                let level = get(0x06)?;
                if level > 100 {
                    return Ok(Answer::Off);
                }
                let charging = get(0x48).map(|c| c == 0x01).unwrap_or(false);
                Ok(Answer::On { level: Some(level), charging })
            }
            Proto::HyperxFlight => {
                let r = ask(dev, &[0x21, 0xff, 0x05], 20, 1000, |r| r.len() == 15 || r.len() == 20)?;
                flight_answer(&r).ok_or_else(|| "unexpected answer".into())
            }
            Proto::SsAerox { cmd } => {
                let r = ask(dev, &[0x00, cmd], 2, 300, |r| r.len() >= 2)?;
                aerox_answer(&r).ok_or_else(|| format!("unexpected answer {:02x?}", &r[..2]))
            }
            Proto::SsRival => {
                let r = ask(dev, &[0x00, 0xaa, 0x01], 3, 300, |r| r.len() >= 3)?;
                rival_answer(&r).ok_or_else(|| format!("unexpected answer {:02x?}", &r[..3]))
            }
            Proto::Rog { report, len, quarters, at } => {
                // hidapi leaves out report id 0 on Windows: put it back so the
                // bytes sit where G-Helper documents them.
                let with_id = |r: &[u8]| if report == 0 { [&[0u8][..], r].concat() } else { r.to_vec() };
                let r = ask(dev, &[report, 0x12, 0x07], len, 500, |r| {
                    let r = with_id(r);
                    r.len() >= 3 && ((r[1] == 0x12 && r[2] == 0x07) || (r[1] == 0xff && r[2] == 0xaa))
                })?;
                let r = with_id(&r);
                if r[1] == 0xff {
                    return Err("the mouse doesn't know the battery request".into());
                }
                rog_answer(&r, quarters, at).ok_or_else(|| "short answer".into())
            }
            // These go through `recipe.rs` (see `question`), or only listen.
            Proto::Recipe(_) | Proto::Talk { .. } | Proto::Split { .. } | Proto::Announced => Err("not asked here".into()),
        }
    }

    fn matches(d: &DeviceInfo, open: &Open) -> bool {
        match *open {
            Open::Usage(page, usage) => d.usage_page() == page && d.usage() == usage,
            Open::Page(page) => d.usage_page() == page,
            Open::Iface(i) => d.interface_number() == i,
            Open::IfaceCol(i, col) => {
                d.interface_number() == i && d.path().to_string_lossy().to_ascii_lowercase().contains(col)
            }
            Open::Vendor => d.usage_page() >= 0xff00,
            Open::Named(page, usage, _) => {
                d.usage_page() == page && d.usage() == usage && fits(open, d.product_string().unwrap_or_default())
            }
            Open::Pad => {
                let xinput = d.path().to_string_lossy().to_ascii_lowercase().contains("&ig_");
                d.usage_page() == 0x0001 && matches!(d.usage(), 0x0004 | 0x0005) && !xinput && !crate::report::is_bluetooth(d)
            }
        }
    }

    /// Ask one device, whichever way it's asked.
    fn question(api: &HidApi, dev: &HidDevice, path: &CString, m: &Model, (vid, pid): (u16, u16)) -> Result<Answer, String> {
        match m.proto {
            Proto::Split { ask, hear: (page, usage) } => {
                let other = Open::Usage(page, usage);
                let other = api
                    .device_list()
                    .find(|d| d.vendor_id() == vid && d.product_id() == pid && matches(d, &other))
                    .ok_or("no collection to listen to")?
                    .path()
                    .to_owned();
                let hear = api.open_path(&other).map_err(|e| e.to_string())?;
                ask(&Pair { ask: HidWire::new(dev, path), hear: HidWire::new(&hear, &other) })
            }
            Proto::Recipe(r) => recipe::run(&HidWire::new(dev, path), r),
            Proto::Talk { ask, .. } => ask(&HidWire::new(dev, path)),
            _ => read(dev, m),
        }
    }

    /// Listens to the mice that send their level by themselves, a thread each.
    #[derive(Default)]
    pub struct Ears {
        open: Vec<Ear>,
    }

    struct Ear {
        path: CString,
        stop: Arc<AtomicBool>,
        heard: Arc<Mutex<Heard>>,
    }

    impl Drop for Ear {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Relaxed);
        }
    }

    impl Ear {
        fn new(dev: HidDevice, path: &CString, pid: u16) -> Ear {
            let ear = Ear { path: path.clone(), stop: Arc::default(), heard: Arc::default() };
            let (stop, heard) = (ear.stop.clone(), ear.heard.clone());
            std::thread::spawn(move || {
                let mut buf = [0u8; 65];
                while !stop.load(Ordering::Relaxed) {
                    match dev.read_timeout(&mut buf, 1000) {
                        Ok(n) => heard.lock().unwrap_or_else(|e| e.into_inner()).note(pid, &buf[..n], Instant::now()),
                        Err(_) => break,
                    }
                }
                stop.store(true, Ordering::Relaxed);
            });
            ear
        }
    }

    impl Ears {
        /// What was heard on this collection since it was first asked for.
        fn hear(&mut self, api: &HidApi, path: &CString, pid: u16) -> Result<Heard, String> {
            self.open.retain(|e| !e.stop.load(Ordering::Relaxed));
            if !self.open.iter().any(|e| &e.path == path) {
                let dev = api.open_path(path).map_err(|e| e.to_string())?;
                self.open.push(Ear::new(dev, path, pid));
            }
            let ear = self.open.iter().find(|e| &e.path == path).ok_or("not listening")?;
            let heard = *ear.heard.lock().unwrap_or_else(|e| e.into_inner());
            Ok(heard)
        }
    }

    /// Ask every device of the tables that's plugged in. `skip` leaves out a
    /// brand that its own app already gives.
    pub fn poll(api: &HidApi, cache: &mut Cache, skip: Option<u16>, log: &mut Vec<String>) -> Vec<Reading> {
        let mut out: Vec<Reading> = Vec::new();
        let mut present: Vec<Id> = api
            .device_list()
            .filter(|d| Some(d.vendor_id()) != skip)
            .flat_map(|d| models_for(d.vendor_id(), d.product_id()).map(|m| (m.vid, d.product_id(), m.kind)))
            .collect();
        present.sort_unstable();
        present.dedup();
        cache.rested.retain(|id, _| present.contains(id));
        for id @ (vid, pid, kind) in present {
            let Some(m) = models_for(vid, pid).find(|m| m.kind == kind) else { continue };
            // The collections to try, in the model's order; the one that
            // answered last time first.
            let mut paths: Vec<CString> = Vec::new();
            for open in m.open {
                for d in api.device_list().filter(|d| d.vendor_id() == vid && d.product_id() == pid && matches(d, open)) {
                    if !paths.iter().any(|p| p.as_c_str() == d.path()) {
                        paths.push(d.path().to_owned());
                    }
                }
            }
            if let Some(p) = cache.paths.get(&id) {
                if let Some(i) = paths.iter().position(|x| x == p) {
                    let p = paths.remove(i);
                    paths.insert(0, p);
                }
            }
            let mut name = m.name;
            let mut answer = None;
            let mut errors = Vec::new();
            let resting = cache.rested.get(&id).filter(|(at, a)| at.elapsed().as_secs() < good_for(m, *a));
            if let Some((at, a)) = resting {
                answer = *a;
                errors.push(format!("asked {} s ago, not asked again yet", at.elapsed().as_secs()));
            } else if matches!(m.proto, Proto::Announced) {
                match paths.first().ok_or("no collection to listen to".to_string()).and_then(|p| cache.ears.hear(api, p, pid)) {
                    Ok(heard) => {
                        answer = heard.answer(Instant::now());
                        name = recipe::announced_name(pid, heard.model).filter(|_| answer.is_some()).unwrap_or(name);
                        errors.push("nothing heard yet".into());
                    }
                    Err(e) => errors.push(e),
                }
            } else {
                for path in &paths {
                    let dev = match api.open_path(path) {
                        Ok(d) => d,
                        Err(e) => {
                            errors.push(e.to_string());
                            continue;
                        }
                    };
                    match question(api, &dev, path, m, (vid, pid)) {
                        Ok(a) => {
                            cache.paths.insert(id, path.clone());
                            answer = Some(a);
                            break;
                        }
                        Err(e) => errors.push(e),
                    }
                }
                if answer.is_none() {
                    cache.paths.remove(&id);
                }
                if good_for(m, answer) > 0 {
                    cache.rested.insert(id, (Instant::now(), answer));
                }
            }
            match answer {
                Some(a) => log.push(format!("{name} ({vid:04x}:{pid:04x}): {a:?}")),
                None => log.push(format!("{name} ({vid:04x}:{pid:04x}): no answer ({})", errors.join("; "))),
            }
            let key = key_for(m);
            if let Some(status) = status(m, cache, answer) {
                match out.iter_mut().find(|r| r.key == key) {
                    Some(r) => {
                        if let Some(best) = both_ways(r.status, status) {
                            r.status = best;
                            r.source = source(m);
                        }
                    }
                    None => out.push(Reading { key, kind: m.kind, name: name.to_string(), status, source: source(m), buds: None, check: None }),
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_is_sound() {
        let mut ids = std::collections::HashSet::new();
        let mut kinds = std::collections::HashMap::new();
        for m in models() {
            assert!(!m.pids.is_empty() && !m.open.is_empty(), "{}", m.name);
            assert!(BRANDS.iter().any(|b| m.name.starts_with(b.0)), "{} has no brand", m.name);
            // One icon per name, so one kind of device.
            assert_eq!(*kinds.entry(key_for(m)).or_insert(m.kind), m.kind, "{}", m.name);
            for &p in m.pids {
                assert!(ids.insert((m.vid, p, m.kind)), "{} {p:04x} twice", m.name);
                // Never a product id another provider reads.
                assert!(m.vid != crate::steelseries::VID || crate::steelseries::model_for(p).is_none(), "{}", m.name);
                assert!(m.vid != crate::razer::VID || crate::razer::model_for(p).is_none(), "{}", m.name);
                assert!(m.vid != crate::playstation::VID || crate::playstation::model_for(p).is_none(), "{}", m.name);
                assert!(m.vid != crate::logitech::VID || !crate::logitech::is_headset(p) && crate::logitech::receiver_slots(p).is_none(), "{}", m.name);
            }
        }
        assert_eq!(model_for(CORSAIR, 0x0a55).unwrap().name, "Corsair VOID ELITE Wireless");
        assert!(model_for(CORSAIR, 0x0a56).is_none()); // VOID ELITE USB: no battery
        assert_eq!(source(model_for(ASUS, 0x1a18).unwrap()), "ASUS (USB cable)");
        assert_eq!(key_for(model_for(ASUS, 0x1a18).unwrap()), key_for(model_for(ASUS, 0x1a1a).unwrap()));
        assert_eq!(source(model_for(0x36a7, 0xa880).unwrap()), "WLmouse (dongle)");
        assert_eq!(source(model_for(0x3554, 0xf517).unwrap()), "2.4 GHz (dongle)");
    }

    #[test]
    fn shared_ids_go_by_name() {
        // Apple's id, borrowed by AULA's dongle and by many others.
        assert_eq!(known(0x05ac, 0x024f, "F108Pro Dongle").unwrap().name, "AULA F108 Pro");
        assert!(known(0x05ac, 0x024f, "USB Keyboard").is_none());
        assert_eq!(known(0x3837, 0x1015, "").unwrap().name, "MCHOSE K87 V3");
        // The Omni receiver has a mouse and a keyboard, each with its icon.
        let omni: Vec<Kind> = models_for(ASUS, 0x1ace).map(|m| m.kind).collect();
        assert_eq!(omni, [Kind::Mouse, Kind::Keyboard]);
        // The G-LAB's dongle isn't asked: its keyboard stays on Bluetooth.
        assert!(model_for(0x258a, 0x0150).is_none() && model_for(0x258a, 0x019d).is_none());
    }

    #[test]
    fn sources_come_back_after_a_restart() {
        for m in models() {
            assert_eq!(known_source(source(m)), Some(source(m)));
        }
        assert_eq!(known_source("Something (dongle)"), None);
    }

    #[test]
    fn who_says_when_it_charges() {
        let key = |vid, pid| key_for(model_for(vid, pid).unwrap());
        assert!(never_says_charging(&key(0x3329, 0x4b19))); // Audeze Maxwell
        assert!(never_says_charging(&key(CORSAIR, 0x1b7f)));
        assert!(!never_says_charging(&key(CORSAIR, 0x2b42)));
        assert!(!never_says_charging(&key(ASUS, 0x1a1a)));
        assert!(!never_says_charging("bt:a1b2c3d4e5f6"));
    }

    #[test]
    fn some_headsets_are_left_alone_between_questions() {
        let on = Some(Answer::On { level: Some(50), charging: false });
        let kraken = model_for(crate::razer::VID, 0x056c).unwrap();
        assert_eq!((good_for(kraken, on), good_for(kraken, Some(Answer::Off)), good_for(kraken, None)), (300, 60, 60));
        assert_eq!(good_for(model_for(ASUS, 0x1a1a).unwrap(), on), 0);
        assert_eq!(good_for(model_for(0x36a7, 0xa880).unwrap(), on), 0);
    }

    #[test]
    fn on_the_cable_and_on_the_dongle_at_once() {
        let on = |level, charging| Status::Online { level, charging };
        assert_eq!(both_ways(Status::Offline, on(40, false)), Some(on(40, false)));
        assert_eq!(both_ways(on(40, false), Status::Offline), None);
        assert_eq!(both_ways(on(40, false), on(41, true)), Some(on(41, true)));
        assert_eq!(both_ways(on(40, true), on(41, false)), None);
        // A mouse that goes quiet on its cable keeps its level, and charges.
        let (dongle, cable) = (model_for(0x258a, 0x2022).unwrap(), model_for(0x258a, 0x2011).unwrap());
        let mut c = Cache::default();
        assert_eq!(status(cable, &mut c, None), None, "never read: nothing to show");
        assert_eq!(status(dongle, &mut c, Some(Answer::On { level: Some(75), charging: false })), Some(on(75, false)));
        assert_eq!(status(cable, &mut c, None), Some(on(75, true)));
        assert_eq!(status(dongle, &mut c, None), Some(Status::Offline));
    }

    #[test]
    fn only_questions_are_sent() {
        // Every request asks for a value: Corsair's C9 (status request) and
        // Bragi's 02 (get), HyperX's level/charging/link reads, SteelSeries'
        // battery commands and ASUS's 12 07 (read battery). No set command
        // (Bragi 01, ASUS 51, HyperX sidetone or sleep timer) is ever built.
        assert_eq!(bragi_request(&[0x02], 0x09, 0x0f), vec![0x02, 0x09, 0x02, 0x0f]);
        assert_eq!(bragi_request(&[0x00, 0x02], 0x09, 0x10), vec![0x00, 0x02, 0x09, 0x02, 0x10]);
        assert_eq!(cloud3s_request(0x06), [0x0c, 0x02, 0x03, 0x01, 0x00, 0x06]);
    }

    #[test]
    fn corsair_void() {
        assert_eq!(void_answer(&[0x64, 0, 0x80 | 72, 177, 1]), Some(Answer::On { level: Some(72), charging: false }));
        assert_eq!(void_answer(&[0x64, 0, 18, 177, 2]), Some(Answer::On { level: Some(18), charging: false }));
        assert_eq!(void_answer(&[0x64, 0, 100, 177, 5]), Some(Answer::On { level: None, charging: true }));
        assert_eq!(void_answer(&[0x64, 0, 100, 177, 4]), Some(Answer::On { level: Some(100), charging: true }));
        assert_eq!(void_answer(&[0x64, 0, 0, 51, 0]), Some(Answer::Off));
        assert_eq!(void_answer(&[0x66, 1, 2, 3, 4]), None);
    }

    #[test]
    fn corsair_bragi() {
        assert_eq!(bragi_value(&[0x01, 0x01, 0x02, 0x00, 0xe8, 0x03, 0, 0], 0x01), Some(Ok(1000)));
        assert_eq!(bragi_value(&[0x01, 0x00, 0x02, 0x05, 0, 0, 0, 0], 0x00), Some(Err(5)));
        assert_eq!(bragi_value(&[0x01, 0x00, 0x02, 0x00, 0, 0, 0, 0], 0x01), None); // other device
        assert_eq!(bragi_level(645), Some(65));
        assert_eq!(bragi_level(0), None);
        assert_eq!(bragi_level(1001), None);
        assert_eq!(bragi_from(0x08), 0x00);
        assert_eq!(bragi_from(0x09), 0x01);
    }

    #[test]
    fn hyperx() {
        let mut r = [0u8; 20];
        r[..8].copy_from_slice(&[0x06, 0xff, 0xbb, 0x02, 0, 0x0f, 0x3c, 77]);
        assert!(cloud2_reply(&r, 0x02) && !cloud2_reply(&r, 0x03));
        assert!(alpha_reply(&[0x21, 0xbb, 0x0b, 64], 0x0b));
        assert!(alpha2_reply(&[0x51, 0x02, 55, 1], 0x50, 0x02));
        assert_eq!(alpha2_answer(&[0x51, 0x02, 55, 1]), Some(Answer::On { level: Some(55), charging: true }));
        assert_eq!(alpha2_answer(&[0x51, 0x02, 200, 0]), None);
        assert!(cloud3s_reply(&[0x0c, 0x02, 0x03, 0x01, 0x00, 0x06, 80], 0x06));
        let mut f = [0u8; 20];
        f[..5].copy_from_slice(&[0x21, 0xff, 0x05, 0x0f, 0x00]); // 3840 mV
        assert_eq!(flight_answer(&f), Some(Answer::On { level: Some(flight_percent(3840)), charging: false }));
        f[3..5].copy_from_slice(&0x1010u16.to_be_bytes());
        assert_eq!(flight_answer(&f), Some(Answer::On { level: None, charging: true }));
        assert_eq!(flight_answer(&f[..10]), None);
        assert_eq!(flight_percent(4000), 100);
        assert!((1..=10).contains(&flight_percent(3600)));
        let mid = flight_percent(3800);
        assert!((20..=80).contains(&mid), "{mid}");
    }

    #[test]
    fn steelseries_mice() {
        assert_eq!(aerox_answer(&[0xd2, 0x80 | 15]), Some(Answer::On { level: Some(70), charging: true }));
        assert_eq!(aerox_answer(&[0xd2, 21]), Some(Answer::On { level: Some(100), charging: false }));
        assert_eq!(aerox_answer(&[0xd2, 0]), None);
        assert_eq!(rival_answer(&[64, 0, 1]), Some(Answer::On { level: Some(64), charging: true }));
        assert_eq!(rival_answer(&[180, 0, 0]), None);
    }

    #[test]
    fn asus_mice() {
        let mut r = [0u8; 65];
        r[..3].copy_from_slice(&[0x00, 0x12, 0x07]);
        r[5] = 85;
        assert_eq!(rog_answer(&r, false, 5), Some(Answer::On { level: Some(85), charging: false }));
        r[5] = 3;
        r[10] = 1;
        assert_eq!(rog_answer(&r, true, 5), Some(Answer::On { level: Some(75), charging: true }));
        r[5] = 0;
        r[10] = 0;
        assert_eq!(rog_answer(&r, false, 5), Some(Answer::Off)); // asleep
        r[2] = 0x08;
        assert_eq!(rog_answer(&r, false, 5), None);
    }

    #[test]
    fn levels_are_kept_while_charging_and_off_needs_a_first_answer() {
        let m = model_for(CORSAIR, 0x0a55).unwrap();
        let mut c = Cache::default();
        // Never answered: nothing to show yet.
        assert_eq!(status(m, &mut c, Some(Answer::Off)), None);
        assert_eq!(status(m, &mut c, Some(Answer::On { level: None, charging: true })), None);
        assert_eq!(status(m, &mut c, Some(Answer::On { level: Some(40), charging: false })), Some(Status::Online { level: 40, charging: false }));
        // Charging: the last level, charging.
        assert_eq!(status(m, &mut c, Some(Answer::On { level: None, charging: true })), Some(Status::Online { level: 40, charging: true }));
        assert_eq!(status(m, &mut c, None), Some(Status::Offline));
        // On its cable it charges.
        let wired = model_for(ASUS, 0x1a18).unwrap();
        assert_eq!(status(wired, &mut c, Some(Answer::On { level: Some(60), charging: false })), Some(Status::Online { level: 60, charging: true }));
    }
}
