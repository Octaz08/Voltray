//! Logitech mice and keyboards over HID++ 2.0, through a Lightspeed, Unifying
//! or Bolt receiver, or over the USB cable; and Logitech wireless headsets
//! (G533, G535, G633, G635, G733, G933, G935, PRO X Wireless) on their own
//! dongle.
//!
//! Battery features and the standard voltage curve follow Solaar
//! (github.com/pwr-Solaar/Solaar), which documents the protocol. Mice that
//! only report a voltage use G HUB's own curve once it was learned (curve.rs).
//! Headsets report a voltage too (feature 0x1F20); their curves and which HID
//! collection takes HID++ on each follow HeadsetControl
//! (github.com/Sapd/HeadsetControl). G HUB's own curve wins once learned.

use crate::model::{clamp_pct, Kind, Status};

pub const VID: u16 = 0x046d;

pub const FEAT_DEVICE_NAME: u16 = 0x0005;
pub const FEAT_BATTERY_STATUS: u16 = 0x1000;
pub const FEAT_BATTERY_VOLTAGE: u16 = 0x1001;
pub const FEAT_UNIFIED_BATTERY: u16 = 0x1004;
pub const FEAT_ADC_MEASUREMENT: u16 = 0x1f20;

/// Battery features in order of preference.
pub const BATTERY_FEATURES: [u16; 4] =
    [FEAT_UNIFIED_BATTERY, FEAT_BATTERY_STATUS, FEAT_BATTERY_VOLTAGE, FEAT_ADC_MEASUREMENT];

/// Receivers live at 0xC5xx; Unifying and Bolt hold up to six devices.
pub fn receiver_slots(pid: u16) -> Option<Vec<u8>> {
    if !(0xc500..=0xc5ff).contains(&pid) {
        return None;
    }
    Some(match pid {
        _ if office_receiver(pid) => (1..=6).collect(),
        _ => vec![1, 2],
    })
}

/// Unifying and Bolt receivers: the office devices (MX, Signature, K, M…),
/// which Options+ looks after, not G HUB.
pub fn office_receiver(pid: u16) -> bool {
    matches!(pid, 0xc52b | 0xc532 | 0xc548)
}

/// HID++ device type (feature 0x0005, function 2).
pub fn kind_from_type(t: u8) -> Kind {
    match t {
        0 | 2 => Kind::Keyboard,      // keyboard, numpad
        3..=5 => Kind::Mouse,         // mouse, touchpad, trackball
        8 => Kind::Headset,
        11 | 12 => Kind::Controller, // joystick, gamepad
        _ => Kind::Other,
    }
}

/// Solaar's Li-ion discharge curve.
pub fn voltage_to_percent(mv: u16) -> u8 {
    const CURVE: [(i32, i32); 13] = [
        (4186, 100),
        (4067, 90),
        (3989, 80),
        (3922, 70),
        (3859, 60),
        (3811, 50),
        (3778, 40),
        (3751, 30),
        (3717, 20),
        (3671, 10),
        (3646, 5),
        (3579, 2),
        (3500, 0),
    ];
    let v = mv as i32;
    if v >= CURVE[0].0 {
        return 100;
    }
    for w in CURVE.windows(2) {
        let ((vh, ph), (vl, pl)) = (w[0], w[1]);
        if v >= vl {
            let p = pl as f32 + (ph - pl) as f32 * (v - vl) as f32 / (vh - vl) as f32;
            return clamp_pct(p.round() as i32);
        }
    }
    0
}

