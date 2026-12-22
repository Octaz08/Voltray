//! How the devices in `models.rs` are asked for their battery.
//!
//! Most of them take one or two fixed questions, so each protocol is written
//! down as data: a [`Recipe`] is a list of [`Ask`]s, and each one says what
//! is sent, how the answer comes back, and what the answer means. The few
//! that need a real conversation (find a feature first, put fragments back
//! together) are functions further down.
//!
//! Every question here only asks; none of them changes anything on a device.
//! The protocols were worked out by HaloBattery
//! (github.com/HeyOkay/HaloBattery, GPL-3.0), BatteryHub
//! (github.com/krisgfx9/Wireless-Device-Battery-Monitor, GPL-3.0) and its Rust
//! version (github.com/ferloom/Wireless-Device-Battery-Monitor, GPL-3.0), and
//! by the projects and people they name. The comment above each recipe says which
//! devices it reads; the frames in the tests are captures from their docs.
//!
//! All of it talks through [`Wire`], so the tests can play a device.

use crate::catalog::Answer;
use std::time::{Duration, Instant};

/// A HID collection, or a pretend one in tests. Reports are laid out as
/// hidapi gives them on Windows: what's sent and feature reports start with
/// the report id; an input report starts with its id only when it isn't 0.
pub trait Wire {
    /// Forget the input reports that came before the question.
    fn clear(&self);
    /// Send an output report.
    fn send(&self, report: &[u8]) -> Result<(), String>;
    /// The next input report, or None when `ms` milliseconds pass without one.
    fn read(&self, ms: u64) -> Result<Option<Vec<u8>>, String>;
    fn set_feature(&self, report: &[u8]) -> Result<(), String>;
    fn get_feature(&self, id: u8, len: usize) -> Result<Vec<u8>, String>;
    /// Fetch an input report instead of waiting for one.
    fn get_input(&self, id: u8, len: usize) -> Result<Vec<u8>, String>;
    fn pause(&self, ms: u64);
}

/// A device that's asked on one collection and answers on another.
#[cfg_attr(not(windows), allow(dead_code))]
pub struct Pair<A: Wire, B: Wire> {
    pub ask: A,
    pub hear: B,
}

impl<A: Wire, B: Wire> Wire for Pair<A, B> {
    fn clear(&self) {
        self.hear.clear();
    }
    fn send(&self, report: &[u8]) -> Result<(), String> {
        self.ask.send(report)
    }
    fn read(&self, ms: u64) -> Result<Option<Vec<u8>>, String> {
        self.hear.read(ms)
    }
    fn set_feature(&self, report: &[u8]) -> Result<(), String> {
        self.ask.set_feature(report)
    }
    fn get_feature(&self, id: u8, len: usize) -> Result<Vec<u8>, String> {
        self.ask.get_feature(id, len)
    }
    fn get_input(&self, id: u8, len: usize) -> Result<Vec<u8>, String> {
        self.hear.get_input(id, len)
    }
    fn pause(&self, ms: u64) {
        self.ask.pause(ms);
    }
}

/// What a report says.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hear {
    /// Not the answer (another app's, a button press): keep listening.
    Not,
    /// The dongle is still asking the device: keep listening.
    Later,
    /// The device is off, asleep or out of range.
    Off,
    /// The device is there, with nothing about its battery.
    Linked,
    Level(u8),
    Charging(bool),
    Both(u8, bool),
}

/// How a question is sent and its answer comes back.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Way {
    /// An output report, answered by an input report.
    Out,
    /// A feature report, read back from the feature report with this id.
    Feature(u8),
    /// A feature report, answered by an input report.
    FeatureIn,
    /// Nothing is sent: the feature report named by `req`'s first byte is read.
    Get,
    /// Nothing is sent: the device's own input reports are listened to.
    Hear,
}

#[derive(Debug)]
pub struct Ask {
    pub way: Way,
    /// The question, report id first. Windows pads it to the report's length.
    pub req: &'static [u8],
    /// How long to wait for the answer.
    pub ms: u64,
    pub hear: fn(&[u8]) -> Hear,
}

/// Questions asked in order, until the level and the charging state are known.
#[derive(Debug)]
pub struct Recipe {
    pub asks: &'static [Ask],
    /// The device says when it charges. When it doesn't, that's guessed from
    /// the level going up, as for Bluetooth devices.
    pub charging: bool,
    /// Seconds to leave the device alone after an answer. Some headsets drop
    /// their radio link when they're asked too often.
    pub rest: u64,
}

/// A device that needs a conversation, not just fixed questions.
pub type Talk = fn(&dyn Wire) -> Result<Answer, String>;

/// Feature reports are read again this often until the answer is there.
const STEP_MS: u64 = 50;

/// Read input reports until `hear` understands one, or `ms` pass.
fn listen<T>(w: &dyn Wire, ms: u64, mut hear: impl FnMut(&[u8]) -> Option<T>) -> Result<T, String> {
    let end = Instant::now() + Duration::from_millis(ms);
    loop {
        let left = end.saturating_duration_since(Instant::now()).as_millis() as u64;
        if left == 0 {
            return Err("no answer".into());
        }
        match w.read(left)? {
            Some(r) => {
                if let Some(v) = hear(&r) {
                    return Ok(v);
                }
            }
            None => return Err("no answer".into()),
        }
    }
}

/// Send an output report and wait for its answer.
fn ask_out<T>(w: &dyn Wire, req: &[u8], ms: u64, hear: impl FnMut(&[u8]) -> Option<T>) -> Result<T, String> {
    w.clear();
    w.send(req)?;
    listen(w, ms, hear)
}

/// The question itself, read back before the device has answered it.
/// `skip` is 1 for input reports, which come without report id 0.
fn is_echo(r: &[u8], req: &[u8], skip: usize) -> bool {
    let req = &req[skip.min(req.len())..];
    r.len() >= req.len() && r.starts_with(req) && r[req.len()..].iter().all(|b| *b == 0)
}

impl Ask {
    /// The length of the feature report to read back.
    fn len(&self) -> usize {
        self.req.len().max(2)
    }

    fn run(&self, w: &dyn Wire) -> Result<Hear, String> {
        let input = |r: &[u8]| {
            let echo = !self.req.is_empty() && is_echo(r, self.req, usize::from(self.req[0] == 0));
            Some((self.hear)(r)).filter(|h| !echo && !matches!(h, Hear::Not | Hear::Later))
        };
        match self.way {
            Way::Out => ask_out(w, self.req, self.ms, input),
            Way::FeatureIn => {
                w.clear();
                w.set_feature(self.req)?;
                listen(w, self.ms, input)
            }
            Way::Feature(id) => {
                w.set_feature(self.req)?;
                let mut waking = false;
                let mut error = "no answer".to_string();
                for _ in 0..(self.ms / STEP_MS).max(1) {
                    w.pause(STEP_MS);
                    let r = match w.get_feature(id, self.len()) {
                        Ok(r) if !is_echo(&r, self.req, 0) => r,
                        Ok(_) => continue,
                        Err(e) => {
                            error = e;
                            continue;
                        }
                    };
                    match (self.hear)(&r) {
                        Hear::Not => {}
                        Hear::Later => waking = true,
                        h => return Ok(h),
                    }
                }
                // The dongle answered all along: it's the device that didn't.
                if waking { Ok(Hear::Off) } else { Err(error) }
            }
            Way::Hear => {
                w.clear();
                listen(w, self.ms, input)
            }
            Way::Get => match (self.hear)(&w.get_feature(self.req[0], self.len())?) {
                Hear::Not | Hear::Later => Err("unexpected answer".into()),
                h => Ok(h),
            },
        }
    }
}

/// The answer once every question has been asked. No device runs at 0 %: that
/// is what a dongle says of a device it can't reach.
pub fn finish(level: Option<u8>, charging: bool) -> Answer {
    match level.filter(|l| *l > 0) {
        None if !charging => Answer::Off,
        level => Answer::On { level, charging },
    }
}

/// Ask everything a recipe asks. Err when nothing answered at all.
pub fn run(w: &dyn Wire, recipe: &Recipe) -> Result<Answer, String> {
    let (mut level, mut charging) = (None, None);
    let mut heard = false;
    let mut errors: Vec<String> = Vec::new();
    for a in recipe.asks {
        if level.is_some() && (charging.is_some() || !recipe.charging) {
            break;
        }
        match a.run(w) {
            Ok(h) => {
                heard = true;
                match h {
                    Hear::Off => return Ok(Answer::Off),
                    Hear::Level(l) => level = level.or(Some(l)),
                    Hear::Charging(c) => charging = charging.or(Some(c)),
                    Hear::Both(l, c) => (level, charging) = (level.or(Some(l)), charging.or(Some(c))),
                    Hear::Linked | Hear::Not | Hear::Later => {}
                }
            }
            Err(e) if errors.contains(&e) => {}
            Err(e) => errors.push(e),
        }
    }
    if !heard {
        return Err(errors.join(", "));
    }
    Ok(finish(level, charging.unwrap_or(false)))
}

// ------------------------------------------------------------- small helpers

/// A level and a charging flag, when the level can be one.
fn both(level: u8, charging: bool) -> Hear {
    if level <= 100 { Hear::Both(level, charging) } else { Hear::Not }
}

fn level(level: u8) -> Hear {
    if level <= 100 { Hear::Level(level) } else { Hear::Not }
}

fn linked(yes: bool) -> Hear {
    if yes { Hear::Linked } else { Hear::Off }
}

/// Does `r` start like this, with at least `len` bytes?
fn like(r: &[u8], head: &[u8], len: usize) -> bool {
    r.len() >= len && r.starts_with(head)
}

/// `head`, then zeros up to N bytes.
const fn padded<const N: usize>(head: &[u8]) -> [u8; N] {
    let mut out = [0u8; N];
    let mut i = 0;
    while i < head.len() {
        out[i] = head[i];
        i += 1;
    }
    out
}

const fn asks(asks: &'static [Ask]) -> Recipe {
    Recipe { asks, charging: true, rest: 0 }
}

/// For a device that never says it charges.
const fn level_only(asks: &'static [Ask]) -> Recipe {
    Recipe { asks, charging: false, rest: 0 }
}

/// For a headset that must not be asked at every poll.
const fn asks_every(rest: u64, asks: &'static [Ask]) -> Recipe {
    Recipe { asks, charging: true, rest }
}

const fn out(req: &'static [u8], ms: u64, hear: fn(&[u8]) -> Hear) -> Ask {
    Ask { way: Way::Out, req, ms, hear }
}

const fn feature(req: &'static [u8], ms: u64, hear: fn(&[u8]) -> Hear) -> Ask {
    Ask { way: Way::Feature(req[0]), req, ms, hear }
}

const fn get(req: &'static [u8], hear: fn(&[u8]) -> Hear) -> Ask {
    Ask { way: Way::Get, req, ms: 0, hear }
}

// -------------------------------------------------------------------- CompX

/// The receiver most small brands buy (ATK, VXE, VGN, Pulsar, LAMZU's older
/// mice, Redragon, Kysona…): 17-byte reports numbered 08 on FF02:0002, whose
/// bytes add up to 0x55. `03` is the link, `04` the battery.
const fn compx(cmd: u8) -> [u8; 17] {
    let mut r = [0u8; 17];
    r[0] = 0x08;
    r[1] = cmd;
    r[16] = 0x55u8.wrapping_sub(0x08).wrapping_sub(cmd);
    r
}

fn compx_ok(r: &[u8], cmd: u8) -> bool {
    r.len() >= 17 && r[0] == 0x08 && r[1] == cmd && r[..17].iter().fold(0u8, |a, b| a.wrapping_add(*b)) == 0x55
}

fn compx_link(r: &[u8]) -> Hear {
    if compx_ok(r, 0x03) && r[6] <= 1 { linked(r[6] == 1) } else { Hear::Not }
}

fn compx_power(r: &[u8]) -> Hear {
    if compx_ok(r, 0x04) && r[7] <= 1 { both(r[6], r[7] == 1) } else { Hear::Not }
}

/// The MAD R and ME5 Pro read their battery's voltage, which the charger pushes
/// up at once: while they charge, only a finished charge is a real level.
fn compx_power_high(r: &[u8]) -> Hear {
    match compx_power(r) {
        Hear::Both(l, true) if l < 100 => Hear::Charging(true),
        h => h,
    }
}

const COMPX_LINK: Ask = out(&compx(0x03), 300, compx_link);
pub static COMPX: Recipe = asks(&[COMPX_LINK, out(&compx(0x04), 300, compx_power)]);
pub static COMPX_HIGH: Recipe = asks(&[COMPX_LINK, out(&compx(0x04), 300, compx_power_high)]);

/// MCHOSE's K87, G98 Pro and G75 Pro, AULA's F87 and F99 Pro: 20-byte reports
/// numbered 13, the last byte adding up the others. The high half of the byte
/// after the level says it charges, the low half that it's full.
const KEYBOARD_BATTERY: [u8; 20] = {
    let mut r = padded::<20>(&[0x13, 0x4a, 0x01]);
    r[19] = 0x5e;
    r
};

fn keyboard_power(r: &[u8]) -> Hear {
    let sum = |r: &[u8]| r[..19].iter().fold(0u8, |a, b| a.wrapping_add(*b));
    if like(r, &[0x13, 0x4a, 0x01], 20) && sum(r) == r[19] { both(r[5], r[6] >> 4 != 0) } else { Hear::Not }
}

pub static MCHOSE_KEYBOARD: Recipe = asks(&[out(&KEYBOARD_BATTERY, 400, keyboard_power)]);
/// 3554:FA09 comes with either kind of keyboard; Windows refuses the report
/// number the receiver doesn't have.
pub static COMPX_KEYBOARD: Recipe =
    asks(&[out(&compx(0x04), 300, compx_power), out(&KEYBOARD_BATTERY, 400, keyboard_power)]);

// ------------------------------------------------------------ battery page 83

/// A 65-byte feature report on FFFF:0000 asking for "00 83", then read back
/// until the mouse has answered: LAMZU, WLmouse, Glorious, Hitscan, G-Wolves,
/// Attack Shark R series, MCHOSE A5. After the report id comes A1 once it's
/// there, A0 or A2 while the mouse wakes up, A4 when it sleeps.
fn page83(r: &[u8]) -> Hear {
    // Other apps write to the same report: only the answer to this question counts.
    let [state @ 0xa0..=0xaf, _, _, _, 0x00, 0x83, charging, percent, ..] = *without_id(r) else { return Hear::Not };
    match state {
        // Some models give the two bytes the other way round: a charging
        // flag this high is a level, so it isn't trusted.
        0xa1 if charging > 3 => Hear::Not,
        0xa1 => both(percent, charging != 0),
        0xa0 | 0xa2 | 0xa3 => Hear::Later,
        _ => Hear::Off,
    }
}

/// A feature report without its report id 0.
fn without_id(r: &[u8]) -> &[u8] {
    r.strip_prefix(&[0]).unwrap_or(r)
}

pub static PAGE83: Recipe = asks(&[feature(&padded::<65>(&[0, 0, 0, 0x02, 0x02, 0x00, 0x83]), 750, page83)]);
/// The same, asked to the mouse itself on its cable (CRDRAKO, LunaFury).
pub static PAGE83_SELF: Recipe = asks(&[feature(&padded::<65>(&[0, 0, 0, 0x00, 0x02, 0x00, 0x83]), 750, page83)]);

/// G-Wolves' older mice: `02 8F`, then 01 through the receiver, 00 on the cable.
fn gwolves(r: &[u8]) -> Hear {
    match *without_id(r) {
        [0xa1, 0x02, 0x8f, _, charging, percent, ..] => both(percent, charging != 0),
        [0xa0 | 0xa2 | 0xa3, 0x02, 0x8f, ..] => Hear::Later,
        [0xa4..=0xaf, 0x02, 0x8f, ..] => Hear::Off,
        _ => Hear::Not,
    }
}

pub static GWOLVES: Recipe = asks(&[feature(&padded::<65>(&[0, 0, 0x02, 0x8f, 0x01]), 750, gwolves)]);
pub static GWOLVES_CABLE: Recipe = asks(&[feature(&padded::<65>(&[0, 0, 0x02, 0x8f, 0x00]), 750, gwolves)]);

/// WLmouse Beast X 4K: report 04, command 1A, on FF1C:0092.
pub static WLMOUSE_4K: Recipe = asks(&[out(&padded::<64>(&[0x04, 0, 0, 0x1a]), 400, |r| {
    // Level 0 is the question itself, read back.
    if r.len() >= 10 && r[0] == 0x04 && r[3] == 0x1a && r[8] > 0 { both(r[8], r[9] != 0) } else { Hear::Not }
})]);

// ---------------------------------------------------------------------- mice

/// Ninjutso Sora V3 and Ten: feature report 06, value at byte 8.
fn ninjutso_level(r: &[u8]) -> Hear {
    if like(r, &[0x06, 0x12], 9) { level(r[8]) } else { Hear::Not }
}
fn ninjutso_charging(r: &[u8]) -> Hear {
    if like(r, &[0x06, 0x11], 9) { Hear::Charging(r[8] != 0) } else { Hear::Not }
}
const NINJUTSO_LEVEL: Ask = feature(&padded::<16>(&[0x06, 0x12, 0, 0, 0x01]), 200, ninjutso_level);
const NINJUTSO_CHARGING: Ask = feature(&padded::<16>(&[0x06, 0x11, 0, 0, 0x01]), 200, ninjutso_charging);
pub static NINJUTSO: Recipe = asks(&[NINJUTSO_LEVEL, NINJUTSO_CHARGING]);
pub static NINJUTSO_TEN: Recipe = asks(&[
    feature(&padded::<16>(&[0x06, 0x13, 0, 0, 0x01]), 200, |r| {
        if like(r, &[0x06, 0x13], 9) { linked(r[8] == 1) } else { Hear::Not }
    }),
    NINJUTSO_LEVEL,
    NINJUTSO_CHARGING,
]);