/// Headsets: (product id, voltage curve as (mV, %) from full to empty).
/// G633, G635, G733, G933 and G935 share one; G533, G535 and the PRO X have
/// their own.
const G633_CURVE: &[(u16, u8)] = &[(4100, 100), (3950, 80), (3850, 60), (3750, 40), (3650, 20), (3500, 10), (3300, 5), (3150, 0)];
const G533_CURVE: &[(u16, u8)] = &[(4200, 100), (3850, 50), (3790, 30), (3750, 20), (3680, 5), (3330, 0)];
const G535_CURVE: &[(u16, u8)] = &[(4175, 100), (3817, 50), (3766, 30), (3730, 20), (3664, 5), (3310, 0)];
const GPRO_CURVE: &[(u16, u8)] = &[(4150, 100), (3830, 50), (3780, 30), (3740, 20), (3670, 5), (3320, 0)];
const HEADSET_CURVE: &[(u16, u8)] = &[(4100, 100), (3850, 50), (3780, 30), (3730, 20), (3650, 5), (3300, 0)];

pub const HEADSETS: &[(u16, &[(u16, u8)])] = &[
    (0x0a5c, G633_CURVE), // G633
    (0x0a89, G633_CURVE), // G635
    (0x0a5b, G633_CURVE), // G933
    (0x0a87, G633_CURVE), // G935
    (0x0ab5, G633_CURVE), // G733
    (0x0afe, G633_CURVE), // G733
    (0x0b1f, G633_CURVE), // G733
    (0x0a66, G533_CURVE), // G533
    (0x0ac4, G535_CURVE), // G535
    (0x0aa7, GPRO_CURVE), // G PRO
    (0x0aaa, GPRO_CURVE), // G PRO X
    (0x0aba, GPRO_CURVE), // G PRO X
];

/// The G535 takes HID++ on a consumer-control collection of interface 3; the
/// others on the vendor page 0xFF43.
pub const G535: u16 = 0x0ac4;

pub fn is_headset(pid: u16) -> bool {
    HEADSETS.iter().any(|h| h.0 == pid)
}

/// A headset's voltage as a percentage, on its own curve.
pub fn headset_percent(pid: u16, mv: u16) -> u8 {
    let curve = HEADSETS.iter().find(|h| h.0 == pid).map_or(HEADSET_CURVE, |h| h.1);
    on_curve(curve, mv)
}

/// The name to show when the device doesn't say its own: the USB product
/// name, "Logitech" in front.
pub fn fallback_name(product: &str, headset: u16) -> String {
    let p = product.trim();
    match (p.is_empty(), headset != 0) {
        (true, true) => "Logitech headset".to_string(),
        (true, false) => "Logitech device".to_string(),
        (false, _) if p.to_ascii_lowercase().starts_with("logitech") => p.to_string(),
        (false, _) => format!("Logitech {p}"),
    }
}

/// Straight lines between the points of a (mV, %) curve, full to empty.
fn on_curve(curve: &[(u16, u8)], mv: u16) -> u8 {
    if mv >= curve[0].0 {
        return curve[0].1;
    }
    for w in curve.windows(2) {
        let ((vh, ph), (vl, pl)) = (w[0], w[1]);
        if mv >= vl {
            let p = pl as f32 + (ph as f32 - pl as f32) * (mv - vl) as f32 / (vh - vl) as f32;
            return clamp_pct(p.round() as i32);
        }
    }
    curve[curve.len() - 1].1
}

/// HID++ battery status byte: 1 recharging, 2 almost full, 3 full, 4 slow recharge.
fn is_charging(status: u8) -> bool {
    (1..=4).contains(&status)
}

/// 0x1004 UNIFIED_BATTERY, function 1 (get_status).
pub fn parse_unified(p: &[u8]) -> Status {
    let (soc, levels, status) = (p[0], p[1], p[2]);
    let level = if soc > 0 {
        soc
    } else {
        // Devices without a percentage report coarse levels.
        match levels {
            l if l & 8 != 0 => 90,
            l if l & 4 != 0 => 50,
            l if l & 2 != 0 => 20,
            l if l & 1 != 0 => 5,
            _ => 0,
        }
    };
    Status::Online { level: level.min(100), charging: is_charging(status) }
}

/// 0x1000 BATTERY_STATUS, function 0.
pub fn parse_battery_status(p: &[u8]) -> Option<Status> {
    let (level, status) = (p[0], p[2]);
    let level = match (level, status) {
        (0, 3) => 100,
        (0, _) => return None,
        (l, _) => l,
    };
    Some(Status::Online { level: level.min(100), charging: is_charging(status) })
}