/// Ninjutso Sora V2 and Sprime PM1: one status report with everything.
pub static NINJUTSO_V2: Recipe = asks(&[feature(&padded::<32>(&[0x05, 0x15, 0, 0, 0x01]), 200, |r| {
    match like(r, &[0x05, 0x15], 13) {
        true if r[12] == 0 && r[10] == 0 => Hear::Off,
        true => both(r[9], r[10] != 0),
        false => Hear::Not,
    }
})]);

/// NZXT Lift Elite.
pub static NZXT: Recipe = asks(&[out(&padded::<64>(&[0x4e, 0x02, 0x81, 0x00, 0xb0]), 500, |r| {
    if like(r, &[0x4e, 0x02, 0x97], 23) { both(r[17], r[22] & 1 != 0) } else { Hear::Not }
})]);

/// Lenovo Legion M410; its cable takes another flag and sum.
fn legion(r: &[u8]) -> Hear {
    match r.len() >= 10 && r[0] == 0x04 && r[3] == 0x1a {
        true if r[7] >= 0xfe => Hear::Off,
        true => both(r[8], r[9] == 1),
        false => Hear::Not,
    }
}
pub static LEGION: Recipe = asks(&[out(&padded::<64>(&[0x04, 0x32, 0x00, 0x1a, 0x18]), 500, legion)]);
pub static LEGION_CABLE: Recipe = asks(&[out(&padded::<64>(&[0x04, 0x52, 0x00, 0x1a, 0x38]), 500, legion)]);

/// VAXEE and Pulsar eS: `A5 0B` is the level in steps of 5 %, `A5 10` whether
/// it charges. The value comes after a length, which some receivers repeat.
fn vaxee(r: &[u8], cmd: u8) -> Option<u8> {
    if !like(r, &[0x0e, 0xa5, cmd], 7) {
        return None;
    }
    if r[3..5] == [0x03, 0x01] { Some(r[6]) } else { Some(r[5]) }
}
pub static VAXEE: Recipe = asks(&[
    feature(&padded::<64>(&[0x0e, 0xa5, 0x0b, 0x01, 0x01]), 400, |r| {
        vaxee(r, 0x0b).map_or(Hear::Not, |v| if v <= 20 { Hear::Level(v * 5) } else { Hear::Not })
    }),
    feature(&padded::<64>(&[0x0e, 0xa5, 0x10, 0x01, 0x01]), 200, |r| {
        vaxee(r, 0x10).map_or(Hear::Not, |v| Hear::Charging(v != 0))
    }),
]);

/// Cooler Master MM712 and MM731.
pub static COOLER_MASTER: Recipe = asks(&[out(&[0x00, 0x46, 0x81, 0x00], 500, |r| {
    if like(r, &[0x47, 0x81], 13) { both(r[10], r[11] != 0) } else { Hear::Not }
})]);

/// ROCCAT Kone Pro Air: newer firmware moved the level to byte 10.
pub static KONE_AIR: Recipe = asks(&[out(&[0x00, 0x90, 0x0a], 500, |r| {
    if !like(r, &[0x90, 0x0a, 0x04], 7) {
        return Hear::Not;
    }
    let level = r.get(10).copied().filter(|l| (1..=100).contains(l)).unwrap_or(r[5]);
    both(level, r[6] == 1)
})]);

/// AJAZZ AJ159 and its cousins (AM Infinity, HP Professor 1): `F7` wakes the
/// status, feature report 05 holds it. No charging flag.
pub static AJ_SERIES: Recipe = level_only(&[Ask {
    way: Way::Feature(0x05),
    req: &padded::<65>(&[0x00, 0xf7]),
    ms: 300,
    hear: |r| if like(r, &[0x05, 0x00, 0x00], 4) && r[3] > 0 { level(r[3]) } else { Hear::Not },
}]);

/// Keychron's 8K receivers: byte 20 is the level, its top bit charging. Some
/// take the question as a feature report, the others as an output report.
fn keychron(r: &[u8]) -> Hear {
    if like(r, &[0xb4, 0x06], 21) && r[20] & 0x7f > 0 { both(r[20] & 0x7f, r[20] & 0x80 != 0) } else { Hear::Not }
}
const KEYCHRON_BATTERY: [u8; 64] = padded::<64>(&[0xb3, 0x06]);
pub static KEYCHRON_8K: Recipe =
    asks(&[Ask { way: Way::FeatureIn, req: &KEYCHRON_BATTERY, ms: 600, hear: keychron }, out(&KEYCHRON_BATTERY, 600, keychron)]);
/// VGN's Turbo mice: the same, but they never set that bit.
pub static VGN_TURBO: Recipe = level_only(&[out(&KEYCHRON_BATTERY, 600, |r| {
    if like(r, &[0xb4, 0x06], 21) && r[20] > 0 { level(r[20]) } else { Hear::Not }
})]);

/// FNATIC BOLT: level only.
pub static FNATIC_BOLT: Recipe = level_only(&[out(&[0x00, 0x0c], 500, |r| {
    if like(r, &[0x0c], 2) { level(r[1]) } else { Hear::Not }
})]);

/// Keychron Link, the 1K receiver, for its mice: the answer names the mouse
/// (3434:D0xx). A keyboard on the same receiver isn't read this way.
pub static KEYCHRON_LINK: Recipe = asks(&[feature(&padded::<21>(&[0x51, 0x06]), 250, |r| {
    match like(r, &[0x51, 0x06], 13) {
        true if r[2] != 0x01 || r[4..6] != [0x34, 0x34] || r[7] != 0xd0 => Hear::Not,
        true => both(r[11], r[12] == 1),
        false => Hear::Not,
    }
})]);

/// HyperX mice made for NGENUITY 5 (Pulsefire Haste 2, Saga Pro).
pub static HYPERX_MOUSE: Recipe = asks(&[
    out(&padded::<64>(&[0x52, 0x01]), 300, |r| if like(r, &[0x53, 0x01], 3) { linked(r[2] != 0) } else { Hear::Not }),
    out(&padded::<64>(&[0x50, 0x02]), 500, |r| {
        if like(r, &[0x51, 0x02], 4) { both(r[2], matches!(r[3], 1 | 2)) } else { Hear::Not }
    }),
]);

/// HyperX Pulsefire Haste Wireless; the Dart answers with `00 00 03` first.
fn hyperx_haste(r: &[u8]) -> Hear {
    if like(r, &[0x51], 6) && (1..=100).contains(&r[4]) { Hear::Both(r[4], matches!(r[5], 1 | 2)) } else { Hear::Not }
}
pub static HYPERX_HASTE: Recipe = asks(&[out(&[0x00, 0x51], 500, hyperx_haste)]);
pub static HYPERX_DART: Recipe = asks(&[out(&[0x00, 0x51], 800, |r| {
    if like(r, &[0x51, 0x00, 0x00, 0x03], 6) { hyperx_haste(r) } else { Hear::Not }
})]);

// ------------------------------------------------------------------ headsets

/// HyperX Cloud II Core, Cloud III: `89` level, `8A` charging. The level is
/// only filled in once one of the two bytes before it is. Some of their dongles
/// only take the question as a feature report.
fn cloud3_level(r: &[u8]) -> Hear {
    match r.len() >= 5 && r[0] == 0x66 && matches!(r[1], 0x89 | 0x0d) {
        true if r[2] != 0 || r[3] != 0 => level(r[4]),
        _ => Hear::Not,
    }
}
fn cloud3_charging(r: &[u8]) -> Hear {
    match r.len() >= 3 && r[0] == 0x66 && matches!(r[1], 0x8a | 0x0c) {
        true if r[2] <= 2 => Hear::Charging(r[2] != 0),
        _ => Hear::Not,
    }
}
const CLOUD3_LEVEL: [u8; 62] = padded::<62>(&[0x66, 0x89]);
const CLOUD3_CHARGING: [u8; 62] = padded::<62>(&[0x66, 0x8a]);
pub static HYPERX_CLOUD3: Recipe = asks(&[
    out(&CLOUD3_LEVEL, 1000, cloud3_level),
    out(&CLOUD3_CHARGING, 600, cloud3_charging),
    Ask { way: Way::FeatureIn, req: &CLOUD3_LEVEL, ms: 1000, hear: cloud3_level },
    Ask { way: Way::FeatureIn, req: &CLOUD3_CHARGING, ms: 600, hear: cloud3_charging },
]);

/// HyperX Cloud II Wireless with Kingston's id, Cloud Flight S.
const fn kingston(cmd: u8) -> [u8; 62] {
    padded::<62>(&[0x06, 0x00, 0x02, 0x00, 0x9a, 0x00, 0x00, 0x68, 0x4a, 0x8e, 0x0a, 0x00, 0x00, 0x00, 0xbb, cmd])
}
fn kingston_reply(r: &[u8], cmd: u8) -> bool {
    r.len() >= 8 && r[0] == 0x0b && r[2] == 0xbb && r[3] == cmd
}
pub static HYPERX_KINGSTON: Recipe = asks(&[
    out(&kingston(0x02), 1000, |r| if kingston_reply(r, 0x02) { level(r[7]) } else { Hear::Not }),
    // 1 is charging, 2 full and still on the cable.
    out(&kingston(0x03), 600, |r| {
        if kingston_reply(r, 0x03) { Hear::Charging(matches!(r[4], 1 | 2)) } else { Hear::Not }
    }),
]);

/// HyperX Cloud Stinger 2 Wireless: the Cloud II's questions, but it drops its
/// link when they come in bursts.
fn stinger(r: &[u8], cmd: u8) -> bool {
    like(r, &[0x06, 0xff, 0xbb, cmd], 8)
}
pub static HYPERX_STINGER2: Recipe = asks_every(60, &[
    out(&padded::<52>(&[0x06, 0xff, 0xbb, 0x01]), 1000, |r| if stinger(r, 0x01) { linked(r[4] == 1) } else { Hear::Not }),
    out(&padded::<52>(&[0x06, 0xff, 0xbb, 0x02]), 1000, |r| if stinger(r, 0x02) { level(r[7]) } else { Hear::Not }),
    out(&padded::<52>(&[0x06, 0xff, 0xbb, 0x03]), 600, |r| {
        if stinger(r, 0x03) { Hear::Charging(matches!(r[4], 1 | 2)) } else { Hear::Not }
    }),
]);

/// Logitech G325 LIGHTSPEED: its own fixed frame.
pub static G325: Recipe =
    asks(&[out(&padded::<64>(&[0x50, 0x23, 0x0b, 0x00, 0x03, 0x1a, 0x00, 0x03, 0x00, 0x07, 0x0a]), 1500, |r| {
        match like(r, &[0x50, 0x23, 0x0b], 14) && r[5] == 0x10 {
            true if r[12] > 0 => both(r[12], r[13] == 2),
            _ => Hear::Not,
        }
    })]);

/// ASTRO A50 X and A50 Gen 5, asked through their base station.
pub static ASTRO_A50: Recipe = asks(&[out(&padded::<64>(&[0x02, 0x0c, 0x03, 0x00, 0x06, 0x0c]), 600, |r| {
    if like(r, &[0x02, 0x0c], 9) && r[4] == 0x06 { both(r[6], r[8] != 0) } else { Hear::Not }
})]);

/// JBL Quantum 520 to 950: the level and, in its top bit, charging.
pub static JBL_QUANTUM: Recipe = asks(&[Ask {
    way: Way::FeatureIn,
    req: &[0x88, 0x00, 0xdd, 0x01, 0x00, 0x01, 0x00, 0x02, 0x00, 0x0d, 0x00],
    ms: 600,
    hear: |r| {
        if like(r, &[0x86, 0x00, 0xdd, 0x01, 0x00, 0x01], 16) && r[10] & 0x80 == 0 && r[11..13] == [0x0d, 0x00] {
            both(r[15] & 0x7f, r[15] & 0x80 != 0)
        } else {
            Hear::Not
        }
    },
}]);

/// Older JBL Quantum headsets keep both in feature reports: 68 is the link,
/// 49 the level. They don't say whether they charge.
pub static JBL_OLD: Recipe = level_only(&[
    get(&[0x68, 0x00], |r| if like(r, &[0x68], 2) && r[1] <= 1 { linked(r[1] == 1) } else { Hear::Not }),
    get(&[0x49, 0x00], |r| if like(r, &[0x49], 2) { level(r[1]) } else { Hear::Not }),
]);

/// ASUS ROG Pelta and Delta II: `12 07` level, `12 08` charging. A sleeping
/// headset answers FF AA.
fn pelta(r: &[u8], cmd: u8) -> Hear {
    match r.len() >= 8 && r[0] == 0xcc {
        true if r[1..3] == [0xff, 0xaa] || (r[1] == 0x12 && r[5..7] == [0xff, 0xaa]) => Hear::Off,
        true if r[1..5] == [0x12, cmd, 0x00, 0x00] => Hear::Linked,
        _ => Hear::Not,
    }
}
pub static ROG_PELTA: Recipe = asks(&[
    out(&padded::<64>(&[0xcc, 0x12, 0x07]), 1200, |r| match pelta(r, 0x07) {
        Hear::Linked => level(r[6]),
        h => h,
    }),
    out(&padded::<64>(&[0xcc, 0x12, 0x08]), 600, |r| match pelta(r, 0x08) {
        Hear::Linked => Hear::Charging(r[5] == 1),
        h => h,
    }),
]);

/// ASUS ROG Delta S Wireless: the same question with no report id.
pub static ROG_DELTA_S: Recipe = asks(&[out(&[0x00, 0x12, 0x07], 1000, |r| {
    match r.len() >= 6 {
        true if r[..2] == [0xff, 0xaa] => Hear::Off,
        true if r[..2] == [0x12, 0x07] => level(r[5]),
        _ => Hear::Not,
    }
})]);

/// Razer headsets on MediaTek's chip (Kraken V4, BlackShark V2 HyperSpeed):
/// `21` level, `2A` charging, on FF14:0001. `to` is 80 for the headset behind
/// the receiver, 00 for the headset on its cable.
const fn razer_mtk(seq: u8, to: u8, cmd: u8) -> [u8; 64] {
    let mut r = padded::<64>(&[0x02, 0x00, 0x60 | seq, 0, 0, 0, 0x04, 0, 0, to, cmd]);
    r[62] = xor(&r, 0, 62);
    r
}
const fn xor(r: &[u8], from: usize, to: usize) -> u8 {
    let (mut x, mut i) = (0, from);
    while i < to {
        x ^= r[i];
        i += 1;
    }
    x
}
fn razer_mtk_value(r: &[u8], cmd: u8) -> Option<u8> {
    // Checked with or without the report id in the sum.
    let sum = r.len() >= 63 && matches!(xor(r, 1, 62) ^ r[62], 0x00 | 0x02);
    (sum && r[0] == 0x02 && r[10] == cmd && r[12] >= 1).then(|| r[13])
}
fn razer_mtk_level(r: &[u8]) -> Hear {
    razer_mtk_value(r, 0x21).map_or(Hear::Not, level)
}
fn razer_mtk_charging(r: &[u8]) -> Hear {
    razer_mtk_value(r, 0x2a).map_or(Hear::Not, |v| Hear::Charging(v != 0))
}
pub static RAZER_MTK: Recipe = asks_every(300, &[
    out(&razer_mtk(1, 0x80, 0x21), 650, razer_mtk_level),
    out(&razer_mtk(2, 0x80, 0x2a), 650, razer_mtk_charging),
]);
pub static RAZER_MTK_CABLE: Recipe = asks_every(300, &[
    out(&razer_mtk(1, 0x00, 0x21), 650, razer_mtk_level),
    out(&razer_mtk(2, 0x00, 0x2a), 650, razer_mtk_charging),
]);

/// Razer BlackShark V3 X HyperSpeed: feature report 07, `80` level, `84`
/// charging, value at byte 10.
const fn blackshark(tx: u8, cmd: u8) -> [u8; 64] {
    let mut r = padded::<64>(&[0x07, 0x00, tx, 0, 0, 0, 0x02, 0x07, cmd]);
    r[62] = xor(&r, 3, 61);
    r
}
fn blackshark_value(r: &[u8], tx: u8, cmd: u8) -> Option<u8> {
    let ours = r.len() >= 63 && r[0] == 0x07 && r[2] == tx && r[7..9] == [0x07, cmd] && r[6] >= 2;
    (ours && matches!(r[1], 1 | 2)).then(|| r[10])
}
pub static BLACKSHARK_V3X: Recipe = asks_every(300, &[
    feature(&blackshark(0x41, 0x80), 250, |r| blackshark_value(r, 0x41, 0x80).map_or(Hear::Not, level)),
    feature(&blackshark(0x42, 0x84), 250, |r| {
        blackshark_value(r, 0x42, 0x84).map_or(Hear::Not, |v| Hear::Charging(v == 1))
    }),
]);

/// Sony INZONE H5: a question to the receiver, with a running number (07) that
/// the answer repeats and a sum of its own.
const INZONE_H5_ASK: [u8; 64] = {
    let mut r = padded::<64>(&[0x02, 0x0c, 0x01, 0x00, 0xfc, 0x08, 0x96, 0xc3, 0x41, 0x04, 0x01, 0x07, 0x00]);
    let (mut sum, mut i) = (0u8, 6);
    while i < 13 {
        sum = sum.wrapping_add(r[i]);
        i += 1;
    }
    r[13] = sum;
    r
};
fn inzone_h5(r: &[u8]) -> Hear {
    if !like(r, &[0x02], 16) || r[2..4] != [0x04, 0xff] || r[5..8] != [0x00, 0x96, 0xc3] || r[8] >> 4 != 1 {
        return Hear::Not;
    }
    let n = r[1] as usize;
    if !(14..r.len() - 1).contains(&n) || r[5..=n].iter().fold(0u8, |a, b| a.wrapping_add(*b)) != r[n + 1] {
        return Hear::Not;
    }
    match r[9] == 0x04 && matches!(r[10], 0x10 | 0xa0) && r[11..13] == [0x07, 0x00] {
        true if r[14] == 0xff => Hear::Off,
        true => both(r[14], r[13] != 0),
        false => Hear::Not,
    }
}
pub static INZONE_H5: Recipe = asks(&[out(&INZONE_H5_ASK, 1500, inzone_h5)]);

/// Sony INZONE H9 II: another question on the same channel.
pub static INZONE_H9_II: Recipe = asks(&[out(
    &padded::<64>(&[0x02, 0x0c, 0x01, 0x00, 0xfc, 0x08, 0x96, 0xc3, 0x41, 0x06, 0x01, 0x01, 0x00, 0xa2]),
    1000,
    |r| if like(r, &[0x02], 64) && r[9] == 0x06 && r[14] <= 1 { both(r[15], r[14] == 1) } else { Hear::Not },
)]);

// ----------------------------------------------------------------- keyboards

/// Alienware Pro Wireless Gaming Keyboard.
pub static ALIENWARE: Recipe = asks(&[Ask {
    way: Way::FeatureIn,
    req: &padded::<65>(&[0x00, 0x0e, 0xa1]),
    ms: 1000,
    hear: |r| {
        let r = if r.first() == Some(&0) { &r[1..] } else { r };
        if like(r, &[0x0e, 0xa1], 4) && r[2] > 0 { both(r[2], r[3] == 4) } else { Hear::Not }
    },
}]);

/// URX Core75: level only.
pub static URX: Recipe = level_only(&[out(&[0x00, 0x08, 0x00, 0x07], 500, |r| {
    if like(r, &[0x08, 0x00, 0x07], 32) { level(r[3]) } else { Hear::Not }
})]);

/// Keychron's keyboards, through its receivers or on the cable. The receiver
/// itself lists what's paired with it (`B2`); the keyboard is then asked with `A4`
/// (`A7 31` on the Q6 Ultra). Keychron's own firmware doesn't answer that, only
/// the one with KC_GET_BATTERY added (github.com/ldkv/qmk_firmware), so a silent
/// keyboard is asked again a minute later, not at every poll.
fn keychron_paired(r: &[u8], ours: fn(u16) -> bool) -> Hear {
    if !like(r, &[0xb2], 7) {
        return Hear::Not;
    }
    // Maker, product, then 1 when it's connected.
    let there = r[2..].chunks_exact(5).take(r[1].min(5) as usize).any(|s| le16(s, 0) == 0x3434 && ours(le16(s, 2)) && s[4] == 1);
    linked(there)
}
/// The level, its voltage, then 0 on battery, 1 charging or 2 full.
fn keychron_keyboard(r: &[u8]) -> Hear {
    if like(r, &[0xa4], 5) && r[4] <= 2 { both(r[1], r[4] != 0) } else { Hear::Not }
}
fn keychron_ultra(r: &[u8]) -> Hear {
    if like(r, &[0xa7, 0x31], 4) && r[2] > 0 && r[3] <= 1 { both(r[2], r[3] == 1) } else { Hear::Not }
}
const KEYCHRON_PAIRED: [u8; 33] = padded::<33>(&[0x00, 0xb2]);
const KEYCHRON_A4: Ask = out(&padded::<33>(&[0x00, 0xa4]), 400, keychron_keyboard);
const KEYCHRON_A7: Ask = out(&padded::<33>(&[0x00, 0xa7, 0x31]), 400, keychron_ultra);
/// The first question is lost while the link wakes up. A mouse (D0xx) isn't a keyboard.
pub static KEYCHRON_KEYBOARD: Recipe =
    asks_every(60, &[out(&KEYCHRON_PAIRED, 300, |r| keychron_paired(r, |pid| pid >> 8 != 0xd0)), KEYCHRON_A4, KEYCHRON_A4]);
pub static KEYCHRON_KEYBOARD_CABLE: Recipe = asks_every(60, &[KEYCHRON_A4]);
pub static KEYCHRON_ULTRA: Recipe =
    asks_every(60, &[out(&KEYCHRON_PAIRED, 300, |r| keychron_paired(r, |pid| pid == 0x1260)), KEYCHRON_A7]);
pub static KEYCHRON_ULTRA_CABLE: Recipe = asks_every(60, &[KEYCHRON_A7]);

/// SONiX keyboard dongles, whoever sells the keyboard (AJAZZ, EPOMAKER, NuPhy,
/// Royal Kludge, Lofree, MSI, WEIKAV…) and AULA's F108 Pro: `20 01`, the level
/// alone. The first question often only wakes the link.
const SONIX_BATTERY: [u8; 33] = {
    let mut r = padded::<33>(&[0x00, 0x20, 0x01]);
    r[32] = 0x21;
    r
};
const SONIX_ASK: Ask = out(&SONIX_BATTERY, 500, |r| if like(r, &[0x20, 0x01, 0x00], 4) { level(r[3]) } else { Hear::Not });
pub static SONIX: Recipe = level_only(&[SONIX_ASK, SONIX_ASK]);

/// SONiX keyboards on HFD's firmware (AULA F87 Pro V2C and MINI60HE MAX, GANSS
/// GS3075T, WEIKAV NUT75): the first piece of the keyboard's description, with
/// the level at 25. It charges at 1 (full) and 2.
fn hfd(r: &[u8]) -> Hear {
    let r = without_id(r);
    if like(r, &[0x55, 0x10], 27) && r[25] > 0 { both(r[25], r[26] != 0) } else { Hear::Not }
}
pub static AULA_HFD: Recipe = asks(&[out(&padded::<33>(&[0x00, 0xaa, 0x10]), 500, hfd)]);
pub static AULA_HFD_CABLE: Recipe =
    asks(&[out(&padded::<65>(&[0x00, 0xaa, 0x10, 0x38, 0, 0, 0, 0x01]), 500, hfd)]);
pub static SONIX_HFD: Recipe = asks(&[out(&padded::<33>(&[0x00, 0xaa, 0x10, 0x18]), 500, hfd)]);
pub static WEIKAV_NUT75: Recipe = asks(&[out(&padded::<33>(&[0x00, 0xaa, 0x10, 0x18]), 500, |r| match hfd(r) {
    // Only 1 is known to mean charging on this one.
    Hear::Both(l, _) => Hear::Both(l, without_id(r)[26] == 1),
    h => h,
})]);

/// AULA HERO 68 XS on its cable: the last byte is FF minus the sum of the others.
const HERO68: [u8; 64] = {
    let mut r = padded::<64>(&[0x09, 0x87, 0x00, 0x00, 0x01]);
    r[63] = 0x6e;
    r
};
pub static AULA_HERO68: Recipe = asks(&[out(&HERO68, 500, |r| {
    let sum = r.len() >= 64 && 0xff - r[..63].iter().fold(0u8, |a, b| a.wrapping_add(*b)) == r[63];
    match sum {
        true if like(r, &[0x09, 0x87, 0x00, 0x00, 0x01, 0x00, 0x02], 64) => both(r[7], r[8] != 0),
        true if like(r, &[0x09, 0xfe, 0x05], 64) => both(r[3], r[4] != 0),
        _ => Hear::Not,
    }
})]);

/// ASUS ROG keyboards: `12 01`. The level comes twice; the first one is only
/// a gauge from 0 to 10 on the Falchions. FF AA is a keyboard that sleeps.
fn rog_keyboard(r: &[u8]) -> Hear {
    match r.len() >= 11 {
        true if r[..2] == [0xff, 0xaa] => Hear::Off,
        true if r[..2] == [0x12, 0x01] && r[5..7] == [0xff, 0xaa] => Hear::Off,
        true if r[..2] == [0x12, 0x01] => {
            let exact = if r[5] <= 10 && (1..=100).contains(&r[10]) { r[10] } else { r[5] };
            both(exact, r[8] == 1)
        }
        _ => Hear::Not,
    }
}
pub static ROG_KEYBOARD: Recipe = asks(&[out(&padded::<65>(&[0x00, 0x12, 0x01]), 500, rog_keyboard)]);
/// The same behind the Omni receiver, in report 02.
pub static ROG_KEYBOARD_OMNI: Recipe =
    asks(&[out(&padded::<64>(&[0x02, 0x12, 0x01]), 500, |r| r.strip_prefix(&[0x02]).map_or(Hear::Not, rog_keyboard))]);

// ------------------------------------------------------------------- MCHOSE

/// MCHOSE's mice since the M7 Ultra: feature report 11, or 12 when the
/// receiver has no 11, with every byte after the report id inverted. The answer
/// has the maker, the model, the firmware, the link, the level, the charge.
const fn mchose<const N: usize>(id: u8) -> [u8; N] {
    let mut r = [0xff; N];
    r[0] = id;
    r[1] = !0x06;
    r
}
fn mchose_mouse(r: &[u8], cable: bool) -> Hear {
    if r.len() < 13 || !matches!(r[0], 0x11 | 0x12) || r[1] != !0x06 {
        return Hear::Not;
    }
    let at = |i: usize| !r[i];
    if !matches!([at(2), at(3)], [0x53, 0x52] | [0x37, 0x38] | [0xe4, 0x41]) {
        return Hear::Not;
    }
    // The L7 Ultra and Ultra+ say whether they're linked.
    let l7 = matches!([at(4), at(5)], [0xb1, 0x00] | [0x16, 0x40]);
    if !cable && l7 && at(10) & 0x08 == 0 {
        return Hear::Off;
    }
    both(at(11), at(12) == 1)
}
const MCHOSE_11: [u8; 21] = mchose(0x11);
const MCHOSE_12: [u8; 65] = mchose(0x12);
pub static MCHOSE_MOUSE: Recipe =
    asks(&[feature(&MCHOSE_11, 250, |r| mchose_mouse(r, false)), feature(&MCHOSE_12, 250, |r| mchose_mouse(r, false))]);
pub static MCHOSE_MOUSE_CABLE: Recipe =
    asks(&[feature(&MCHOSE_11, 250, |r| mchose_mouse(r, true)), feature(&MCHOSE_12, 250, |r| mchose_mouse(r, true))]);

/// The newer ones (K7 V2 Ultra+, the K87 V3 keyboard): `4D`, command 0900, and
/// an answer whose bytes XOR to its last one.
fn mchose_hub(r: &[u8]) -> Hear {
    if !like(r, &[0x4d, 0x01, 0x01], 22) || r[4..6] != [0x00, 0x09] || r[8..10] != [0x37, 0x38] {
        return Hear::Not;
    }
    let end = 8 + r[3] as usize;
    if !(21..r.len()).contains(&end) || xor(r, 2, end) != r[end] {
        return Hear::Not;
    }
    // Level 0: the mouse isn't there.
    match (r[20], r[19]) {
        (0, _) => Hear::Off,
        (l, c @ (0 | 1)) => both(l, c == 1),
        _ => Hear::Not,
    }
}
pub static MCHOSE_HUB: Recipe =
    asks(&[out(&padded::<64>(&[0x4d, 0x01, 0x01, 0x00, 0x00, 0x09, 0x00, 0x00, 0x08]), 500, mchose_hub)]);

/// MCHOSE G7 and G3 V2.
pub static MCHOSE_G7: Recipe =
    asks(&[out(&padded::<65>(&[0x00, 0x55, 0x30, 0xa5, 0x0b, 0x2e, 0x01, 0x01, 0x01]), 500, |r| {
        if like(r, &[0xaa, 0x30], 10) { both(r[8], r[9] == 1) } else { Hear::Not }
    })]);

/// MCHOSE's headsets and the AULA A7Pro: `55 65 level state`, where state 2 is
/// on battery, 0 and 3 charging, 4 full and 1A asleep.
fn blk(r: &[u8]) -> Hear {
    match *r {
        [0x55, 0x65, _, 0x1a, ..] => Hear::Off,
        [0x55, 0x65, l, state @ (0 | 2 | 3 | 4), ..] => both(l, state != 2),
        _ => Hear::Not,
    }
}
const BLK_ASK: Ask = out(&padded::<64>(&[0x55, 0x65, 0x01]), 500, blk);
pub static BLK: Recipe = asks(&[BLK_ASK]);

/// The R9 and V9 Pro 2: `55 AA`, command 0B: awake or not, then the level and,
/// in its top bit, charging.
fn mchose_audio(r: &[u8]) -> Hear {
    if !like(r, &[0x55, 0xaa], 11) || r[5..8] != [0x00, 0x01, 0x0b] || r[4] < 3 {
        return Hear::Not;
    }
    let end = 7 + r[4] as usize;
    if end >= r.len() || (r[3] & 1 != 0 && xor(r, 3, end) != r[end]) {
        return Hear::Not;
    }
    if r[8] == 0 { Hear::Off } else { both(r[9] & 0x7f, r[9] & 0x80 != 0) }
}
const MCHOSE_AUDIO_ASK: Ask =
    out(&padded::<64>(&[0x55, 0xaa, 0x01, 0x00, 0x01, 0x00, 0x01, 0x0b, 0x00]), 500, mchose_audio);
pub static MCHOSE_AUDIO: Recipe = asks(&[MCHOSE_AUDIO_ASK]);
/// The V9 and V9 Turbo+ take one or the other.
pub static MCHOSE_V9: Recipe = asks(&[MCHOSE_AUDIO_ASK, BLK_ASK]);

// -------------------------------------------------------------------- Jabra

/// Jabra's GN protocol, report 05: the battery (class 12, op 02) of the headset
/// behind the dongle (address 04) or on its own cable (08). Bit 0 of the first
/// value says it charges, the level comes next.
const fn gn(to: u8) -> [u8; 64] {
    padded::<64>(&[0x05, to, 0x00, GN_US, 0x46, 0x12, 0x02])
}
/// The number the answer repeats, so another app's isn't taken for ours.
const GN_US: u8 = 0x2b;
fn gn_answer(r: &[u8], from: u8) -> Hear {
    if r.len() < 9 || r[..4] != [0x05, 0x00, from, GN_US] {
        return Hear::Not;
    }
    match r[5..7] {
        // Refused: no headset to pass it on to.
        [0xfe, _] => Hear::Off,
        [0x12, 0x02] if r[4] & 0xc0 == 0xc0 && (8..r.len()).contains(&(r[4] as usize & 0x3f)) => both(r[8], r[7] & 1 != 0),
        _ => Hear::Not,
    }
}
pub static JABRA: Recipe = asks(&[out(&gn(0x04), 800, |r| gn_answer(r, 0x04))]);
pub static JABRA_CABLE: Recipe = asks(&[out(&gn(0x08), 800, |r| gn_answer(r, 0x08))]);

// -------------------------------------------------------------- controllers

/// ASUS ROG Raikiri II.
pub static RAIKIRI2: Recipe = asks(&[out(&padded::<64>(&[0xb0, 0x12, 0x04]), 500, |r| {
    if like(r, &[0xb0, 0x12, 0x04], 11) { both(r[5], r[10] != 0) } else { Hear::Not }
})]);

/// FlyDigi Vader 5 Pro and Apex 5: which chip it has, then its state, with the
/// level in fifths. The answer may start with a report id.
fn flydigi(r: &[u8]) -> Option<&[u8]> {
    (0..2).filter_map(|i| r.get(i..)).find(|r| r.starts_with(&[0x5a, 0xa5]))
}
fn flydigi_chip(r: &[u8]) -> Hear {
    if flydigi(r).is_some_and(|r| r.len() >= 6 && r[2] == 0x07) { Hear::Linked } else { Hear::Not }
}
fn flydigi_state(r: &[u8]) -> Hear {
    match flydigi(r) {
        Some(r) if r.len() >= 12 && r[2] == 0x01 => match (r[11] >> 4, r[11] & 0x0f) {
            // The last step isn't an empty battery: the controller answers.
            (state @ 0..=2, step @ 0..=5) => Hear::Both((step * 20).max(1), state != 0),
            _ => Hear::Not,
        },
        _ => Hear::Not,
    }
}
pub static FLYDIGI_VADER5: Recipe = asks(&[
    out(&padded::<33>(&[0x00, 0x5a, 0xa5, 0x07]), 800, flydigi_chip),
    out(&padded::<33>(&[0x00, 0x5a, 0xa5, 0x01, 0x02]), 800, flydigi_state),
]);
pub static FLYDIGI_APEX5: Recipe = asks(&[
    out(&padded::<32>(&[0x03, 0x5a, 0xa5, 0x07]), 800, flydigi_chip),
    out(&padded::<32>(&[0x03, 0x5a, 0xa5, 0x01, 0x02]), 800, |r| match flydigi(r) {
        Some(b) if matches!(b.get(5), Some(128 | 129 | 133 | 134 | 135)) => flydigi_state(b),
        _ => Hear::Not,
    }),
]);

/// GameSir G7 Pro 8K and Cyclone 2: report 12 has everything, and follows any
/// question. This one reads the profile in use. It can come empty at first.
pub static GAMESIR_G7: Recipe = asks(&[out(&padded::<64>(&[0x0f, 0x0b]), 500, |r| {
    if like(r, &[0x12], 37) && r[35..37] != [0, 0] { both(r[36], r[35] == 1) } else { Hear::Not }
})]);