/// 0x1001 BATTERY_VOLTAGE, function 0: big-endian millivolts + flags.
#[cfg(test)]
pub fn parse_voltage(p: &[u8]) -> Status {
    let (mv, charging) = voltage_reading(p);
    Status::Online { level: voltage_to_percent(mv), charging }
}

pub fn voltage_reading(p: &[u8]) -> (u16, bool) {
    (u16::from_be_bytes([p[0], p[1]]), p[2] & 0x80 != 0)
}

/// The voltage sags while the mouse is busy, so a single reading jumps around:
/// use the median of the recent ones.
pub fn smoothed_mv(history: &mut Vec<u16>, mv: u16) -> u16 {
    history.push(mv);
    if history.len() > 5 {
        history.remove(0);
    }
    let mut sorted = history.clone();
    sorted.sort_unstable();
    sorted[sorted.len() / 2]
}

/// 0x1F20 ADC_MEASUREMENT, function 0 (headsets): big-endian millivolts and
/// flags (bit 0: the headset is there, bit 1: charging). None when it's off.
pub fn adc_reading(p: &[u8]) -> Option<(u16, bool)> {
    let mv = u16::from_be_bytes([p[0], p[1]]);
    let flags = p[2];
    if flags & 0x01 == 0 {
        return None;
    }
    Some((mv, flags & 0x02 != 0))
}

#[derive(Debug, Clone, PartialEq)]
pub enum HidppError {
    Io(String),
    Timeout,
    /// HID++ 1.0 error from the receiver (device off, asleep or slot empty).
    Unreachable(u8),
    /// HID++ 2.0 error from the device itself.
    Feature(u8),
}

impl std::fmt::Display for HidppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            HidppError::Io(e) => write!(f, "I/O error: {e}"),
            HidppError::Timeout => write!(f, "no reply"),
            HidppError::Unreachable(c) => write!(f, "receiver says device unreachable (0x{c:02x})"),
            HidppError::Feature(c) => write!(f, "device error 0x{c:02x}"),
        }
    }
}

/// Match a long (0x11) report against a pending request.
pub fn match_long(b: &[u8], idx: u8, feat: u8, fsw: u8) -> Option<Result<[u8; 16], HidppError>> {
    if b.len() < 7 || b[0] != 0x11 || b[1] != idx {
        return None;
    }
    if b[2] == feat && b[3] == fsw {
        let mut p = [0u8; 16];
        let n = (b.len() - 4).min(16);
        p[..n].copy_from_slice(&b[4..4 + n]);
        return Some(Ok(p));
    }
    if b[2] == 0xff && b[3] == feat && b[4] == fsw {
        return Some(Err(HidppError::Feature(b[5])));
    }
    if b[2] == 0x8f && b[3] == feat && b[4] == fsw {
        return Some(Err(HidppError::Unreachable(b[5])));
    }
    None
}

/// Match a short (0x10) report: only HID++ 1.0 errors arrive this way.
pub fn match_short(b: &[u8], idx: u8, feat: u8, fsw: u8) -> Option<HidppError> {
    if b.len() >= 6 && b[0] == 0x10 && b[1] == idx && b[2] == 0x8f && b[3] == feat && b[4] == fsw {
        return Some(HidppError::Unreachable(b[5]));
    }
    None
}

/// What we learned about a device the first time it answered.
#[derive(Clone, Debug)]
pub struct DevInfo {
    pub name: String,
    pub kind: Kind,
    /// (feature id, feature index) of the battery feature, if any.
    pub battery: Option<(u16, u8)>,
    /// Recent voltage readings (0x1001 and 0x1F20), for smoothing.
    pub recent_mv: Vec<u16>,
    /// The headset's product id, for its voltage curve (0 for anything else).
    pub headset: u16,
    /// The latest voltage this poll (smoothed) and whether it was charging.
    pub last_mv: Option<(u16, bool)>,
}