/// GameSir Nova: FF is charging, without a level.
pub static GAMESIR_NOVA: Recipe = asks(&[out(&padded::<65>(&[0x00, 0x01, 0x01]), 500, |r| match like(r, &[0x01], 19) {
    true if r[18] == 0xff => Hear::Charging(true),
    true => both(r[18], false),
    false => Hear::Not,
})]);
/// Nova Vision and T3XS: the top bit says it charges.
pub static GAMESIR_VISION: Recipe = asks(&[out(&padded::<65>(&[0x00, 0x01, 0x01]), 500, |r| {
    if like(r, &[0x01], 19) { both(r[18] & 0x7f, r[18] & 0x80 != 0) } else { Hear::Not }
})]);
/// Cyclone 3 and N3S.
pub static GAMESIR_CYCLONE3: Recipe = asks(&[out(&padded::<65>(&[0x00, 0x20, 0x00, 0x04, 0x24]), 500, |r| {
    if like(r, &[0x20, 0x00, 0x23], 23) { both(r[21], r[22] == 1) } else { Hear::Not }
})]);
/// Nova Pro and Tarantula Pro.
pub static GAMESIR_NOVA_PRO: Recipe = asks(&[out(&padded::<32>(&[0x07, 0x03, 0x0a, 0x01]), 500, |r| {
    match like(r, &[0x06], 15) && r[1] >= 14 && r[2..4] == [0x0a, 0x01] {
        true if r[13] == 0xff => Hear::Charging(true),
        true => both(r[13], false),
        false => Hear::Not,
    }
})]);

/// BEITONG: `02 15`, the level, then 50 on battery or 51 charging.
pub static BEITONG_KP40D: Recipe = asks(&[out(&padded::<64>(&[0x02, 0x15]), 500, |r| {
    if like(r, &[0x02, 0x15], 5) && matches!(r[4], 0x50 | 0x51) { both(r[2], r[4] == 0x51) } else { Hear::Not }
})]);
fn beitong(level: u8, charge: u8) -> Hear {
    if charge <= 1 { both(level, charge == 1) } else { Hear::Not }
}
pub static BEITONG_KP70: Recipe = asks(&[out(&padded::<64>(&[0x02, 0x15]), 500, |r| {
    if like(r, &[0x02, 0x15], 5) { beitong(r[2], r[4] & 0x0f) } else { Hear::Not }
})]);
/// The KP20 scrambles every byte after the report id.
fn kp20(x: u8) -> u8 {
    const S: [u8; 16] = [0x0, 0xa, 0x6, 0xf, 0x1, 0xc, 0x2, 0x9, 0xe, 0x3, 0x7, 0xd, 0x4, 0xb, 0x5, 0x8];
    let high = S.iter().position(|s| *s == x >> 4).unwrap_or(0) as u8;
    high << 4 | ((x & 0x0f) ^ 0x08)
}
pub static BEITONG_KP20: Recipe = asks(&[out(&padded::<64>(&[0x02, 0xad]), 500, |r| {
    if like(r, &[0x02, 0xad], 5) { beitong(kp20(r[2]), kp20(r[4])) } else { Hear::Not }
})]);

/// LeadJoy: a short frame around MessagePack. `{"c": 14}` is answered by
/// `{"c": 14, "e": 0, "r": {"mb": level, …, "cs": charging}}`.
pub static LEADJOY: Recipe =
    asks(&[out(&padded::<65>(&[0x00, 0xa5, 0x08, 0xcc, 0x81, 0xa1, 0x63, 0x0e, 0x0c]), 500, leadjoy)]);
fn leadjoy(r: &[u8]) -> Hear {
    let [0xa5, n, 0xcc, ..] = *r else { return Hear::Not };
    let n = n as usize;
    if !(5..=r.len()).contains(&n) || r[..n - 1].iter().fold(0u8, |a, b| a.wrapping_add(*b)) != r[n - 1] {
        return Hear::Not;
    }
    let body = &r[3..n - 1];
    let after = |key: &[u8]| body.windows(key.len() + 1).find(|w| w.starts_with(key)).map(|w| w[key.len()]);
    match (after(b"\xa1c"), after(b"\xa1e"), after(b"\xa2mb"), after(b"\xa2cs")) {
        (Some(0x0e), Some(0), Some(l), Some(c)) => both(l, c == 1),
        _ => Hear::Not,
    }
}

/// 8BitDo as a D-input controller: nothing is asked, its own report has the
/// level at 14. Some only send that much once Steam or a game has asked them to.
fn eightbitdo(r: &[u8]) -> Hear {
    match r.len() > 14 && matches!(r[0], 0x01 | 0x04) {
        true if r[14] & 0x7f > 0 => both(r[14] & 0x7f, r[14] & 0x80 != 0),
        _ => Hear::Not,
    }
}
const EIGHTBITDO_HEAR: Ask = Ask { way: Way::Hear, req: &[], ms: 300, hear: eightbitdo };
pub static EIGHTBITDO: Recipe = asks(&[EIGHTBITDO_HEAR]);
/// The Ultimate 2 was seen on its charger without saying so.
pub static EIGHTBITDO_ULTIMATE2: Recipe = level_only(&[Ask {
    hear: |r| match eightbitdo(r) {
        Hear::Both(l, _) => Hear::Level(l),
        h => h,
    },
    ..EIGHTBITDO_HEAR
}]);

// --------------------------------------------------- more of the small brands

/// EWEADN S9, RK M3, MACHENIKE L9 X1: feature report 03, `47` for the link, `4F
/// 81` for the battery. Each question has its own number, which the answer
/// repeats, so one is never taken for the other.
fn beiying(r: &[u8], number: u8) -> Option<u8> {
    (like(r, &[0x03], 7) && r[2] == 0 && (1..=58).contains(&r[3]) && r[4] == number).then(|| r[6])
}
const BEIYING_BATTERY: Ask = feature(&padded::<64>(&[0x03, 0x22, 0x50, 0x00, 0x02, 0x4f, 0x81]), 400, |r| {
    beiying(r, 2).map_or(Hear::Not, |v| both(v & 0x7f, v & 0x80 != 0))
});
pub static BEIYING: Recipe = asks(&[BEIYING_BATTERY]);
pub static EWEADN: Recipe = asks(&[
    feature(&padded::<64>(&[0x03, 0x97, 0x50, 0x00, 0x00, 0x47]), 300, |r| {
        beiying(r, 0).map_or(Hear::Not, |v| if v <= 1 { linked(v == 1) } else { Hear::Not })
    }),
    BEIYING_BATTERY,
]);

/// Fantech Raigor III: the dongle sends its status in pieces, the level in the one at 94.
pub static RAIGOR: Recipe = level_only(&[out(&padded::<8>(&[0xb5, 0x05]), 800, |r| match *r {
    [0xb5, 0x05, 0x94, 0x04, _, _, l, _, ..] | [0xb5, 0x67, _, _, _, _, _, l, ..] if l > 0 => level(l),
    _ => Hear::Not,
})]);

/// Machenike L7.
pub static MACHENIKE_L7: Recipe = asks(&[feature(&padded::<21>(&[0x51, 0x06]), 250, |r| {
    match like(r, &[0x51, 0x06], 13) && r[4..8] == [0x8a, 0x24, 0x4e, 0xff] {
        true if r[10] & 0x08 == 0 => Hear::Off,
        true => both(r[11], r[12] == 1),
        false => Hear::Not,
    }
})]);

/// Motospeed X6.
pub static MOTOSPEED: Recipe = asks(&[out(&padded::<21>(&[0xb5, 0x06]), 600, |r| {
    if like(r, &[0xb4], 21) && r[20] & 0x7f > 0 { both(r[20] & 0x7f, r[20] & 0x80 != 0) } else { Hear::Not }
})]);

/// Press Play ICARUS V2: level only.
pub static ICARUS: Recipe = level_only(&[out(&padded::<64>(&[0x06, 0x05]), 500, |r| {
    if like(r, &[0x06, 0x05, 0x26], 14) { level(r[13]) } else { Hear::Not }
})]);

/// Thunderobot ML903: level only.
pub static THUNDEROBOT: Recipe = level_only(&[out(&padded::<64>(&[0xa0, 0x02]), 500, |r| {
    if like(r, &[0xa1, 0x02], 23) && r[20..22] == [0x02, 0x25] { level(r[22]) } else { Hear::Not }
})]);

/// Zebronics: level only.
pub static ZEBRONICS: Recipe =
    level_only(&[get(&[0x06, 0, 0, 0, 0, 0, 0, 0], |r| if like(r, &[0x06, 0x00, 0x02], 6) { level(r[5]) } else { Hear::Not })]);

/// Royal Kludge MG6 Pro. Without the 10 in byte 3 the receiver answered alone.
pub static RK_MG6: Recipe = asks(&[out(&padded::<65>(&[0x00, 0x01, 0x01, 0x02, 0x01]), 500, |r| {
    if r.len() < 11 || r[0] & 0x1f != 1 || r[1] & 0x0f != 1 || r[2] != 2 {
        return Hear::Not;
    }
    match (r[3] & 0x10, r[6], r[7]) {
        (0, ..) => Hear::Off,
        // Two bytes for a number up to 100: one of them is 0.
        (_, l, 0) | (_, 0, l) => both(l, r[10] != 0),
        _ => Hear::Not,
    }
})]);

// ------------------------------------------------------------- conversations

/// Corsair's receivers answer "get property" without naming the property, and
/// iCUE asks on the same channel. So the level is asked until two answers in a
/// row agree, then the charging state (1 charging, 2 on battery, 3 full).
fn corsair(w: &dyn Wire, ask: fn(u8) -> Vec<u8>, value: fn(&[u8]) -> Option<Result<u16, u8>>) -> Result<Answer, String> {
    let get = |property: u8| ask_out(w, &ask(property), 400, value);
    let mut last = None;
    let mut level = None;
    for _ in 0..5 {
        let Ok(v) = get(0x0f)? else { return Ok(Answer::Off) };
        if last == Some(v) && (1..=1000).contains(&v) {
            level = Some(v);
            break;
        }
        last = Some(v);
    }
    let Some(raw) = level else { return Ok(Answer::Off) };
    // The same number again would be a late answer to the first question.
    let state = get(0x10).ok().and_then(Result::ok).filter(|v| *v != raw);
    // Some say 100 % all along while they charge: it's only true once full.
    let level = (raw < 1000 || state != Some(1)).then_some(((raw + 5) / 10) as u8);
    Ok(Answer::On { level, charging: matches!(state, Some(1 | 3)) })
}

fn le16(r: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([r[at], r[at + 1]])
}

/// The mouse behind a SLIPSTREAM receiver: `09 02 property`, answered by
/// `01 02 status value`.
pub fn slipstream(w: &dyn Wire) -> Result<Answer, String> {
    corsair(
        w,
        |p| vec![0x00, 0x09, 0x02, p],
        |r| like(r, &[0x01, 0x02], 5).then(|| if r[2] == 0 { Ok(le16(r, 3)) } else { Err(r[2]) }),
    )
}

/// The same mouse or keyboard on its cable, which answers for itself.
pub fn slipstream_cable(w: &dyn Wire) -> Result<Answer, String> {
    corsair(
        w,
        |p| vec![0x00, 0x08, 0x02, p],
        |r| like(r, &[0x00, 0x02], 5).then(|| if r[2] == 0 { Ok(le16(r, 3)) } else { Err(r[2]) }),
    )
}

/// SLIPSTREAM v2 (Sabre v3 Pro, Vanguard 96): the device is endpoint 1 behind
/// the receiver.
pub fn slipstream2(w: &dyn Wire) -> Result<Answer, String> {
    corsair(
        w,
        |p| vec![0x00, 0x01, 0x01, 0x01, 0x02, p],
        |r| (like(r, &[0x01], 7) && r[3] == 0x02).then(|| if r[4] == 0 { Ok(le16(r, 5)) } else { Err(r[4]) }),
    )
}

/// SLIPSTREAM v2 on the cable: endpoint 0.
pub fn slipstream2_cable(w: &dyn Wire) -> Result<Answer, String> {
    corsair(
        w,
        |p| vec![0x00, 0x00, 0x01, 0x01, 0x02, p],
        |r| (like(r, &[0x00], 7) && r[3] == 0x02).then(|| if r[4] == 0 { Ok(le16(r, 5)) } else { Err(r[4]) }),
    )
}

/// Vanguard keyboards on the cable: the same, asked with another flag.
pub fn vanguard_cable(w: &dyn Wire) -> Result<Answer, String> {
    corsair(
        w,
        |p| vec![0x00, 0x00, 0x01, 0x00, 0x02, p],
        |r| (like(r, &[0x00], 7) && r[3] == 0x02).then(|| if r[4] == 0 { Ok(le16(r, 5)) } else { Err(r[4]) }),
    )
}

/// Logitech's "Centurion" headsets: `51 length 00 payload` (or `50 23 length
/// 00 payload`). The receiver is asked where its bridge to the headset is
/// (feature 0003), the headset through it where its battery is (0104).
/// The low half of the function byte says who's asking; G HUB uses 1.
const CENTURION_US: u8 = 0x0b;

fn centurion(w: &dyn Wire, head: &[u8]) -> Result<Answer, String> {
    let frame = |payload: &[u8]| {
        let mut f = head.to_vec();
        f.extend_from_slice(&[payload.len() as u8 + 1, 0x00]);
        f.extend_from_slice(payload);
        f.resize(64, 0);
        f
    };
    // The payload of a report, without its header.
    let payload = |r: &[u8]| -> Option<Vec<u8>> {
        let body = r.strip_prefix(head)?;
        let n = (*body.first()? as usize).checked_sub(1)?;
        body.get(2..2 + n).map(<[u8]>::to_vec)
    };
    let bridge = ask_out(w, &frame(&[0x00, CENTURION_US, 0x00, 0x03]), 800, |r| {
        let p = payload(r)?;
        (p.len() >= 3 && p[0] == 0x00 && p[1] == CENTURION_US).then(|| p[2])
    })?;
    if bridge == 0 {
        return Err("no bridge to the headset".into());
    }
    enum Bridge {
        Value(Vec<u8>),
        Gone,
    }
    let through = |feature: u8, params: &[u8]| {
        let mut p = vec![bridge, 0x11, 0x00, 3 + params.len() as u8, 0x00, feature, CENTURION_US];
        p.extend_from_slice(params);
        let mut acked = false;
        let got = ask_out(w, &frame(&p), 1200, |r| {
            let p = payload(r)?;
            match p.as_slice() {
                [0xff, b, 0x11, ..] if *b == bridge => Some(Bridge::Gone),
                // "Connected" event: 0 is gone.
                [b, 0x00, _, 0x00, ..] if *b == bridge => Some(Bridge::Gone),
                [b, 0x11, ..] if *b == bridge => {
                    acked = true;
                    None
                }
                [b, 0x10, _, _, 0x00, f, by, data @ ..] if *b == bridge => match (*f, *by) {
                    (f, by) if f == feature && by & 0x0f == CENTURION_US => Some(Bridge::Value(data.to_vec())),
                    (0xff, f) if f == feature => Some(Bridge::Gone),
                    _ => None,
                },
                _ => None,
            }
        });
        // The receiver passed it on and the headset never answered: it's off.
        if got.is_err() && acked { Ok(Bridge::Gone) } else { got }
    };
    let index = match through(0x00, &[0x01, 0x04])? {
        Bridge::Value(d) => d.first().copied().unwrap_or(0),
        Bridge::Gone => return Ok(Answer::Off),
    };
    if index == 0 {
        return Err("the headset has no battery feature".into());
    }
    match through(index, &[])? {
        // Level, …, state: 1 and 2 charging, 3 charged.
        Bridge::Value(d) if d.first().is_some_and(|l| *l <= 100) => {
            Ok(finish(d.first().copied(), matches!(d.get(2), Some(1..=3))))
        }
        Bridge::Value(d) => Err(format!("unexpected answer {d:02x?}")),
        Bridge::Gone => Ok(Answer::Off),
    }
}

/// G PRO X 2 LIGHTSPEED. Firmware without the battery feature takes one fixed
/// request instead.
pub fn pro_x_2(w: &dyn Wire) -> Result<Answer, String> {
    let error = match centurion(w, &[0x51]) {
        Ok(a) => return Ok(a),
        Err(e) => e,
    };
    let fixed = padded::<64>(&[0x51, 0x08, 0x00, 0x03, 0x1a, 0x00, 0x03, 0x00, 0x04, 0x0a]);
    ask_out(w, &fixed, 1000, |r| match r {
        [0x51, 0x05, _, _, _, _, 0x00, ..] => Some(Answer::Off),
        [0x51, 0x0b, _, _, _, _, _, _, 0x04, _, l @ 0..=100, _, c, ..] => Some(finish(Some(*l), *c == 0x02)),
        _ => None,
    })
    .map_err(|_| error)
}

/// G522, PRO X 3 and ASTRO A20 X. The two sources disagree on the PRO X 3's
/// header; Windows refuses the report a receiver doesn't have.
pub fn centurion_prefixed(w: &dyn Wire) -> Result<Answer, String> {
    centurion(w, &[0x50, 0x23]).or_else(|e| centurion(w, &[0x51]).map_err(|_| e))
}

/// Audeze Maxwell: the answer is fetched in pieces from input report 07 and
/// ends with `05 5D 05 00 D6 0C 00 00 level`. It never says it charges.
pub fn maxwell(w: &dyn Wire) -> Result<Answer, String> {
    const QUESTION: [u8; 62] = padded::<62>(&[0x06, 0x07, 0x80, 0x05, 0x5a, 0x03, 0x00, 0xd6, 0x0c, 0x00]);
    // Audeze HQ reads from the same place and can take a piece: ask again.
    for _ in 0..2 {
        w.send(&QUESTION)?;
        let mut stream: Vec<u8> = Vec::new();
        for _ in 0..25 {
            w.pause(STEP_MS);
            let r = w.get_input(0x07, 62)?;
            if r.len() >= 3 && r[0] == 0x07 {
                let end = (3 + r[1] as usize).min(r.len());
                stream.extend_from_slice(&r[3..end]);
            }
            if let Some(level) = maxwell_level(&stream) {
                return Ok(finish(Some(level), false));
            }
        }
    }
    Ok(Answer::Off)
}