pub type Cache = std::collections::HashMap<String, DevInfo>;

#[cfg(windows)]
pub use io::poll;

#[cfg(windows)]
mod io {
    use super::*;
    use crate::curve;
    use crate::model::Reading;
    use hidapi::{DeviceInfo, HidApi, HidDevice};
    use std::cell::Cell;
    use std::time::{Duration, Instant};

    struct Hidpp {
        long: HidDevice,
        short: Option<HidDevice>,
        sw: Cell<u8>,
    }

    impl Hidpp {
        fn drain(&self) {
            let mut buf = [0u8; 64];
            for dev in std::iter::once(&self.long).chain(self.short.as_ref()) {
                for _ in 0..32 {
                    match dev.read_timeout(&mut buf, 0) {
                        Ok(n) if n > 0 => continue,
                        _ => break,
                    }
                }
            }
        }

        fn request(&self, idx: u8, feat: u8, func: u8, params: &[u8]) -> Result<[u8; 16], HidppError> {
            // Rotate the software id (8..15) so stale replies never match.
            let sw = self.sw.get();
            self.sw.set(if sw >= 0x0f { 0x08 } else { sw + 1 });
            let fsw = (func << 4) | sw;

            let mut msg = [0u8; 20];
            msg[0] = 0x11;
            msg[1] = idx;
            msg[2] = feat;
            msg[3] = fsw;
            let n = params.len().min(16);
            msg[4..4 + n].copy_from_slice(&params[..n]);

            self.drain();
            self.long.write(&msg).map_err(|e| HidppError::Io(e.to_string()))?;

            let deadline = Instant::now() + Duration::from_millis(800);
            let mut buf = [0u8; 64];
            loop {
                match self.long.read_timeout(&mut buf, 20) {
                    Ok(n) if n > 0 => {
                        if let Some(r) = match_long(&buf[..n], idx, feat, fsw) {
                            return r;
                        }
                    }
                    Ok(_) => {}
                    Err(e) => return Err(HidppError::Io(e.to_string())),
                }
                if let Some(short) = &self.short {
                    if let Ok(n) = short.read_timeout(&mut buf, 0) {
                        if let Some(e) = match_short(&buf[..n], idx, feat, fsw) {
                            return Err(e);
                        }
                    }
                }
                if Instant::now() >= deadline {
                    return Err(HidppError::Timeout);
                }
            }
        }

        fn feature_index(&self, idx: u8, feature: u16) -> Result<Option<u8>, HidppError> {
            let p = self.request(idx, 0, 0, &feature.to_be_bytes())?;
            Ok(if p[0] == 0 { None } else { Some(p[0]) })
        }

        fn read_name(&self, idx: u8, fi: u8) -> Result<String, HidppError> {
            let len = self.request(idx, fi, 0, &[])?[0] as usize;
            let mut name = Vec::with_capacity(len);
            while name.len() < len {
                let chunk = self.request(idx, fi, 1, &[name.len() as u8])?;
                let take = (len - name.len()).min(16);
                name.extend_from_slice(&chunk[..take]);
            }
            Ok(String::from_utf8_lossy(&name).trim_matches(char::from(0)).trim().to_string())
        }

        fn discover(&self, idx: u8, fallback_name: &str, headset: u16) -> Result<DevInfo, HidppError> {
            // Root ping: protocol version (HID++ 1.0 devices answer with an error).
            let v = self.request(idx, 0, 1, &[0, 0, 0x5a])?;
            if v[0] < 2 {
                return Err(HidppError::Feature(0));
            }
            let (mut name, mut kind) = (fallback_name.to_string(), Kind::Other);
            if let Some(fi) = self.feature_index(idx, FEAT_DEVICE_NAME)? {
                if let Ok(n) = self.read_name(idx, fi) {
                    if !n.is_empty() {
                        name = if n.to_ascii_lowercase().starts_with("logitech") { n } else { format!("Logitech {n}") };
                    }
                }
                if let Ok(t) = self.request(idx, fi, 2, &[]) {
                    kind = kind_from_type(t[0]);
                }
            }
            if headset != 0 {
                kind = Kind::Headset;
            }
            let mut battery = None;
            for f in BATTERY_FEATURES {
                if let Some(fi) = self.feature_index(idx, f)? {
                    battery = Some((f, fi));
                    break;
                }
            }
            Ok(DevInfo { name, kind, battery, recent_mv: Vec::new(), headset, last_mv: None })
        }