fn maxwell_level(stream: &[u8]) -> Option<u8> {
    const HEAD: [u8; 8] = [0x05, 0x5d, 0x05, 0x00, 0xd6, 0x0c, 0x00, 0x00];
    stream.windows(9).find(|w| w[..8] == HEAD).map(|w| w[8]).filter(|l| *l <= 100)
}

/// Finalmouse: after two reads the dongle sends its status in pieces, each
/// `id length 80|command count values`: 05 the voltage, 36 the link, 37
/// charging, 38 the level.
fn finalmouse(w: &dyn Wire, out: u8, input: u8, first: u8) -> Result<Answer, String> {
    w.clear();
    w.send(&[out, 0x02, 0x80 | first, 0x00])?;
    w.send(&[out, 0x02, 0x80 | 96, 0x00])?;
    let (mut volts, mut level, mut charging, mut link) = (None, None, None, None);
    let heard = listen(w, 1000, |r| {
        if r.len() >= 5 && r[0] == input {
            match r[2] {
                5 if r.len() >= 6 => volts = Some(le16(r, 4)).filter(|v| (2500..5000).contains(v)),
                36 => link = Some(r[4] != 0),
                37 => charging = Some(r[4] == 1),
                38 => level = Some(r[4]).filter(|l| *l <= 100),
                _ => {}
            }
        }
        // The level is the last piece; without one, the voltage has to do.
        (link == Some(false) || (level.is_some() && charging.is_some() && link.is_some())).then_some(())
    });
    let level = level.or(volts.map(finalmouse_percent));
    match (link, level) {
        (Some(false), _) => Ok(Answer::Off),
        (_, Some(l)) => Ok(finish(Some(l), charging == Some(true))),
        _ => Err(heard.err().unwrap_or_else(|| "no level".into())),
    }
}

/// Finalmouse's own curve.
fn finalmouse_percent(mv: u16) -> u8 {
    const CURVE: [(u16, u8); 7] = [(4380, 100), (4170, 75), (3880, 50), (3740, 25), (3660, 10), (3620, 5), (3000, 0)];
    if mv >= CURVE[0].0 {
        return 100;
    }
    CURVE.windows(2).find(|w| mv >= w[1].0).map_or(0, |w| {
        let ((vh, ph), (vl, pl)) = (w[0], w[1]);
        pl + (u32::from(ph - pl) * u32::from(mv - vl) / u32::from(vh - vl)) as u8
    })
}

pub fn ultralight_x(w: &dyn Wire) -> Result<Answer, String> {
    finalmouse(w, 0x04, 0x05, 21)
}

pub fn starlight_x(w: &dyn Wire) -> Result<Answer, String> {
    finalmouse(w, 0x01, 0x02, 57)
}

/// PlayStation Link adapter: feature report 82 is the link (and the PULSE
/// Elite's level), A0 the headset's name, B0 the PULSE Explore's two levels,
/// all in steps of 15.
pub fn ps_link(w: &dyn Wire) -> Result<Answer, String> {
    let link = w.get_feature(0x82, 64)?;
    if !like(&link, &[0x82], 4) {
        return Err("unexpected answer".into());
    }
    if link[1] != 1 {
        return Ok(Answer::Off);
    }
    let of_15 = |v: u8| ((u16::from(v) * 100 + 7) / 15).min(100) as u8;
    let name = w.get_feature(0xa0, 64)?;
    let name = String::from_utf8_lossy(name.get(1..).unwrap_or_default());
    if name.starts_with("PULSE Elite") && link[3] <= 15 {
        return Ok(finish(Some(of_15(link[3])), false));
    }
    if name.starts_with("PULSE Explore") {
        let status = w.get_feature(0xb0, 64)?;
        // The earbud that runs out first; one in its case reads 0.
        let sides = status.get(55).map(|b| [b & 0x0f, b >> 4]).ok_or("short answer")?;
        return Ok(finish(sides.into_iter().filter(|v| *v > 0).min().map(of_15), false));
    }
    Err("unknown headset on the PlayStation Link adapter".into())
}

/// Endgame Gear XM2we and OP1we: CompX's questions, answered on another
/// collection by report 09, whose bytes also add up to 0x55. The battery comes
/// first, because the link reads 0 while the mouse charges.
pub fn endgame_we(w: &dyn Wire) -> Result<Answer, String> {
    let get = |cmd: u8| {
        w.clear();
        w.set_feature(&compx(cmd))?;
        listen(w, 400, |r| {
            let ours = r.len() >= 17 && r[0] == 0x09 && r[1] == cmd && (1..=10).contains(&r[5]);
            (ours && r[..17].iter().fold(0u8, |a, b| a.wrapping_add(*b)) == 0x55).then(|| [r[6], r[7]])
        })
    };
    let [level, charging] = get(0x04)?;
    if level > 100 || charging > 1 {
        return Err("unexpected answer".into());
    }
    // The receiver keeps the last level of a mouse that's gone.
    if charging == 0 && matches!(get(0x03), Ok([0, _])) {
        return Ok(Answer::Off);
    }
    Ok(finish(Some(level), charging == 1))
}

/// Plantronics and Poly headsets on the BT600 adapter. It only answers in a
/// session, so this says hello to the adapter, then to the headset through it
/// (address 20), and asks for setting 0A1A, the battery. Nothing is written.
pub fn bt600(w: &dyn Wire) -> Result<Answer, String> {
    let hello = |to: u8| padded::<64>(&[0x07, 0x01, 0x01, 0x10, 0x07, to, 0x00, 0x00, 0x01, 0x01, 0x02]);
    let ours = |r: &[u8], from: u8, op: u8| like(r, &[0x07, 0x01, 0x01, 0x10], 9) && r[5] == from && r[8] == op;
    w.clear();
    w.send(&padded::<64>(&[0x06, 0x01]))?;
    let adapter = ask_out(w, &hello(0x00), 800, |r| ours(r, 0x00, 0x08).then_some(()));
    // The adapter answered and the headset didn't: it's off.
    if let Err(e) = ask_out(w, &hello(0x20), 800, |r| ours(r, 0x02, 0x08).then_some(())) {
        return adapter.map(|()| Answer::Off).map_err(|_| e);
    }
    let battery = padded::<64>(&[0x07, 0x01, 0x01, 0x10, 0x06, 0x20, 0x00, 0x00, 0x02, 0x0a, 0x1a]);
    // The level counts from 0 to one less than the number of steps.
    let [step, steps, charging] = ask_out(w, &battery, 800, |r| {
        (ours(r, 0x02, 0x03) && r.len() >= 14 && r[9..11] == [0x0a, 0x1a]).then(|| [r[11], r[12], r[13]])
    })?;
    if steps < 2 || step >= steps {
        return Err("unexpected answer".into());
    }
    let level = (u16::from(step) * 100 / u16::from(steps - 1)) as u8;
    Ok(finish(Some(level.max(1)), charging != 0))
}

// ------------------------------------------------------ mice that just tell

/// The Attack Shark, Inphic and Delux receivers (1D57) send `03 model 40 state
/// level` every 2 to 4 seconds while the mouse is awake; nothing is sent to
/// them. State 1 is on battery, 2 on power, 3 charging.
pub fn announced(pid: u16, r: &[u8]) -> Option<(u8, bool)> {
    const TENS: u8 = 0x10; // Attack Shark X6 and R1
    const FURY: u8 = 0x00; // ARDOR GAMING Fury V2
    let [0x03, model, 0x40 | 0x41, state, value, ..] = *r else { return None };
    if model == FURY && state >= 0x10 {
        let level = match state >> 4 {
            0x1 => 25,
            0x3 => 50,
            0x7 => 75,
            0xf => 100,
            _ => return None,
        };
        return Some((level, false));
    }
    if !(1..=3).contains(&state) {
        return None;
    }
    // Model 00 is also a Dell that counts in tens; which of the two it is
    // can't be told below 10, so those aren't shown.
    let level = match model {
        TENS if value <= 10 => value * 10,
        FURY if value <= 10 => return None,
        _ => value,
    };
    // On the 8K receiver, "on power" is a finished charge.
    let level = if pid == 0xfa65 && state == 2 { 100 } else { level };
    (1..=100).contains(&level).then_some((level, state != 1))
}

/// The mouse behind one of those receivers, from the model byte it sends.
pub fn announced_name(pid: u16, model: u8) -> Option<&'static str> {
    Some(match (pid, model) {
        (0xfa65, 0x30 | 0x3d | 0x50) => "Delux M900 Pro",
        (0xfa65, 0x73 | 0x74) => "Inphic IN10",
        (0xfa65, 0x90 | 0x93 | 0x95 | 0x99) => "Inphic IN9 Pro",
        (0xfa65, _) => return None,
        (_, 0x55) => "Attack Shark X11",
        (_, 0x07) => "Attack Shark X11 SE",
        (_, 0x4e) => "Attack Shark X3 Max",
        (_, 0xe5) => "Attack Shark V3 Pro",
        (_, 0x24) => "Attack Shark V6",
        (_, 0x10) => "Attack Shark X6 / R1",
        (_, 0x0e) => "Attack Shark G3 Pro",
        (_, 0x41) => "Inphic IN6",
        (_, 0x47) => "IO Nova SE",
        (_, 0x00) => "ARDOR GAMING Fury V2",
        _ => return None,
    })
}

/// What a listener has heard from such a mouse. A level counts once it has
/// been sent twice in a row: the first one after the link comes up is often a
/// wrong 100 %.
#[derive(Clone, Copy, Debug, Default)]
pub struct Heard {
    before: Option<(u8, bool)>,
    pub level: Option<(u8, bool)>,
    pub model: u8,
    pub at: Option<Instant>,
}

impl Heard {
    /// Silent for this long, the mouse is asleep or off.
    const SILENCE: Duration = Duration::from_secs(60);

    pub fn note(&mut self, pid: u16, r: &[u8], now: Instant) {
        let Some(said) = announced(pid, r) else { return };
        if self.before == Some(said) {
            self.level = Some(said);
            self.model = r[1];
            self.at = Some(now);
        }
        self.before = Some(said);
    }