        fn read_battery(
            &self,
            idx: u8,
            feature: u16,
            fi: u8,
            info: Option<&mut DevInfo>,
            curves: &curve::Store,
        ) -> Result<Option<Status>, HidppError> {
            Ok(match feature {
                FEAT_UNIFIED_BATTERY => Some(parse_unified(&self.request(idx, fi, 1, &[])?)),
                FEAT_BATTERY_STATUS => parse_battery_status(&self.request(idx, fi, 0, &[])?),
                FEAT_BATTERY_VOLTAGE => {
                    let (mv, charging) = voltage_reading(&self.request(idx, fi, 0, &[])?);
                    let Some(i) = info else {
                        return Ok(Some(Status::Online { level: voltage_to_percent(mv), charging }));
                    };
                    let mv = if charging {
                        // Charging pushes the voltage up: start the history over.
                        i.recent_mv.clear();
                        mv
                    } else {
                        smoothed_mv(&mut i.recent_mv, mv)
                    };
                    i.last_mv = Some((mv, charging));
                    // G HUB's curve once it has been learned, the standard one before.
                    Some(Status::Online { level: curve::percent(curves, &i.name, mv), charging })
                }
                FEAT_ADC_MEASUREMENT => {
                    let Some((mv, charging)) = adc_reading(&self.request(idx, fi, 0, &[])?) else {
                        return Ok(Some(Status::Offline));
                    };
                    let Some(i) = info else {
                        return Ok(Some(Status::Online { level: voltage_to_percent(mv), charging }));
                    };
                    let mv = if charging {
                        i.recent_mv.clear();
                        mv
                    } else {
                        smoothed_mv(&mut i.recent_mv, mv)
                    };
                    i.last_mv = Some((mv, charging));
                    let pid = i.headset;
                    let level = curve::percent_or(curves, &i.name, mv, |v| headset_percent(pid, v));
                    Some(Status::Online { level, charging })
                }
                _ => None,
            })
        }
    }

    /// Windows lists each HID collection separately; collections of the same
    /// interface share the path up to "&col".
    fn interface_key(d: &DeviceInfo) -> String {
        let p = d.path().to_string_lossy().to_ascii_lowercase();
        match p.find("&col") {
            Some(i) => p[..i].to_string(),
            None => p,
        }
    }