    pub fn answer(&self, now: Instant) -> Option<Answer> {
        let (level, charging) = self.level?;
        let recent = self.at.is_some_and(|at| now.saturating_duration_since(at) < Self::SILENCE);
        Some(if recent { Answer::On { level: Some(level), charging } } else { Answer::Off })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{models, Proto};
    use std::cell::RefCell;
    use std::collections::VecDeque;

    /// A pretend device: its answers to each question, in order. It says
    /// nothing to a question it doesn't know.
    #[derive(Default)]
    struct Pretend {
        answers: Vec<(Vec<u8>, Vec<Vec<u8>>)>,
        queue: RefCell<VecDeque<Vec<u8>>>,
        asked: RefCell<Vec<Vec<u8>>>,
    }

    impl Pretend {
        fn to(mut self, question: &[u8], answers: &[&[u8]]) -> Self {
            self.answers.push((question.to_vec(), answers.iter().map(|a| a.to_vec()).collect()));
            self
        }

        fn ask(&self, r: &[u8]) -> Result<(), String> {
            self.asked.borrow_mut().push(r.to_vec());
            let known = self.answers.iter().find(|(q, _)| r.starts_with(q));
            *self.queue.borrow_mut() = known.map(|(_, a)| a.iter().cloned().collect()).unwrap_or_default();
            Ok(())
        }
    }

    impl Wire for Pretend {
        fn clear(&self) {
            self.queue.borrow_mut().clear();
        }
        fn send(&self, r: &[u8]) -> Result<(), String> {
            self.ask(r)
        }
        fn set_feature(&self, r: &[u8]) -> Result<(), String> {
            self.ask(r)
        }
        fn read(&self, _: u64) -> Result<Option<Vec<u8>>, String> {
            Ok(self.queue.borrow_mut().pop_front())
        }
        fn get_feature(&self, id: u8, _: usize) -> Result<Vec<u8>, String> {
            if let Some((_, a)) = self.answers.iter().find(|(q, _)| q == &[id]) {
                self.asked.borrow_mut().push(vec![id]);
                return Ok(a[0].clone());
            }
            self.queue.borrow_mut().pop_front().ok_or("nothing".into())
        }
        fn get_input(&self, _: u8, _: usize) -> Result<Vec<u8>, String> {
            Ok(self.queue.borrow_mut().pop_front().unwrap_or_else(|| vec![0; 62]))
        }
        fn pause(&self, _: u64) {}
    }

    fn on(level: u8, charging: bool) -> Result<Answer, String> {
        Ok(Answer::On { level: Some(level), charging })
    }

    /// `head`, zeros up to `len`, with some bytes set.
    fn report(head: &[u8], len: usize, set: &[(usize, u8)]) -> Vec<u8> {
        let mut r = head.to_vec();
        r.resize(len, 0);
        for (at, v) in set {
            r[*at] = *v;
        }
        r
    }

    #[test]
    fn compx_mice() {
        assert_eq!(compx(0x03)[16], 0x4a);
        assert_eq!(compx(0x04)[16], 0x49);
        // Captured: linked, then 30 % on battery.
        let link: &[u8] = &[0x08, 0x03, 0, 0, 0, 0x01, 0x01, 0xc5, 0x1b, 0x07, 0, 0, 0, 0, 0, 0, 0x61];
        let power: &[u8] = &[0x08, 0x04, 0, 0, 0, 0x02, 0x1e, 0x00, 0x0e, 0x88, 0, 0, 0, 0, 0, 0, 0x93];
        let mouse = Pretend::default().to(&[0x08, 0x03], &[&compx(0x03), link]).to(&[0x08, 0x04], &[power]);
        assert_eq!(run(&mouse, &COMPX), on(30, false));
        // The receiver is there, the mouse isn't.
        let away = report(&[0x08, 0x03], 17, &[(16, 0x4a), (7, 1), (8, 0xff)]);
        assert_eq!(run(&Pretend::default().to(&[0x08, 0x03], &[&away]), &COMPX), Ok(Answer::Off));
        assert_eq!(run(&Pretend::default().to(&[0x08, 0x03], &[link]), &COMPX), Ok(Answer::Off), "linked, but silent");
        // A wrong sum is never a level.
        let mut wrong = power.to_vec();
        wrong[6] = 90;
        assert!(run(&Pretend::default().to(&[0x08, 0x04], &[&wrong]), &COMPX).is_err());
        // The MAD R, captured charging: 95 % isn't its level.
        let high: &[u8] = &[0x08, 0x04, 0, 0, 0, 0x02, 0x5f, 0x01, 0x0f, 0xf0, 0, 0, 0, 0, 0, 0, 0xe8];
        let madr = Pretend::default().to(&[0x08, 0x04], &[high]);
        assert_eq!(run(&madr, &COMPX_HIGH), Ok(Answer::On { level: None, charging: true }));
        assert_eq!(run(&madr, &COMPX), on(95, true));
    }

    #[test]
    fn keyboards() {
        // Captured on a K87: 47 % on battery, 82 % charging.
        let battery: &[u8] = &[0x13, 0x4a, 0x01, 0x00, 0x02, 0x2f, 0x01, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x90];
        let charging: &[u8] = &[0x13, 0x4a, 0x01, 0x00, 0x02, 0x52, 0x10, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xc2];
        assert_eq!(run(&Pretend::default().to(&[0x13], &[&KEYBOARD_BATTERY, battery]), &MCHOSE_KEYBOARD), on(47, false));
        assert_eq!(run(&Pretend::default().to(&[0x13], &[charging]), &COMPX_KEYBOARD), on(82, true));
        assert_eq!(run(&Pretend::default().to(&[0x00, 0x0e], &[&report(&[0x0e, 0xa1, 100, 4], 64, &[])]), &ALIENWARE), on(100, true));
        assert_eq!(run(&Pretend::default().to(&[0x00, 0x08], &[&report(&[0x08, 0x00, 0x07, 55], 32, &[])]), &URX), on(55, false));
    }

    #[test]
    fn page_83() {
        // Captured on a WLmouse: 89 %, once the mouse has answered.
        let q = &padded::<65>(&[0, 0, 0, 0x02, 0x02, 0x00, 0x83]);
        let there = report(&[0x00, 0xa1, 0x00, 0x02, 0x02, 0x00, 0x83, 0x00, 0x59], 65, &[]);
        let waking = report(&[0x00, 0xa0, 0x00, 0x02, 0x02, 0x00, 0x83], 65, &[]);
        let asleep = report(&[0x00, 0xa4, 0x00, 0x02, 0x02, 0x00, 0x83], 65, &[]);
        assert_eq!(run(&Pretend::default().to(q, &[q, &waking, &there]), &PAGE83), on(89, false));
        assert_eq!(run(&Pretend::default().to(q, &[&asleep]), &PAGE83), Ok(Answer::Off));
        assert_eq!(page83(&waking), Hear::Later);
        // On a Glorious Model O the target isn't repeated; SignalRGB's
        // lighting frames sit in the same report.
        assert_eq!(page83(&[0x00, 0xa1, 0, 0, 0, 0, 0x83, 1, 75]), Hear::Both(75, true));
        assert_eq!(page83(&[0x00, 0xa1, 0x00, 0x02, 0x08, 0x02, 0x00, 0x01, 0xff]), Hear::Not);
        assert_eq!(page83(&[0x00, 0xa1, 0x00, 0x02, 0x02, 0x00, 0x83, 80, 1]), Hear::Not, "the two bytes swapped");
        assert_eq!(page83(&[0x00, 0xa1, 0x00, 0x02, 0x02, 0x00, 0x83, 0, 0xff]), Hear::Not);
        assert_eq!(gwolves(&[0x00, 0xa1, 0x02, 0x8f, 0x01, 1, 64]), Hear::Both(64, true));
        assert_eq!(gwolves(&[0x00, 0x00, 0x02, 0x8f, 0x01, 0, 0]), Hear::Not, "the question, read back");
    }

    #[test]
    fn other_mice() {
        let vaxee = Pretend::default().to(&[0x0e, 0xa5, 0x0b], &[&report(&[0x0e, 0xa5, 0x0b, 0x01, 0x01, 0x0f], 64, &[])]).to(
            &[0x0e, 0xa5, 0x10],
            &[&report(&[0x0e, 0xa5, 0x10, 0x01, 0x01, 0x01], 64, &[])],
        );
        assert_eq!(run(&vaxee, &VAXEE), on(75, true));
        assert_eq!(vaxee_level(&[0x0e, 0xa5, 0x0b, 0x03, 0x01, 0x01, 14, 0]), Hear::Level(70));
        let sora = |set: &[(usize, u8)]| Pretend::default().to(&[0x05, 0x15], &[&report(&[0x05, 0x15, 0, 0, 0x01], 32, set)]);
        assert_eq!(run(&sora(&[(9, 66), (12, 1)]), &NINJUTSO_V2), on(66, false));
        assert_eq!(run(&sora(&[(9, 66)]), &NINJUTSO_V2), Ok(Answer::Off));
        let kone = |r: &[u8]| run(&Pretend::default().to(&[0x00, 0x90], &[r]), &KONE_AIR);
        assert_eq!(kone(&[0x90, 0x0a, 0x04, 0, 0, 0x64, 0, 0]), on(100, false));
        assert_eq!(kone(&[0x90, 0x0a, 0x04, 0, 0, 0x1e, 0, 0, 0xa0, 0x0a, 0x1e]), on(30, false));
        assert!(kone(&[0x90, 0x0a, 0x03, 0, 0xec, 0xfa, 0x0d, 0]).is_err());
        let nzxt = report(&[0x4e, 0x02, 0x97, 0x00, 0x01], 64, &[(17, 0x4c), (22, 1)]);
        assert_eq!(run(&Pretend::default().to(&[0x4e], &[&[0x4e, 0xe5], &nzxt]), &NZXT), on(76, true));
        let keychron_reply = report(&[0xb4, 0x06], 64, &[(20, 0x80 | 66)]);
        assert_eq!(run(&Pretend::default().to(&[0xb3, 0x06], &[&keychron_reply]), &KEYCHRON_8K), on(66, true));
        assert_eq!(finalmouse_percent(3880), 50);
        assert_eq!(finalmouse_percent(4500), 100);
        assert_eq!(finalmouse_percent(2900), 0);
        let light = Pretend::default().to(&[0x04, 0x02, 0x80 | 96], &[&[0x05, 4, 5, 2, 0xa8, 0x0f], &[0x05, 3, 36, 1, 1], &[0x05, 3, 37, 1, 0], &[0x05, 3, 38, 1, 64]]);
        assert_eq!(ultralight_x(&light), on(64, false));
        let volts = Pretend::default().to(&[0x04, 0x02, 0x80 | 96], &[&[0x05, 4, 5, 2, 0xa8, 0x0f], &[0x05, 3, 37, 1, 1]]);
        assert_eq!(ultralight_x(&volts), on(61, true));
        let away = Pretend::default().to(&[0x04, 0x02, 0x80 | 96], &[&[0x05, 3, 36, 1, 0]]);
        assert_eq!(ultralight_x(&away), Ok(Answer::Off));
    }

    fn vaxee_level(r: &[u8]) -> Hear {
        (VAXEE.asks[0].hear)(r)
    }

    #[test]
    fn corsair_needs_two_equal_answers() {
        // Captured on a Sabre v3 Pro: 94 %, 97 % on the cable.
        let level: &[u8] = &[0x01, 0x00, 0x01, 0x02, 0x00, 0xac, 0x03, 0];
        let state: &[u8] = &[0x01, 0x00, 0x01, 0x02, 0x00, 0x02, 0x00, 0];
        let sabre = Pretend::default().to(&[0x00, 0x01, 0x01, 0x01, 0x02, 0x0f], &[level]).to(&[0x00, 0x01, 0x01, 0x01, 0x02, 0x10], &[state]);
        assert_eq!(slipstream2(&sabre), on(94, false));
        let cable: &[u8] = &[0x00, 0x00, 0x01, 0x02, 0x00, 0xca, 0x03, 0];
        assert_eq!(slipstream2_cable(&Pretend::default().to(&[0x00, 0x00, 0x01, 0x01, 0x02, 0x0f], &[cable])), on(97, false));
        let old = |level: u16, state: u8| {
            let [lo, hi] = level.to_le_bytes();
            Pretend::default().to(&[0x00, 0x09, 0x02, 0x0f], &[&[0x01, 0x02, 0x00, lo, hi, 0, 0]]).to(&[0x00, 0x09, 0x02, 0x10], &[&[0x01, 0x02, 0x00, state, 0, 0, 0]])
        };
        assert_eq!(slipstream(&old(645, 1)), on(65, true));
        assert_eq!(slipstream(&old(1000, 1)), Ok(Answer::On { level: None, charging: true }), "always 100 % while charging");
        assert_eq!(slipstream(&old(1000, 3)), on(100, true));
        assert_eq!(slipstream(&old(0, 2)), Ok(Answer::Off));
        // The mouse is away: the receiver refuses.
        let refused = Pretend::default().to(&[0x00, 0x09], &[&[0x01, 0x02, 0x05, 0, 0, 0, 0]]);
        assert_eq!(slipstream(&refused), Ok(Answer::Off));
        assert!(slipstream(&Pretend::default()).is_err());
    }

    #[test]
    fn hyperx_devices() {
        let cloud = |level: &[u8], charging: &[u8]| Pretend::default().to(&[0x66, 0x89], &[level]).to(&[0x66, 0x8a], &[charging]);
        assert_eq!(run(&cloud(&[0x66, 0x89, 0x01, 0x00, 80], &[0x66, 0x8a, 0x01, 0, 0]), &HYPERX_CLOUD3), on(80, true));
        assert_eq!(run(&cloud(&[0x66, 0x0d, 0x00, 0x01, 49], &[0x66, 0x0c, 0x00, 0, 0]), &HYPERX_CLOUD3), on(49, false));
        assert!(run(&cloud(&[0x66, 0x89, 0x00, 0x00, 80], &[0x66]), &HYPERX_CLOUD3).is_err(), "no level yet");
        for (state, charging) in [(0, false), (1, true), (2, true)] {
            let old = Pretend::default()
                .to(&kingston(0x02), &[&[0x0b, 0x00, 0xbb, 0x02, 0, 0, 0, 0x58]])
                .to(&kingston(0x03), &[&[0x0b, 0x00, 0xbb, 0x03, state, 0, 0, 0]]);
            assert_eq!(run(&old, &HYPERX_KINGSTON), on(88, charging), "state {state}");
        }
        let off = Pretend::default().to(&[0x06, 0xff, 0xbb, 0x01], &[&[0x06, 0xff, 0xbb, 0x01, 0, 0, 0, 0]]);
        assert_eq!(run(&off, &HYPERX_STINGER2), Ok(Answer::Off));
        let haste = Pretend::default().to(&[0x52, 0x01], &[&[0x53, 0x01, 0x01, 0]]).to(&[0x50, 0x02], &[&[0x51, 0x02, 71, 0]]);
        assert_eq!(run(&haste, &HYPERX_MOUSE), on(71, false));
        assert_eq!(hyperx_haste(&[0x51, 0, 0, 0, 64, 2]), Hear::Both(64, true));
    }

    #[test]
    fn other_headsets() {
        // JBL Quantum: 75 %, charging.
        let jbl = report(&[0x86, 0x00, 0xdd, 0x01, 0x00, 0x01], 16, &[(11, 0x0d), (13, 1), (15, 0x80 | 75)]);
        assert_eq!(run(&Pretend::default().to(&[0x88], &[&jbl]), &JBL_QUANTUM), on(75, true));
        assert_eq!(run(&Pretend::default().to(&[0x68], &[&[0x68, 1]]).to(&[0x49], &[&[0x49, 60]]), &JBL_OLD), on(60, false));
        assert_eq!(run(&Pretend::default().to(&[0x68], &[&[0x68, 0]]).to(&[0x49], &[&[0x49, 60]]), &JBL_OLD), Ok(Answer::Off));
        // Razer: the question, its sum, and an answer.
        let q = razer_mtk(3, 0x80, 0x21);
        assert_eq!(q[..63].iter().fold(0, |a, b| a ^ b), 0);
        let mut r = report(&[0x02, 0x00, 0x61, 0, 0, 0, 0, 0, 0x80, 0, 0x21, 0x01, 0x01, 77], 64, &[]);
        r[62] = xor(&r, 1, 62);
        assert_eq!(razer_mtk_level(&r), Hear::Level(77));
        r[13] = 78;
        assert_eq!(razer_mtk_level(&r), Hear::Not, "wrong sum");
        assert_eq!(razer_mtk_level(&q), Hear::Not, "the question, read back");
        assert_eq!(blackshark(0x41, 0x80)[62], 0x02 ^ 0x07 ^ 0x80);
        let r = report(&[0x07, 0x02, 0x41, 0, 0, 0, 0x02, 0x07, 0x80, 0x00, 72], 64, &[]);
        assert_eq!((blackshark_value(&r, 0x41, 0x80), blackshark_value(&r, 0x42, 0x80)), (Some(72), None));
        // Sony INZONE H5, captured: 36 %. Its number repeats the question's.
        assert_eq!(INZONE_H5_ASK[..14], [0x02, 0x0c, 0x01, 0x00, 0xfc, 0x08, 0x96, 0xc3, 0x41, 0x04, 0x01, 0x07, 0x00, 0xa6]);
        let mut r = report(&[0x02, 0x0e, 0x04, 0xff, 0x0b, 0x00, 0x96, 0xc3, 0x14, 0x04, 0x10, 0x2a, 0x00, 0x00, 0x24, 0xcf], 64, &[]);
        assert_eq!(inzone_h5(&r), Hear::Not, "someone else's answer");
        (r[11], r[15]) = (0x07, 0xcfu8.wrapping_sub(0x2a - 0x07));
        assert_eq!(inzone_h5(&r), Hear::Both(36, false));
        r[14] = 50;
        assert_eq!(inzone_h5(&r), Hear::Not, "wrong sum");
        let pelta = |r: &[u8]| Pretend::default().to(&[0xcc, 0x12, 0x07], &[r]);
        assert_eq!(run(&pelta(&report(&[0xcc, 0x12, 0x07, 0, 0, 0, 53], 64, &[])), &ROG_PELTA), on(53, false));
        assert_eq!(run(&pelta(&report(&[0xcc, 0xff, 0xaa], 64, &[])), &ROG_PELTA), Ok(Answer::Off));
        let a50 = report(&[0x02, 0x0c, 0x03, 0x00, 0x06, 0x00, 88, 0x00, 1], 64, &[]);
        assert_eq!(run(&Pretend::default().to(&[0x02, 0x0c], &[&a50]), &ASTRO_A50), on(88, true));
        // Audeze: the answer cut in two, after another one.
        let first = report(&[0x07, 9, 0x80, 0x05, 0x5b, 0x03, 0x00, 0xd6, 0x0c, 0x00, 0x05, 0x5d], 62, &[]);
        let second = report(&[0x07, 7, 0x80, 0x05, 0x00, 0xd6, 0x0c, 0x00, 0x00, 66], 62, &[]);
        assert_eq!(maxwell(&Pretend::default().to(&[0x06, 0x07], &[&first, &second])), on(66, false));
        assert_eq!(maxwell(&Pretend::default()), Ok(Answer::Off));
        // PlayStation Link: a level in fifteenths, two for earbuds.
        let link = |v: u8| report(&[0x82, 1, 0, v], 64, &[]);
        let elite = Pretend::default().to(&[0x82], &[&link(12)]).to(&[0xa0], &[b"\xa0PULSE Elite\0"]);
        assert_eq!(ps_link(&elite), on(80, false));
        let buds = Pretend::default().to(&[0x82], &[&link(0)]).to(&[0xa0], &[b"\xa0PULSE Explore\0"]).to(&[0xb0], &[&report(&[0xb0], 64, &[(55, 0x9f)])]);
        assert_eq!(ps_link(&buds), on(60, false));
        assert_eq!(ps_link(&Pretend::default().to(&[0x82], &[&[0x82, 0, 0, 0]])), Ok(Answer::Off));
    }

    #[test]
    fn logitech_centurion() {
        // The receiver's bridge is at 3, the headset's battery at 5.
        let headset = |head: &'static [u8], answers: &[&[u8]]| {
            let frame = |payload: &[u8]| [head, &[payload.len() as u8 + 1, 0], payload].concat();
            let replies: Vec<Vec<u8>> = answers.iter().map(|a| frame(a)).collect();
            let replies: Vec<&[u8]> = replies.iter().map(Vec::as_slice).collect();
            Pretend::default()
                .to(&frame(&[0x00, 0x0b, 0x00, 0x03]), &[&frame(&[0x00, 0x01, 0x07]), &frame(&[0x00, 0x0b, 0x03])])
                .to(&frame(&[0x03, 0x11, 0x00, 0x05, 0x00, 0x00, 0x0b, 0x01, 0x04]), &[&frame(&[0x03, 0x11]), &frame(&[0x03, 0x10, 0, 6, 0, 0x00, 0x0b, 0x05])])
                .to(&frame(&[0x03, 0x11, 0x00, 0x03, 0x00, 0x05, 0x0b]), &replies)
        };
        let level: &[u8] = &[0x03, 0x10, 0, 6, 0, 0x05, 0x0b, 80, 0, 1];
        // G HUB's own answer, just before, isn't ours.
        let ghub: &[u8] = &[0x03, 0x10, 0, 6, 0, 0x05, 0x01, 12, 0, 0];
        assert_eq!(pro_x_2(&headset(&[0x51], &[&[0x03, 0x11], ghub, level])), on(80, true));
        assert_eq!(centurion_prefixed(&headset(&[0x50, 0x23], &[level])), on(80, true));
        assert_eq!(centurion_prefixed(&headset(&[0x51], &[level])), on(80, true));
        // Passed on, never answered: the headset is off. So is a refusal.
        assert_eq!(pro_x_2(&headset(&[0x51], &[&[0x03, 0x11]])), Ok(Answer::Off));
        assert_eq!(pro_x_2(&headset(&[0x51], &[&[0xff, 0x03, 0x11, 0x05]])), Ok(Answer::Off));
        // Older firmware: one fixed question.
        let fixed = report(&[0x51, 0x0b], 64, &[(8, 0x04), (10, 64), (12, 0x02)]);
        assert_eq!(pro_x_2(&Pretend::default().to(&[0x51, 0x08], &[&[0x51, 0x03, 0, 0], &fixed])), on(64, true));
        assert!(pro_x_2(&Pretend::default()).is_err());
    }