    /// Battery readings, plus the voltage of each mouse or keyboard that only
    /// reports one, plus the devices G HUB doesn't have. While G HUB gives the
    /// readings (`ghub`), its own devices are only asked when they report a
    /// voltage, to pair it with G HUB's %.
    pub fn poll(
        api: &HidApi,
        cache: &mut Cache,
        curves: &curve::Store,
        ghub: Option<&[Reading]>,
        log: &mut Vec<String>,
    ) -> (Vec<Reading>, Vec<curve::Sample>, Vec<Reading>) {
        // Receivers and mice: page 0xFF00 (usage 2 long, 1 short). Headsets:
        // page 0xFF43 (0x0202 long, 0x0201 short), the G535 a consumer
        // collection of interface 3.
        let hidpp: Vec<&DeviceInfo> = api
            .device_list()
            .filter(|d| d.vendor_id() == VID && crate::catalog::model_for(VID, d.product_id()).is_none())
            .filter(|d| {
                d.usage_page() == 0xff00
                    || (d.usage_page() == 0xff43 && is_headset(d.product_id()))
                    || (d.product_id() == G535 && d.usage_page() == 0x000c && d.interface_number() == 3)
            })
            .collect();
        let is_long = |d: &DeviceInfo| match d.usage_page() {
            0xff00 => d.usage() == 0x0002,
            0xff43 => d.usage() == 0x0202,
            _ => d.usage() == 0x0001,
        };
        let is_short = |d: &DeviceInfo| match d.usage_page() {
            0xff00 => d.usage() == 0x0001,
            0xff43 => d.usage() == 0x0201,
            _ => false,
        };
        let mut out = Vec::new();
        let mut samples = Vec::new();
        let mut extra = Vec::new();

        for long_info in hidpp.iter().filter(|d| is_long(d)) {
            let pid = long_info.product_id();
            let headset = if is_headset(pid) { pid } else { 0 };
            let ikey = interface_key(long_info);
            let short_info = hidpp.iter().find(|d| is_short(d) && interface_key(d) == ikey);

            let long = match long_info.open_device(api) {
                Ok(d) => d,
                Err(e) => {
                    log.push(format!("Logitech {pid:04x}: cannot open HID++ interface: {e}"));
                    continue;
                }
            };
            let short = short_info.and_then(|d| d.open_device(api).ok());
            let h = Hidpp { long, short, sw: Cell::new(0x08) };

            let product = long_info.product_string().unwrap_or("").trim().to_string();
            let slots = receiver_slots(pid).unwrap_or_else(|| vec![0xff]);
            let source = if headset != 0 {
                "Logitech (dongle)"
            } else if slots == [0xff] {
                "Logitech (USB cable)"
            } else {
                "Logitech receiver"
            };

            for slot in slots {
                let ckey = format!("{ikey}|{slot}");
                let info = match cache.get(&ckey) {
                    Some(i) => i.clone(),
                    None => match h.discover(slot, &fallback_name(&product, headset), headset) {
                        Ok(i) => {
                            log.push(format!(
                                "Logitech {pid:04x} slot {slot}: {} ({:?}), battery feature {:?}",
                                i.name,
                                i.kind,
                                i.battery.map(|b| format!("{:04x}", b.0))
                            ));
                            cache.insert(ckey.clone(), i.clone());
                            i
                        }
                        // Empty slot, device asleep, or not HID++ 2.0.
                        Err(_) => continue,
                    },
                };
                let Some((feature, fi)) = info.battery else { continue };
                let missing = ghub.is_some_and(|g| crate::ghub::lacks(g, &info.name, info.kind, office_receiver(pid)));
                if ghub.is_some() && !missing && feature != FEAT_BATTERY_VOLTAGE && feature != FEAT_ADC_MEASUREMENT {
                    continue;
                }
                if let Some(i) = cache.get_mut(&ckey) {
                    i.last_mv = None;
                }
                let status = match h.read_battery(slot, feature, fi, cache.get_mut(&ckey), curves) {
                    Ok(Some(s)) => s,
                    Ok(None) => Status::Offline,
                    Err(e) => {
                        if matches!(e, HidppError::Feature(_)) {
                            // Something changed on the device: rediscover next time.
                            cache.remove(&ckey);
                        }
                        log.push(format!("Logitech {} : {e}", info.name));
                        Status::Offline
                    }
                };
                if let Some((mv, charging)) = cache.get(&ckey).and_then(|i| i.last_mv) {
                    let headset = info.headset;
                    log.push(if headset != 0 {
                        curve::describe_or(curves, &info.name, mv, charging, |v| headset_percent(headset, v))
                    } else {
                        curve::describe(curves, &info.name, mv, charging)
                    });
                    if missing {
                        // G HUB has no % to pair it with.
                    } else {
                        samples.push(curve::Sample { name: info.name.clone(), kind: info.kind, mv, charging });
                    }
                }
                let to = if missing { &mut extra } else { &mut out };
                to.push(Reading {
                    // Keyed by name so the same mouse keeps its icon when you
                    // switch between the receiver and the charging cable.
                    key: format!("lg:{}", info.name.to_ascii_lowercase()),
                    kind: info.kind,
                    name: info.name.clone(),
                    status,
                    source,
                    buds: None,
                    check: None,
                });
            }
        }
        (out, samples, extra)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn voltage_curve() {
        assert_eq!(voltage_to_percent(4200), 100);
        assert_eq!(voltage_to_percent(3811), 50);
        assert_eq!(voltage_to_percent(3794), 45);
        assert_eq!(voltage_to_percent(3400), 0);
    }

    #[test]
    fn voltage_is_smoothed() {
        let mut h = Vec::new();
        assert_eq!(smoothed_mv(&mut h, 3780), 3780);
        assert_eq!(smoothed_mv(&mut h, 3690), 3780); // one dip under load is ignored
        assert_eq!(smoothed_mv(&mut h, 3776), 3776);
        for _ in 0..5 {
            smoothed_mv(&mut h, 3700);
        }
        assert_eq!(h.len(), 5);
        assert_eq!(smoothed_mv(&mut h, 3700), 3700); // a real drop wins eventually
    }

    #[test]
    fn battery_features() {
        assert_eq!(parse_unified(&[64, 4, 0, 0]), Status::Online { level: 64, charging: false });
        assert_eq!(parse_unified(&[0, 2, 1, 1]), Status::Online { level: 20, charging: true });
        assert_eq!(parse_battery_status(&[0, 0, 0]), None);
        assert_eq!(parse_battery_status(&[80, 50, 0]), Some(Status::Online { level: 80, charging: false }));
        assert_eq!(parse_voltage(&[0x0e, 0xe3, 0x80]), Status::Online { level: 50, charging: true }); // 3811 mV
        assert_eq!(adc_reading(&[0x0e, 0xe3, 0x00]), None);
        assert_eq!(adc_reading(&[0x0f, 0x3c, 0x03]), Some((3900, true)));
    }

    #[test]
    fn headset_curves() {
        // G733: its own curve, straight lines between the points.
        assert_eq!(headset_percent(0x0ab5, 4150), 100);
        assert_eq!(headset_percent(0x0ab5, 3900), 70);
        assert_eq!(headset_percent(0x0ab5, 3000), 0);
        // G535 and an unknown one.
        assert_eq!(headset_percent(0x0ac4, 3817), 50);
        assert_eq!(headset_percent(0x0000, 3850), 50);
        assert!(is_headset(0x0a87) && !is_headset(0xc548));
        assert_eq!(fallback_name("G733 Gaming Headset", 0x0ab5), "Logitech G733 Gaming Headset");
        assert_eq!(fallback_name("", 0x0ab5), "Logitech headset");
        assert_eq!(fallback_name("Logitech G935", 0x0a87), "Logitech G935");
    }

    #[test]
    fn matches_replies_and_errors() {
        let mut r = [0u8; 20];
        r[..7].copy_from_slice(&[0x11, 0x01, 0x06, 0x1a, 77, 2, 0]);
        assert_eq!(match_long(&r, 1, 0x06, 0x1a), Some(Ok({
            let mut p = [0u8; 16];
            p[0] = 77;
            p[1] = 2;
            p
        })));
        assert_eq!(match_long(&r, 2, 0x06, 0x1a), None); // other device
        assert_eq!(match_long(&r, 1, 0x06, 0x1b), None); // other request
        let err = [0x11, 0x01, 0xff, 0x06, 0x1a, 0x05, 0, 0];
        assert_eq!(match_long(&err, 1, 0x06, 0x1a), Some(Err(HidppError::Feature(5))));
        let short = [0x10, 0x01, 0x8f, 0x06, 0x1a, 0x09, 0x00];
        assert_eq!(match_short(&short, 1, 0x06, 0x1a), Some(HidppError::Unreachable(9)));
    }

    #[test]
    fn receivers() {
        assert_eq!(receiver_slots(0xc548).unwrap().len(), 6);
        assert_eq!(receiver_slots(0xc547).unwrap(), vec![1, 2]);
        assert!(receiver_slots(0xc094).is_none()); // a wired mouse
        assert_eq!(kind_from_type(3), Kind::Mouse);
    }
}