    #[test]
    fn endgame_answers_elsewhere() {
        // Report 09, summed to 55 like the question.
        let says = |cmd: u8, values: &[u8]| {
            let mut r = report(&[0x09, cmd, 0, 0, 0, values.len() as u8], 17, &[]);
            r[6..6 + values.len()].copy_from_slice(values);
            r[16] = 0x55u8.wrapping_sub(r.iter().fold(0u8, |a, b| a.wrapping_add(*b)));
            r
        };
        let mouse = |power: &[u8], link: u8| Pretend::default().to(&[0x08, 0x04], &[&says(0x03, &[1]), &says(0x04, power)]).to(&[0x08, 0x03], &[&says(0x03, &[link])]);
        assert_eq!(endgame_we(&mouse(&[90, 0], 1)), on(90, false));
        assert_eq!(endgame_we(&mouse(&[90, 1], 0)), on(90, true), "the link drops while it charges");
        assert_eq!(endgame_we(&mouse(&[90, 0], 0)), Ok(Answer::Off), "a level kept by the receiver");
        assert!(endgame_we(&mouse(&[101, 0], 1)).is_err());
        assert!(endgame_we(&Pretend::default()).is_err());
        // Asked on one collection, heard on the other.
        struct Ask<'a>(&'a Pretend);
        impl Wire for Ask<'_> {
            fn clear(&self) {}
            fn send(&self, r: &[u8]) -> Result<(), String> {
                self.0.send(r)
            }
            fn read(&self, _: u64) -> Result<Option<Vec<u8>>, String> {
                Err("nothing comes here".into())
            }
            fn set_feature(&self, r: &[u8]) -> Result<(), String> {
                self.0.set_feature(r)
            }
            fn get_feature(&self, _: u8, _: usize) -> Result<Vec<u8>, String> {
                Err("nothing comes here".into())
            }
            fn get_input(&self, _: u8, _: usize) -> Result<Vec<u8>, String> {
                Err("nothing comes here".into())
            }
            fn pause(&self, _: u64) {}
        }
        struct Hears<'a>(&'a Pretend);
        impl Wire for Hears<'_> {
            fn clear(&self) {
                self.0.clear();
            }
            fn send(&self, _: &[u8]) -> Result<(), String> {
                Err("nothing goes here".into())
            }
            fn read(&self, ms: u64) -> Result<Option<Vec<u8>>, String> {
                self.0.read(ms)
            }
            fn set_feature(&self, r: &[u8]) -> Result<(), String> {
                self.send(r)
            }
            fn get_feature(&self, id: u8, len: usize) -> Result<Vec<u8>, String> {
                self.0.get_feature(id, len)
            }
            fn get_input(&self, id: u8, len: usize) -> Result<Vec<u8>, String> {
                self.0.get_input(id, len)
            }
            fn pause(&self, _: u64) {}
        }
        let mouse = mouse(&[55, 0], 1);
        assert_eq!(endgame_we(&Pair { ask: Ask(&mouse), hear: Hears(&mouse) }), on(55, false));
    }

    #[test]
    fn mchose_devices() {
        // Captured on an A7 V2 Pro: 85 % on battery, then on its cable.
        let battery: &[u8] = &[0x11, 0xf9, 0xc8, 0xc7, 0xe7, 0xbf, 0xfa, 0xd5, 0xfd, 0xfb, 0xf6, 0xaa, 0xff, 0xa8, 0xff, 0xff];
        let cable: &[u8] = &[0x11, 0xf9, 0xc8, 0xc7, 0xe7, 0xbf, 0xfa, 0xd5, 0xfd, 0xfb, 0xff, 0xaa, 0xfe, 0xaa, 0xff, 0xff];
        let mouse = |r: &[u8], recipe| run(&Pretend::default().to(&[0x11, 0xf9], &[&MCHOSE_11, r]), recipe);
        assert_eq!(mouse(battery, &MCHOSE_MOUSE), on(85, false));
        assert_eq!(mouse(cable, &MCHOSE_MOUSE_CABLE), on(85, true));
        assert!(mouse(&[0; 21], &MCHOSE_MOUSE).is_err(), "asleep: zeros");
        // The L7 Ultra+ behind its receiver, linked at 81 %, then not.
        let l7 = |flags: u8| [0x37, 0x38, 0x16, 0x40, 0x22, 0x05, 0x05, 0x00, flags, 0x51, 0x00].iter().map(|b| !b).collect::<Vec<u8>>();
        let l7 = |flags| [&[0x12, 0xf9][..], &l7(flags)].concat();
        assert_eq!(mchose_mouse(&l7(0x09), false), Hear::Both(81, false));
        assert_eq!(mchose_mouse(&l7(0x01), false), Hear::Off);
        assert_eq!(mchose_mouse(&l7(0x01), true), Hear::Both(81, false));
        // The K7 V2 Ultra+.
        let hub = |level: u8, charging: u8| {
            let mut r = report(&[0x4d, 0x01, 0x01, 0x10, 0x00, 0x09, 0x00, 0x00, 0x37, 0x38], 64, &[(19, charging), (20, level)]);
            r[24] = xor(&r, 2, 24);
            r
        };
        let k7 = |r: &[u8]| run(&Pretend::default().to(&[0x4d], &[&[0x4d, 0x01, 0x01, 0x00, 0x00, 0x07], r]), &MCHOSE_HUB);
        assert_eq!(k7(&hub(85, 0)), on(85, false));
        assert_eq!(k7(&hub(25, 1)), on(25, true));
        assert_eq!(k7(&hub(0, 0)), Ok(Answer::Off));
        let mut wrong = hub(85, 0);
        wrong[20] = 84;
        assert!(k7(&wrong).is_err());
        // Captured on a G7, then on its cable.
        assert_eq!((MCHOSE_G7.asks[0].hear)(&[0xaa, 0x30, 0xa5, 0x0b, 0x0a, 1, 1, 1, 0x2e, 0, 0, 0]), Hear::Both(46, false));
        assert_eq!((MCHOSE_G7.asks[0].hear)(&[0xaa, 0x30, 0xa5, 0x3c, 0x0a, 1, 1, 1, 0x2e, 1, 0, 0]), Hear::Both(46, true));
        // Captured on an X9, a V9 Pro and an R9.
        assert_eq!(blk(&[0x55, 0x65, 0x28, 0x02]), Hear::Both(40, false));
        assert_eq!(blk(&[0x55, 0x65, 0x50, 0x00]), Hear::Both(80, true));
        assert_eq!(blk(&[0x55, 0x65, 0x28, 0x1a]), Hear::Off);
        assert_eq!(blk(&[0x55, 0x65, 0x01]), Hear::Not);
        let r9: &[u8] = &[0x55, 0xaa, 0x01, 0x01, 0x03, 0x00, 0x01, 0x0b, 0x01, 0x2c, 0x25];
        assert_eq!(mchose_audio(r9), Hear::Both(44, false));
        assert_eq!(mchose_audio(&[&r9[..9], &[0x2d, 0x25]].concat()), Hear::Not, "wrong sum");
        // A V9 that only knows the second question.
        let v9 = Pretend::default().to(&[0x55, 0x65, 0x01], &[&[0x55, 0x65, 46, 2]]);
        assert_eq!(run(&v9, &MCHOSE_V9), on(46, false));
    }

    #[test]
    fn jabra_and_plantronics() {
        let link = |r: &[u8]| run(&Pretend::default().to(&[0x05, 0x04], &[r]), &JABRA);
        assert_eq!(link(&report(&[0x05, 0x00, 0x04, GN_US, 0xc8, 0x12, 0x02, 0x00, 64], 64, &[])), on(64, false));
        assert_eq!(link(&report(&[0x05, 0x00, 0x04, GN_US, 0xc8, 0x12, 0x02, 0x01, 64], 64, &[])), on(64, true));
        assert_eq!(link(&report(&[0x05, 0x00, 0x04, GN_US, 0xc6, 0xfe, 0x02], 64, &[])), Ok(Answer::Off));
        assert!(link(&report(&[0x05, 0x00, 0x04, 0x07, 0xc8, 0x12, 0x02, 0x00, 64], 64, &[])).is_err(), "another app's");
        let hello = |from: u8| report(&[0x07, 0x01, 0x01, 0x10, 0x07, from, 0, 0, 0x08, 0x01, 0x02], 64, &[]);
        let to = |a: u8| [0x07, 0x01, 0x01, 0x10, 0x07, a];
        let adapter = || Pretend::default().to(&to(0x00), &[&hello(0x00)]);
        let battery = |values: &[u8]| [&[0x07, 0x01, 0x01, 0x10, 0x0a, 0x02, 0, 0, 0x03, 0x0a, 0x1a], values].concat();
        let headset = |values: &[u8]| adapter().to(&to(0x20), &[&hello(0x02)]).to(&[0x07, 0x01, 0x01, 0x10, 0x06, 0x20], &[&battery(values)]);
        assert_eq!(bt600(&headset(&[8, 11, 0, 0, 0])), on(80, false));
        assert_eq!(bt600(&headset(&[10, 11, 1, 0, 0])), on(100, true));
        assert!(bt600(&headset(&[11, 11, 0, 0, 0])).is_err());
        assert_eq!(bt600(&adapter()), Ok(Answer::Off));
        assert!(bt600(&Pretend::default()).is_err());
    }

    #[test]
    fn more_keyboards() {
        let sonix = |r: &[u8]| run(&Pretend::default().to(&[0x00, 0x20, 0x01], &[&SONIX_BATTERY[1..], r]), &SONIX);
        assert_eq!(sonix(&report(&[0x20, 0x01, 0x00, 33], 32, &[])), on(33, false));
        assert_eq!(sonix(&report(&[0x20, 0x01, 0x00, 0, 1], 32, &[])), Ok(Answer::Off));
        let info = report(&[0x55, 0x10, 0x18], 32, &[(25, 71), (26, 2)]);
        assert_eq!(hfd(&info), Hear::Both(71, true));
        assert_eq!(hfd(&[&[0][..], &info].concat()), Hear::Both(71, true), "with its report id");
        assert_eq!((WEIKAV_NUT75.asks[0].hear)(&info), Hear::Both(71, false));
        let mut hero = report(&[0x09, 0x87, 0, 0, 0x01, 0, 0x02, 60, 0x10], 64, &[]);
        hero[63] = 0xff - hero.iter().fold(0u8, |a, b| a.wrapping_add(*b));
        assert_eq!(run(&Pretend::default().to(&HERO68, &[&HERO68, &hero]), &AULA_HERO68), on(60, true));
        assert_eq!(HERO68[63], 0xff - HERO68[..63].iter().sum::<u8>());
        // Captured on a Strix Scope RX TKL: 71 %, then 68 % charging.
        assert_eq!(rog_keyboard(&[0x12, 0x01, 0, 0, 0, 0x47, 0x04, 1, 0, 0x0a, 0x47, 0x81]), Hear::Both(71, false));
        assert_eq!(rog_keyboard(&[0x12, 0x01, 0, 0, 0, 0x44, 0x04, 1, 1, 0x0a, 0x44, 0x61]), Hear::Both(68, true));
        assert_eq!(rog_keyboard(&[0x12, 0x01, 0, 0, 0, 5, 0x02, 1, 0, 0x14, 52, 0]), Hear::Both(52, false), "a Falchion's gauge");
        assert_eq!(rog_keyboard(&report(&[0xff, 0xaa], 64, &[])), Hear::Off);
        let omni = report(&[0x02, 0x12, 0x01, 0, 0, 0, 90], 64, &[]);
        assert_eq!(run(&Pretend::default().to(&[0x02, 0x12, 0x01], &[&omni]), &ROG_KEYBOARD_OMNI), on(90, false));
        assert_eq!(run(&Pretend::default().to(&[0x02, 0x12, 0x01], &[&report(&[0x02, 0x12, 0x01], 65, &[(63, 1)])]), &ROG_KEYBOARD_OMNI), Ok(Answer::Off));
    }

    #[test]
    fn keychron_keyboards() {
        let paired = |pid: u16, there: u8| {
            let [lo, hi] = pid.to_le_bytes();
            report(&[0xb2, 3, 0x34, 0x34, 0x32, 0xd0, 1, 0x34, 0x34, lo, hi, there], 32, &[])
        };
        let link = |pid, there, answers: &[&[u8]]| Pretend::default().to(&[0x00, 0xb2], &[&paired(pid, there)]).to(&[0x00, 0xa4], answers);
        // A K5 Max with the added command: 52 %, 3743 mV, next to a mouse.
        let k5 = report(&[0xa4, 52, 0x9f, 0x0e, 0], 32, &[]);
        assert_eq!(run(&link(0x0a50, 1, &[&k5]), &KEYCHRON_KEYBOARD), on(52, false));
        assert_eq!(keychron_keyboard(&report(&[0xa4, 52, 0x9f, 0x0e, 1], 32, &[])), Hear::Both(52, true));
        // Asleep, or only a mouse: the keyboard isn't asked.
        for (pid, there) in [(0x0a50, 0), (0xd03f, 1)] {
            let w = link(pid, there, &[&k5]);
            assert_eq!(run(&w, &KEYCHRON_KEYBOARD), Ok(Answer::Off));
            assert_eq!(w.asked.borrow().len(), 1);
        }
        // Keychron's own firmware: silence through the receiver, FF on the cable.
        assert_eq!(run(&link(0x0a50, 1, &[]), &KEYCHRON_KEYBOARD), Ok(Answer::Off));
        let stock = Pretend::default().to(&[0x00, 0xa4], &[&report(&[0xff], 32, &[])]);
        assert!(run(&stock, &KEYCHRON_KEYBOARD_CABLE).is_err());
        // The Q6 Ultra; its own firmware gives the question back.
        let ultra = |r: &[u8]| run(&Pretend::default().to(&[0x00, 0xb2], &[&paired(0x1260, 1)]).to(&[0x00, 0xa7, 0x31], &[r]), &KEYCHRON_ULTRA);
        assert_eq!(ultra(&report(&[0xa7, 0x31, 66, 1], 32, &[])), on(66, true));
        assert_eq!(ultra(&report(&[0xa7, 0x31], 32, &[])), Ok(Answer::Off));
    }

    #[test]
    fn controllers() {
        let hear = |recipe: &Recipe, r: &[u8]| (recipe.asks[recipe.asks.len() - 1].hear)(r);
        assert_eq!(hear(&RAIKIRI2, &report(&[0xb0, 0x12, 0x04, 0, 0, 69], 64, &[(10, 1)])), Hear::Both(69, true));
        let vader = |state: u8| {
            let chip = report(&[0x5a, 0xa5, 0x07], 32, &[]);
            let info = report(&[0x03, 0x5a, 0xa5, 0x01], 32, &[(6, 133), (12, state)]);
            (chip, info)
        };
        let (chip, info) = vader(0x14);
        let device = Pretend::default().to(&[0x00, 0x5a, 0xa5, 0x07], &[&chip]).to(&[0x00, 0x5a, 0xa5, 0x01], &[&chip, &info]);
        assert_eq!(run(&device, &FLYDIGI_VADER5), on(80, true));
        assert_eq!(hear(&FLYDIGI_APEX5, &vader(0x00).1), Hear::Both(1, false), "the last fifth");
        assert_eq!(hear(&FLYDIGI_APEX5, &report(&[0x5a, 0xa5, 0x01], 32, &[(5, 1), (11, 3)])), Hear::Not, "another model");
        assert_eq!(hear(&FLYDIGI_VADER5, &vader(0x46).1), Hear::Not);
        assert_eq!(hear(&GAMESIR_G7, &report(&[0x12], 64, &[(35, 1), (36, 86)])), Hear::Both(86, true));
        assert_eq!(hear(&GAMESIR_G7, &report(&[0x12], 64, &[])), Hear::Not, "empty at first");
        assert_eq!(hear(&GAMESIR_NOVA, &report(&[0x01], 64, &[(18, 0xff)])), Hear::Charging(true));
        assert_eq!(hear(&GAMESIR_NOVA, &report(&[0x01], 64, &[(18, 64)])), Hear::Both(64, false));
        assert_eq!(hear(&GAMESIR_NOVA, &report(&[0xf4, 0x00], 64, &[(18, 64)])), Hear::Not);
        assert_eq!(hear(&GAMESIR_VISION, &report(&[0x01], 64, &[(18, 0x80 | 64)])), Hear::Both(64, true));
        assert_eq!(hear(&GAMESIR_CYCLONE3, &report(&[0x20, 0x00, 0x23], 64, &[(21, 40), (22, 1)])), Hear::Both(40, true));
        assert_eq!(hear(&GAMESIR_NOVA_PRO, &report(&[0x06, 14, 0x0a, 0x01], 64, &[(13, 96)])), Hear::Both(96, false));
        // Captured on a KP40D: 88 %. Without 50 or 51 it's something else.
        assert_eq!(hear(&BEITONG_KP40D, &report(&[0x02, 0x15, 0x58, 0, 0x50, 1], 64, &[])), Hear::Both(88, false));
        assert_eq!(hear(&BEITONG_KP40D, &report(&[0x02, 0x15, 0x58, 0, 0, 1], 64, &[])), Hear::Not);
        assert_eq!(hear(&BEITONG_KP70, &report(&[0x02, 0x15, 77, 0, 1], 64, &[])), Hear::Both(77, true));
        // 0x15 goes out as AD, so AD comes back as 15.
        assert_eq!(kp20(0xad), 0x15);
        assert_eq!(hear(&BEITONG_KP20, &report(&[0x02, 0xad, 0x1c, 0x08, 0x09], 64, &[])), Hear::Both(0x44, true));
        // Captured on a LeadJoy Saber Plus: 77 %.
        let saber = [
            0xa5, 0x1a, 0xcc, 0x83, 0xa1, 0x63, 0x0e, 0xa1, 0x65, 0x00, 0xa1, 0x72, 0x83, 0xa2, 0x6d, 0x62, 0x4d, 0xa2, 0x73, 0x62, 0x00, 0xa2, 0x63, 0x73,
            0x00, 0x69,
        ];
        assert_eq!(leadjoy(&report(&saber, 64, &[])), Hear::Both(77, false));
        assert_eq!(leadjoy(&report(&saber, 64, &[(16, 0x4e)])), Hear::Not, "wrong sum");
        assert_eq!(leadjoy(&saber[..20]), Hear::Not);
        // 8BitDo: only heard, never asked.
        let pro3 = Pretend::default();
        pro3.queue.borrow_mut().push_back(report(&[0x04], 34, &[(14, 0x80 | 92)]));
        assert_eq!(eightbitdo(&report(&[0x04], 34, &[(14, 0x80 | 92)])), Hear::Both(92, true));
        assert_eq!(eightbitdo(&report(&[0x01], 12, &[])), Hear::Not, "the short report");
        assert_eq!(hear(&EIGHTBITDO_ULTIMATE2, &report(&[0x01], 34, &[(14, 92)])), Hear::Level(92));
        let _ = run(&pro3, &EIGHTBITDO);
        assert!(pro3.asked.borrow().is_empty());
    }

    #[test]
    fn small_brands() {
        // The S9 Pro's receiver, captured: 5D is 93 %.
        let answer = |number: u8, v: u8| report(&[0x03, 0x00, 0x00, 0x02, number, 0x01, v], 64, &[]);
        let s9 = |link: u8| Pretend::default().to(&[0x03, 0x97], &[&answer(0, link)]).to(&[0x03, 0x22], &[&answer(0, link), &answer(2, 0x5d)]);
        assert_eq!(run(&s9(1), &EWEADN), on(93, false));
        assert_eq!(run(&s9(0), &EWEADN), Ok(Answer::Off));
        assert_eq!((BEIYING.asks[0].hear)(&answer(2, 0x80 | 40)), Hear::Both(40, true));
        for (q, sum) in [([0x50u8, 0, 0, 0x47, 0], 0x97u8), ([0x50, 0, 2, 0x4f, 0x81], 0x22)] {
            assert_eq!(q.iter().fold(0u8, |a, b| a.wrapping_add(*b)), sum);
        }
        let hear = |recipe: &Recipe, r: &[u8]| (recipe.asks[0].hear)(r);
        assert_eq!(hear(&RAIGOR, &[0xb5, 0x05, 0x94, 0x04, 0x35, 0x09, 0x40, 0x38]), Hear::Level(64));
        assert_eq!(hear(&RAIGOR, &[0xb5, 0x05, 0x90, 0x04, 0x35, 0x09, 0x40, 0x38]), Hear::Not);
        assert_eq!(hear(&MACHENIKE_L7, &report(&[0x51, 0x06, 0, 0, 0x8a, 0x24, 0x4e, 0xff, 0, 0, 8, 55, 1], 21, &[])), Hear::Both(55, true));
        assert_eq!(hear(&MACHENIKE_L7, &report(&[0x51, 0x06, 0, 0, 0x8a, 0x24, 0x4e, 0xff, 0, 0, 0, 55], 21, &[])), Hear::Off);
        assert_eq!(hear(&MOTOSPEED, &report(&[0xb4], 21, &[(20, 0x80 | 30)])), Hear::Both(30, true));
        assert_eq!(hear(&ICARUS, &report(&[0x06, 0x05, 0x26], 64, &[(13, 81)])), Hear::Level(81));
        assert_eq!(hear(&THUNDEROBOT, &report(&[0xa1, 0x02], 64, &[(20, 2), (21, 0x25), (22, 73)])), Hear::Level(73));
        assert_eq!(hear(&ZEBRONICS, &[0x06, 0x00, 0x02, 0x00, 0x11, 66, 1, 1]), Hear::Level(66));
        let mg6 = |flags: u8| report(&[0x01, 0x01, 0x02, flags, 0x10, 0x0f, 0, 48], 64, &[]);
        assert_eq!((hear(&RK_MG6, &mg6(0x11)), hear(&RK_MG6, &mg6(0x01))), (Hear::Both(48, false), Hear::Off));
    }

    #[test]
    fn mice_that_tell_by_themselves() {
        assert_eq!(announced(0xfa60, &[0x03, 0x55, 0x40, 0x01, 64]), Some((64, false)));
        assert_eq!(announced(0xfa60, &[0x03, 0x55, 0x40, 0x03, 64]), Some((64, true)));
        assert_eq!(announced(0xfa60, &[0x03, 0x10, 0x40, 0x01, 7]), Some((70, false)), "counts in tens");
        assert_eq!(announced(0xfa60, &[0x03, 0x00, 0x40, 0x70, 0]), Some((75, false)), "four steps");
        assert_eq!(announced(0xfa65, &[0x03, 0x30, 0x40, 0x02, 95]), Some((100, true)));
        for other in [&[0x03, 0x55, 0x41, 0x04, 64][..], &[0x03, 0x55, 0x40, 0x01, 200], &[0x03, 0x55, 0x40, 0x01, 0], &[0x01, 0, 0, 5, 0], &[]] {
            assert_eq!(announced(0xfa60, other), None, "{other:02x?}");
        }
        let start = Instant::now();
        let at = |s: u64| start + Duration::from_secs(s);
        let mut h = Heard::default();
        assert_eq!(h.answer(at(0)), None);
        h.note(0xfa60, &[0x03, 0x55, 0x40, 0x01, 100], at(1));
        assert_eq!(h.answer(at(1)), None, "the first one can be wrong");
        h.note(0xfa60, &[0x03, 0x55, 0x40, 0x01, 42], at(3));
        h.note(0xfa60, &[], at(4));
        h.note(0xfa60, &[0x03, 0x55, 0x40, 0x01, 42], at(5));
        assert_eq!(h.answer(at(6)).ok_or(String::new()), on(42, false));
        assert_eq!(announced_name(0xfa60, h.model), Some("Attack Shark X11"));
        assert_eq!(h.answer(at(70)), Some(Answer::Off));
    }

    #[test]
    fn silence_and_zero() {
        assert!(run(&Pretend::default(), &NZXT).is_err());
        assert_eq!(finish(Some(0), false), Answer::Off);
        assert_eq!(finish(Some(0), true), Answer::On { level: None, charging: true });
        // The question read back isn't an answer.
        let echo = Pretend::default().to(&[0x00, 0x51], &[&[0x51, 0, 0, 0, 0, 0]]);
        assert!(run(&echo, &HYPERX_HASTE).is_err());
    }

    /// "0e a5 0b", without the zeros at the end.
    fn hex(r: &[u8]) -> String {
        if r.is_empty() {
            return "nothing".into();
        }
        let end = r.iter().rposition(|b| *b != 0).map_or(1, |i| i + 1);
        r[..end].iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" ")
    }

    /// Every fixed question that can be sent. Adding one here means checking
    /// that it only asks: see "Devices are only read" in CONTRIBUTING.md.
    #[test]
    fn only_known_questions() {
        let mut sent: Vec<String> = Vec::new();
        for m in models() {
            let Proto::Recipe(r) = m.proto else { continue };
            assert!(!r.asks.is_empty(), "{}", m.name);
            for a in r.asks {
                assert!((!a.req.is_empty() || a.way == Way::Hear) && a.req.len() <= 65, "{}", m.name);
                let line = format!("{:?} {}", a.way, hex(a.req));
                if !sent.contains(&line) {
                    sent.push(line);
                }
            }
        }
        sent.sort();
        assert_eq!(sent, QUESTIONS, "{sent:#?}");
    }

    /// The same for the conversations: each one is played to its end, and
    /// everything it sent has to be listed here.
    #[test]
    fn only_known_conversations() {
        // The two answers a Corsair device gives: 64.5 %, on battery.
        let corsair = |ask: &[u8], head: &[u8]| {
            let to = |p| [ask, &[p]].concat();
            let says = |v: u16| [head, &v.to_le_bytes(), &[0, 0]].concat();
            Pretend::default().to(&to(0x0f), &[&says(645)]).to(&to(0x10), &[&says(2)])
        };
        // A headset behind bridge 3, its battery at 5.
        let centurion = |head: &'static [u8]| {
            let frame = |payload: &[u8]| [head, &[payload.len() as u8 + 1, 0], payload].concat();
            Pretend::default()
                .to(&frame(&[0x00, 0x0b, 0x00, 0x03]), &[&frame(&[0x00, 0x0b, 0x03])])
                .to(&frame(&[0x03, 0x11, 0x00, 0x05, 0x00, 0x00, 0x0b, 0x01, 0x04]), &[&frame(&[0x03, 0x10, 0, 6, 0, 0x00, 0x0b, 0x05])])
                .to(&frame(&[0x03, 0x11, 0x00, 0x03, 0x00, 0x05, 0x0b]), &[&frame(&[0x03, 0x10, 0, 6, 0, 0x05, 0x0b, 80, 0, 0])])
        };
        let level = report(&[0x07, 9, 0x80, 0x05, 0x5d, 0x05, 0x00, 0xd6, 0x0c, 0x00, 0x00, 66], 62, &[]);
        let buds = Pretend::default()
            .to(&[0x82], &[&report(&[0x82, 1], 64, &[])])
            .to(&[0xa0], &[b"\xa0PULSE Explore\0"])
            .to(&[0xb0], &[&report(&[0xb0], 64, &[(55, 0x99)])]);
        let silent = Pretend::default;
        #[rustfmt::skip]
        let talks: Vec<(Talk, Pretend, &[&str])> = vec![
            (slipstream, corsair(&[0x00, 0x09, 0x02], &[0x01, 0x02, 0x00]), &["00 09 02 0f", "00 09 02 10"]),
            (slipstream_cable, corsair(&[0x00, 0x08, 0x02], &[0x00, 0x02, 0x00]), &["00 08 02 0f", "00 08 02 10"]),
            (slipstream2, corsair(&[0x00, 0x01, 0x01, 0x01, 0x02], &[0x01, 0, 0x01, 0x02, 0]), &["00 01 01 01 02 0f", "00 01 01 01 02 10"]),
            (slipstream2_cable, corsair(&[0x00, 0x00, 0x01, 0x01, 0x02], &[0x00, 0, 0x01, 0x02, 0]), &["00 00 01 01 02 0f", "00 00 01 01 02 10"]),
            (vanguard_cable, corsair(&[0x00, 0x00, 0x01, 0x00, 0x02], &[0x00, 0, 0x01, 0x02, 0]), &["00 00 01 00 02 0f", "00 00 01 00 02 10"]),
            (pro_x_2, centurion(&[0x51]), &["51 05 00 00 0b 00 03", "51 0a 00 03 11 00 05 00 00 0b 01 04", "51 08 00 03 11 00 03 00 05 0b"]),
            (pro_x_2, silent(), &["51 05 00 00 0b 00 03", "51 08 00 03 1a 00 03 00 04 0a"]),
            (centurion_prefixed, centurion(&[0x50, 0x23]), &["50 23 05 00 00 0b 00 03", "50 23 0a 00 03 11 00 05 00 00 0b 01 04", "50 23 08 00 03 11 00 03 00 05 0b"]),
            (centurion_prefixed, silent(), &["50 23 05 00 00 0b 00 03", "51 05 00 00 0b 00 03"]),
            (maxwell, silent().to(&[0x06, 0x07], &[&level]), &["06 07 80 05 5a 03 00 d6 0c"]),
            (ultralight_x, silent(), &["04 02 95", "04 02 e0"]),
            (starlight_x, silent(), &["01 02 b9", "01 02 e0"]),
            (ps_link, buds, &["82", "a0", "b0"]),
            (endgame_we, silent().to(&[0x08, 0x04], &[&report(&[0x09, 0x04, 0, 0, 0, 2, 50], 17, &[(16, 0x14)])]),
                &["08 04 00 00 00 00 00 00 00 00 00 00 00 00 00 00 49", "08 03 00 00 00 00 00 00 00 00 00 00 00 00 00 00 4a"]),
            (bt600, silent().to(&[0x07, 0x01, 0x01, 0x10, 0x07, 0x20], &[&[0x07, 0x01, 0x01, 0x10, 0x07, 0x02, 0, 0, 0x08, 0x01, 0x02]]),
                &["06 01", "07 01 01 10 07 00 00 00 01 01 02", "07 01 01 10 07 20 00 00 01 01 02", "07 01 01 10 06 20 00 00 02 0a 1a"]),
        ];
        for m in models() {
            let (Proto::Talk { ask, .. } | Proto::Split { ask, .. }) = m.proto else { continue };
            assert!(talks.iter().any(|(t, ..)| std::ptr::fn_addr_eq(*t, ask)), "{} isn't played here", m.name);
        }
        for (i, (talk, device, known)) in talks.iter().enumerate() {
            let answer = talk(device);
            let mut sent: Vec<String> = Vec::new();
            for line in device.asked.borrow().iter().map(|r| hex(r)) {
                if !sent.contains(&line) {
                    sent.push(line);
                }
            }
            assert_eq!(sent, *known, "conversation {i}: {answer:?}");
        }
    }

    const QUESTIONS: &[&str] = &[
        "Feature(0) 00 00 00 00 02 00 83",
        "Feature(0) 00 00 00 02 02 00 83",
        "Feature(0) 00 00 02 8f",
        "Feature(0) 00 00 02 8f 01",
        "Feature(14) 0e a5 0b 01 01",
        "Feature(14) 0e a5 10 01 01",
        "Feature(17) 11 f9 ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff",
        "Feature(18) 12 f9 ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff",
        "Feature(3) 03 22 50 00 02 4f 81",
        "Feature(3) 03 97 50 00 00 47",
        "Feature(5) 00 f7",
        "Feature(5) 05 15 00 00 01",
        "Feature(6) 06 11 00 00 01",
        "Feature(6) 06 12 00 00 01",
        "Feature(6) 06 13 00 00 01",
        "Feature(7) 07 00 41 00 00 00 02 07 80 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 85",
        "Feature(7) 07 00 42 00 00 00 02 07 84 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 81",
        "Feature(81) 51 06",
        "FeatureIn 00 0e a1",
        "FeatureIn 66 89",
        "FeatureIn 66 8a",
        "FeatureIn 88 00 dd 01 00 01 00 02 00 0d",
        "FeatureIn b3 06",
        "Get 06",
        "Get 49",
        "Get 68",
        "Hear nothing",
        "Out 00 01 01",
        "Out 00 01 01 02 01",
        "Out 00 08 00 07",
        "Out 00 0c",
        "Out 00 12 01",
        "Out 00 12 07",
        "Out 00 20 00 04 24",
        "Out 00 20 01 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 21",
        "Out 00 46 81",
        "Out 00 51",
        "Out 00 55 30 a5 0b 2e 01 01 01",
        "Out 00 5a a5 01 02",
        "Out 00 5a a5 07",
        "Out 00 90 0a",
        "Out 00 a4",
        "Out 00 a5 08 cc 81 a1 63 0e 0c",
        "Out 00 a7 31",
        "Out 00 aa 10",
        "Out 00 aa 10 18",
        "Out 00 aa 10 38 00 00 00 01",
        "Out 00 b2",
        "Out 02 00 61 00 00 00 04 00 00 00 21 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 46",
        "Out 02 00 61 00 00 00 04 00 00 80 21 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 c6",
        "Out 02 00 62 00 00 00 04 00 00 00 2a 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 4e",
        "Out 02 00 62 00 00 00 04 00 00 80 2a 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 ce",
        "Out 02 0c 01 00 fc 08 96 c3 41 04 01 07 00 a6",
        "Out 02 0c 01 00 fc 08 96 c3 41 06 01 01 00 a2",
        "Out 02 0c 03 00 06 0c",
        "Out 02 12 01",
        "Out 02 15",
        "Out 02 ad",
        "Out 03 5a a5 01 02",
        "Out 03 5a a5 07",
        "Out 04 00 00 1a",
        "Out 04 32 00 1a 18",
        "Out 04 52 00 1a 38",
        "Out 05 04 00 2b 46 12 02",
        "Out 05 08 00 2b 46 12 02",
        "Out 06 00 02 00 9a 00 00 68 4a 8e 0a 00 00 00 bb 02",
        "Out 06 00 02 00 9a 00 00 68 4a 8e 0a 00 00 00 bb 03",
        "Out 06 05",
        "Out 06 ff bb 01",
        "Out 06 ff bb 02",
        "Out 06 ff bb 03",
        "Out 07 03 0a 01",
        "Out 08 03 00 00 00 00 00 00 00 00 00 00 00 00 00 00 4a",
        "Out 08 04 00 00 00 00 00 00 00 00 00 00 00 00 00 00 49",
        "Out 09 87 00 00 01 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 6e",
        "Out 0f 0b",
        "Out 13 4a 01 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 5e",
        "Out 4d 01 01 00 00 09 00 00 08",
        "Out 4e 02 81 00 b0",
        "Out 50 02",
        "Out 50 23 0b 00 03 1a 00 03 00 07 0a",
        "Out 52 01",
        "Out 55 65 01",
        "Out 55 aa 01 00 01 00 01 0b",
        "Out 66 89",
        "Out 66 8a",
        "Out a0 02",
        "Out b0 12 04",
        "Out b3 06",
        "Out b5 05",
        "Out b5 06",
        "Out cc 12 07",
        "Out cc 12 08",
    ];

    /// A device (or something posing as one) can answer anything: every
    /// recipe has to cope, without a crash and with a level up to 100.
    #[test]
    fn any_answer_is_survived() {
        struct Noise(std::cell::Cell<u64>, Vec<u8>, std::cell::Cell<u32>);
        impl Noise {
            fn next(&self) -> u64 {
                // xorshift: the same noise at every run.
                let mut x = self.0.get();
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                self.0.set(x);
                x
            }
            fn report(&self, head: &[u8]) -> Vec<u8> {
                let len = (self.next() % 80) as usize;
                let mut r: Vec<u8> = (0..len).map(|_| if self.next() % 3 == 0 { (self.next() % 4) as u8 } else { self.next() as u8 }).collect();
                // Often starts as an answer would.
                let n = (self.next() % 10) as usize;
                for (a, b) in r.iter_mut().zip(head).take(n) {
                    *a = *b;
                }
                r
            }
        }
        impl Wire for Noise {
            fn clear(&self) {}
            fn send(&self, _: &[u8]) -> Result<(), String> {
                self.2.set(0);
                Ok(())
            }
            fn read(&self, _: u64) -> Result<Option<Vec<u8>>, String> {
                self.2.set(self.2.get() + 1);
                Ok((self.2.get() < 40).then(|| self.report(&self.1)))
            }
            fn set_feature(&self, r: &[u8]) -> Result<(), String> {
                self.send(r)
            }
            fn get_feature(&self, id: u8, _: usize) -> Result<Vec<u8>, String> {
                let mut r = self.report(&self.1);
                if let Some(b) = r.first_mut() {
                    *b = id;
                }
                Ok(r)
            }
            fn get_input(&self, id: u8, len: usize) -> Result<Vec<u8>, String> {
                self.get_feature(id, len)
            }
            fn pause(&self, _: u64) {}
        }
        let check = |a: Result<Answer, String>| {
            if let Ok(Answer::On { level: Some(l), .. }) = a {
                assert!(l <= 100, "{l}");
            }
        };
        let talks: [Talk; 14] = [
            slipstream, slipstream_cable, slipstream2, slipstream2_cable, vanguard_cable, pro_x_2, centurion_prefixed, maxwell, ultralight_x,
            starlight_x, ps_link, endgame_we, bt600, |w| centurion(w, &[0x51]),
        ];
        let heads: [&[u8]; 9] =
            [&[0x09, 0x04, 0, 0, 0, 2], &[0x07, 1, 1, 0x10, 10, 2, 0, 0, 3, 10], &[], &[0x01, 0x02, 0x00], &[0x01, 0, 0, 0x02, 0], &[0x51, 0x09, 0, 0, 0x0b], &[0x50, 0x23, 0x09, 0, 0, 0x0b], &[0x07, 0x3b], &[0x05, 0x02, 38]];
        let recipes: Vec<&Recipe> = crate::catalog::models()
            .filter_map(|m| if let crate::catalog::Proto::Recipe(r) = m.proto { Some(r) } else { None })
            .collect();
        assert!(!recipes.is_empty());
        for seed in 1..60u64 {
            let head = heads[seed as usize % heads.len()].to_vec();
            let w = Noise(std::cell::Cell::new(seed * 0x9e37_79b9), head, std::cell::Cell::new(0));
            for t in talks {
                check(t(&w));
            }
            for r in &recipes {
                check(run(&w, r));
                // Straight into each question's reader, starting like its answer.
                for a in r.asks {
                    for skip in 0..2 {
                        let h = (a.hear)(&w.report(&a.req[skip.min(a.req.len())..]));
                        if let Hear::Level(l) | Hear::Both(l, _) = h {
                            assert!(l <= 100, "{l}");
                        }
                    }
                }
            }
        }
    }
}
