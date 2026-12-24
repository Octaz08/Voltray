//! Razer mice and keyboards, on their HyperSpeed dongle or the USB cable.
//!
//! Razer devices answer 90-byte requests sent as USB feature reports. Battery
//! Tray sends only two of them, "battery level" and "charging?": both only
//! read. It never sends a request that changes anything on the device
//! (lighting, DPI, sleep timer…). Product ids, request bytes, which USB
//! interface answers and how long to wait follow the openrazer project's
//! documentation of the protocol.
//!
//! Untested on real hardware so far: the diagnostics report shows what each
//! device answered.

use crate::model::{Kind, Status};

pub const VID: u16 = 0x1532;
pub const REPORT_LEN: usize = 90;

/// Battery level (0 to 255 in the answer) and charging (1 or 0).
pub const BATTERY: (u8, u8) = (0x07, 0x80);
pub const CHARGING: (u8, u8) = (0x07, 0x84);

/// How to ask one product id.
#[derive(Debug)]
pub struct Model {
    pub pid: u16,
    pub name: &'static str,
    pub kind: Kind,
    /// Plugged in by its cable (so it charges), not on its dongle.
    pub wired: bool,
    /// The protocol's transaction id: which part of the device answers.
    pub tid: u8,
    /// The USB interface that takes the requests.
    pub iface: u8,
    /// How long the device needs before its answer can be read, in microseconds.
    pub wait_us: u32,
}

const QUICK: u32 = 600;
const RECEIVER: u32 = 31_000;
const VIPER: u32 = 59_900;
const SLOW: u32 = 400_000;
const KB_WIRELESS: u32 = 4_900;

const fn mouse(pid: u16, name: &'static str, wired: bool, tid: u8, iface: u8, wait_us: u32) -> Model {
    Model { pid, name, kind: Kind::Mouse, wired, tid, iface, wait_us }
}

const fn keyboard(pid: u16, name: &'static str, wired: bool, tid: u8, iface: u8, wait_us: u32) -> Model {
    Model { pid, name, kind: Kind::Keyboard, wired, tid, iface, wait_us }
}

/// Wireless models. The same mouse on its cable and on its dongle has two
/// product ids and one name, so it keeps one icon.
pub static MODELS: &[Model] = &[
    // Current mice (transaction id 0x1f).
    mouse(0x00C0, "Razer Viper V3 Pro", true, 0x1f, 0, RECEIVER),
    mouse(0x00C1, "Razer Viper V3 Pro", false, 0x1f, 0, VIPER),
    mouse(0x00DE, "Razer Viper V3 Pro SE", true, 0x1f, 0, RECEIVER),
    mouse(0x00DF, "Razer Viper V3 Pro SE", false, 0x1f, 0, VIPER),
    mouse(0x00E5, "Razer Viper V4 Pro", true, 0x1f, 3, VIPER),
    mouse(0x00E6, "Razer Viper V4 Pro", false, 0x1f, 3, VIPER),
    mouse(0x00B8, "Razer Viper V3 HyperSpeed", false, 0x1f, 0, VIPER),
    mouse(0x00A5, "Razer Viper V2 Pro", true, 0x1f, 0, RECEIVER),
    mouse(0x00A6, "Razer Viper V2 Pro", false, 0x1f, 0, RECEIVER),
    mouse(0x009E, "Razer Viper Mini Signature Edition", true, 0x1f, 0, VIPER),
    mouse(0x009F, "Razer Viper Mini Signature Edition", false, 0x1f, 0, VIPER),
    mouse(0x00B6, "Razer DeathAdder V3 Pro", true, 0x1f, 0, RECEIVER),
    mouse(0x00B7, "Razer DeathAdder V3 Pro", false, 0x1f, 0, RECEIVER),
    mouse(0x00C2, "Razer DeathAdder V3 Pro", true, 0x1f, 0, RECEIVER),
    mouse(0x00C3, "Razer DeathAdder V3 Pro", false, 0x1f, 0, RECEIVER),
    mouse(0x00C4, "Razer DeathAdder V3 HyperSpeed", true, 0x1f, 0, RECEIVER),
    mouse(0x00C5, "Razer DeathAdder V3 HyperSpeed", false, 0x1f, 0, RECEIVER),
    mouse(0x00BE, "Razer DeathAdder V4 Pro", true, 0x1f, 0, RECEIVER),
    mouse(0x00BF, "Razer DeathAdder V4 Pro", false, 0x1f, 0, RECEIVER),
    mouse(0x009C, "Razer DeathAdder V2 X HyperSpeed", false, 0x1f, 0, RECEIVER),
    mouse(0x00B3, "Razer mouse (HyperPolling dongle)", false, 0x1f, 0, VIPER),
    mouse(0x00AA, "Razer Basilisk V3 Pro", true, 0x1f, 0, RECEIVER),
    mouse(0x00AB, "Razer Basilisk V3 Pro", false, 0x1f, 0, RECEIVER),
    mouse(0x00CC, "Razer Basilisk V3 Pro 35K", true, 0x1f, 0, RECEIVER),
    mouse(0x00CD, "Razer Basilisk V3 Pro 35K", false, 0x1f, 0, RECEIVER),
    mouse(0x00D6, "Razer Basilisk V3 Pro 35K", true, 0x1f, 0, RECEIVER),
    mouse(0x00D7, "Razer Basilisk V3 Pro 35K", false, 0x1f, 0, RECEIVER),
    mouse(0x00B9, "Razer Basilisk V3 X HyperSpeed", false, 0x1f, 0, RECEIVER),
    mouse(0x00D3, "Razer Basilisk Mobile", true, 0x1f, 0, RECEIVER),
    mouse(0x00D4, "Razer Basilisk Mobile", false, 0x1f, 0, RECEIVER),
    mouse(0x0086, "Razer Basilisk Ultimate", true, 0x1f, 0, RECEIVER),
    mouse(0x0088, "Razer Basilisk Ultimate", false, 0x1f, 0, RECEIVER),
    mouse(0x00AF, "Razer Cobra Pro", true, 0x1f, 0, RECEIVER),
    mouse(0x00B0, "Razer Cobra Pro", false, 0x1f, 0, RECEIVER),
    mouse(0x00DA, "Razer Cobra HyperSpeed", true, 0x1f, 0, RECEIVER),
    mouse(0x00DB, "Razer Cobra HyperSpeed", false, 0x1f, 0, RECEIVER),
    mouse(0x008F, "Razer Naga Pro", true, 0x1f, 0, QUICK),
    mouse(0x0090, "Razer Naga Pro", false, 0x1f, 0, RECEIVER),
    mouse(0x00A7, "Razer Naga V2 Pro", true, 0x1f, 0, RECEIVER),
    mouse(0x00A8, "Razer Naga V2 Pro", false, 0x1f, 0, RECEIVER),
    mouse(0x00B4, "Razer Naga V2 HyperSpeed", false, 0x1f, 0, RECEIVER),
    mouse(0x006F, "Razer Lancehead Wireless", false, 0x1f, 0, RECEIVER),
    mouse(0x0070, "Razer Lancehead Wireless", true, 0x1f, 0, RECEIVER),
    mouse(0x0062, "Razer Atheris", false, 0x1f, 0, SLOW),
    mouse(0x0094, "Razer Orochi V2", false, 0x1f, 0, SLOW),
    mouse(0x00E0, "Razer Orochi V2", false, 0x1f, 0, SLOW),
    mouse(0x0077, "Razer Pro Click", false, 0x1f, 0, RECEIVER),
    mouse(0x0080, "Razer Pro Click", true, 0x1f, 0, RECEIVER),
    mouse(0x009A, "Razer Pro Click Mini", false, 0x1f, 0, RECEIVER),
    mouse(0x00D0, "Razer Pro Click V2", true, 0x1f, 0, RECEIVER),
    mouse(0x00D1, "Razer Pro Click V2", false, 0x1f, 0, RECEIVER),
    mouse(0x00C7, "Razer Pro Click V2 Vertical", true, 0x1f, 0, RECEIVER),
    mouse(0x00C8, "Razer Pro Click V2 Vertical", false, 0x1f, 0, RECEIVER),
    // Older mice (transaction id 0x3f or 0xff).
    mouse(0x007C, "Razer DeathAdder V2 Pro", true, 0x3f, 0, VIPER),
    mouse(0x007D, "Razer DeathAdder V2 Pro", false, 0x3f, 0, VIPER),
    mouse(0x0059, "Razer Lancehead", true, 0x3f, 0, QUICK),
    mouse(0x005A, "Razer Lancehead", false, 0x3f, 0, QUICK),
    mouse(0x0072, "Razer Mamba Wireless", false, 0x3f, 0, RECEIVER),
    mouse(0x0073, "Razer Mamba Wireless", true, 0x3f, 0, RECEIVER),
    mouse(0x007A, "Razer Viper Ultimate", true, 0xff, 0, VIPER),
    mouse(0x007B, "Razer Viper Ultimate", false, 0xff, 0, VIPER),
    mouse(0x0083, "Razer Basilisk X HyperSpeed", false, 0xff, 0, RECEIVER),
    mouse(0x0044, "Razer Mamba", true, 0xff, 0, QUICK),
    mouse(0x0045, "Razer Mamba", false, 0xff, 0, QUICK),
    mouse(0x003E, "Razer Naga Epic Chroma", true, 0xff, 0, QUICK),
    mouse(0x003F, "Razer Naga Epic Chroma", false, 0xff, 0, QUICK),
    // Keyboards: wired on one id, wireless on the other.
    keyboard(0x025A, "Razer BlackWidow V3 Pro", true, 0x3f, 2, QUICK),
    keyboard(0x025C, "Razer BlackWidow V3 Pro", false, 0x9f, 2, KB_WIRELESS),
    keyboard(0x0258, "Razer BlackWidow V3 Mini HyperSpeed", true, 0x1f, 3, QUICK),
    keyboard(0x0271, "Razer BlackWidow V3 Mini HyperSpeed", false, 0x9f, 3, KB_WIRELESS),
    keyboard(0x02B9, "Razer BlackWidow V4 Mini HyperSpeed", true, 0x1f, 3, QUICK),
    keyboard(0x02BA, "Razer BlackWidow V4 Mini HyperSpeed", false, 0x9f, 3, KB_WIRELESS),
    keyboard(0x02D7, "Razer BlackWidow V4 TKL HyperSpeed", true, 0x1f, 3, QUICK),
    keyboard(0x02D5, "Razer BlackWidow V4 TKL HyperSpeed", false, 0x9f, 2, KB_WIRELESS),
    keyboard(0x02D4, "Razer BlackWidow V4 Low Profile TKL HyperSpeed", true, 0x1f, 3, QUICK),
    keyboard(0x02D2, "Razer BlackWidow V4 Low Profile TKL HyperSpeed", false, 0x9f, 2, KB_WIRELESS),
    keyboard(0x0292, "Razer DeathStalker V2 Pro", true, 0x1f, 3, QUICK),
    keyboard(0x0290, "Razer DeathStalker V2 Pro", false, 0x9f, 2, KB_WIRELESS),
    keyboard(0x0298, "Razer DeathStalker V2 Pro TKL", true, 0x1f, 3, QUICK),
    keyboard(0x0296, "Razer DeathStalker V2 Pro TKL", false, 0x9f, 2, KB_WIRELESS),
    keyboard(0x02CD, "Razer Joro", false, 0x1f, 3, QUICK),
];

pub fn model_for(pid: u16) -> Option<&'static Model> {
    MODELS.iter().find(|m| m.pid == pid)
}

/// One icon per model, whether it's on its cable or its dongle.
pub fn key_for(m: &Model) -> String {
    format!("rz:{}", m.name.to_lowercase())
}

/// XOR of bytes 2 to 87: the protocol's checksum, stored at byte 88.
pub fn checksum(r: &[u8; REPORT_LEN]) -> u8 {
    r[2..88].iter().fold(0, |a, b| a ^ b)
}

/// A "get" request: status 0, transaction id, two bytes of packets left,
/// protocol 0, data size 2, command class and id, no arguments, checksum.
pub fn request(tid: u8, cmd: (u8, u8)) -> [u8; REPORT_LEN] {
    let mut r = [0u8; REPORT_LEN];
    r[1] = tid;
    r[5] = 0x02;
    r[6] = cmd.0;
    r[7] = cmd.1;
    r[88] = checksum(&r);
    r
}

/// What the device answered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    /// The value asked for (the second argument byte).
    Value(u8),
    /// Still working on it: read again.
    Busy,
    /// The dongle got no answer: the device is off or asleep.
    Unreachable,
    /// This model doesn't know the request.
    NotSupported,
    /// Not an answer to our request (another app may be talking to it), or garbled.
    Other,
}

/// Read an answer (90 bytes, without the report id) to `cmd`.
pub fn parse(a: &[u8], cmd: (u8, u8)) -> Answer {
    if a.len() < REPORT_LEN || a[6] != cmd.0 || a[7] != cmd.1 {
        return Answer::Other;
    }
    match a[0] {
        0x02 => Answer::Value(a[9]),
        0x01 => Answer::Busy,
        0x03 | 0x04 => Answer::Unreachable,
        0x05 => Answer::NotSupported,
        _ => Answer::Other,
    }
}

/// 0 to 255 as a percentage.
pub fn percent(raw: u8) -> u8 {
    ((u32::from(raw) * 100 + 127) / 255) as u8
}

/// The status from the two answers. A wireless device that reads 0 is asleep
/// (a mouse at 0% would be off); on its cable it charges even if it can't say so.
pub fn status(m: &Model, battery: Answer, charging: Answer) -> Option<Status> {
    match battery {
        Answer::Value(raw) if raw > 0 || m.wired => {
            let charging = match charging {
                Answer::Value(v) => v == 1 || m.wired,
                _ => m.wired,
            };
            Some(Status::Online { level: percent(raw), charging })
        }
        Answer::Value(_) | Answer::Unreachable => Some(Status::Offline),
        Answer::Busy | Answer::NotSupported | Answer::Other => None,
    }
}

pub fn source(m: &Model) -> &'static str {
    if m.wired {
        "Razer (USB cable)"
    } else {
        "Razer (dongle)"
    }
}

/// Which HID collection of each product answered last time, so the next poll
/// goes straight to it.
#[derive(Default)]
pub struct Cache {
    #[cfg_attr(not(windows), allow(dead_code))]
    paths: std::collections::HashMap<u16, std::ffi::CString>,
    /// The devices (keys) that gave a level since Voltray started.
    seen: std::collections::HashSet<String>,
}

/// The status to show for a device that's plugged in, `answered` or not. One
/// that gave a level before is off when it doesn't (the tray keeps its level
/// for a while, so one missed answer changes nothing); None: never read yet.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn shown(m: &Model, cache: &mut Cache, answered: Option<(Answer, Answer)>) -> Option<Status> {
    let now = answered.and_then(|(battery, charging)| status(m, battery, charging));
    if matches!(now, Some(Status::Online { .. })) {
        cache.seen.insert(key_for(m));
    }
    now.or_else(|| cache.seen.contains(&key_for(m)).then_some(Status::Offline))
}

#[cfg(windows)]
pub use io::poll;

#[cfg(windows)]
mod io {
    use super::*;
    use crate::model::Reading;
    use hidapi::{HidApi, HidDevice};
    use std::time::Duration;

    /// Send `cmd` and read the answer, again while the device says it's busy.
    fn ask(dev: &HidDevice, m: &Model, cmd: (u8, u8)) -> Result<Answer, String> {
        let mut out = [0u8; REPORT_LEN + 1]; // report id 0 first
        out[1..].copy_from_slice(&request(m.tid, cmd));
        dev.send_feature_report(&out).map_err(|e| e.to_string())?;
        // Windows sleeps in steps of a millisecond or more.
        let wait = Duration::from_micros(u64::from(m.wait_us.max(2_000)));
        let mut last = Answer::Busy;
        for _ in 0..3 {
            std::thread::sleep(wait);
            let mut back = [0u8; REPORT_LEN + 1];
            let n = dev.get_feature_report(&mut back).map_err(|e| e.to_string())?;
            if n < REPORT_LEN {
                return Ok(Answer::Other);
            }
            last = parse(&back[1..], cmd);
            if last != Answer::Busy {
                break;
            }
        }
        Ok(last)
    }

    pub fn poll(api: &HidApi, cache: &mut Cache, log: &mut Vec<String>) -> Vec<Reading> {
        let mut out = Vec::new();
        let mut pids: Vec<u16> = api.device_list().filter(|d| d.vendor_id() == VID).map(|d| d.product_id()).collect();
        pids.sort_unstable();
        pids.dedup();
        for pid in pids {
            let Some(m) = model_for(pid) else { continue };
            // The collections on the interface that takes requests; the one
            // that answered last time first.
            let mut paths: Vec<std::ffi::CString> = api
                .device_list()
                .filter(|d| d.vendor_id() == VID && d.product_id() == pid)
                .filter(|d| d.interface_number() == i32::from(m.iface) || (m.iface == 0 && d.interface_number() < 0))
                .map(|d| d.path().to_owned())
                .collect();
            if let Some(p) = cache.paths.get(&pid) {
                if let Some(i) = paths.iter().position(|x| x == p) {
                    let p = paths.remove(i);
                    paths.insert(0, p);
                }
            }
            let mut answered = None;
            let mut errors = Vec::new();
            for path in &paths {
                let dev = match api.open_path(path) {
                    Ok(d) => d,
                    Err(e) => {
                        errors.push(e.to_string());
                        continue;
                    }
                };
                match ask(&dev, m, BATTERY) {
                    Ok(Answer::Other) => errors.push("unexpected answer".into()),
                    Ok(battery) => {
                        let charging = if matches!(battery, Answer::Value(_)) {
                            ask(&dev, m, CHARGING).unwrap_or(Answer::Other)
                        } else {
                            Answer::Other
                        };
                        log.push(format!("{} ({:04x}): battery {battery:?}, charging {charging:?}", m.name, pid));
                        cache.paths.insert(pid, path.clone());
                        answered = Some((battery, charging));
                        break;
                    }
                    Err(e) => errors.push(e),
                }
            }
            if answered.is_none() {
                cache.paths.remove(&pid);
                log.push(format!("{} ({:04x}): no answer on interface {} ({})", m.name, pid, m.iface, errors.join("; ")));
            }
            if let Some(status) = shown(m, cache, answered) {
                out.push(Reading { key: key_for(m), kind: m.kind, name: m.name.to_string(), status, source: source(m), buds: None, check: None });
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_match_the_protocol() {
        let r = request(0x1f, BATTERY);
        assert_eq!(&r[..8], &[0x00, 0x1f, 0x00, 0x00, 0x00, 0x02, 0x07, 0x80]);
        assert!(r[8..88].iter().all(|&b| b == 0));
        // Checksum: 0x02 ^ 0x07 ^ 0x80.
        assert_eq!(r[88], 0x85);
        assert_eq!(r[89], 0);
        let c = request(0x9f, CHARGING);
        assert_eq!((c[1], c[7], c[88]), (0x9f, 0x84, 0x02 ^ 0x07 ^ 0x84));
    }

    #[test]
    fn only_read_requests_are_ever_built() {
        // Class 0x07, ids 0x80 and 0x84 are "get"s; Razer "set"s have the
        // top bit of the id clear. Nothing else is sent.
        for cmd in [BATTERY, CHARGING] {
            assert_eq!(cmd.0, 0x07);
            assert!(cmd.1 & 0x80 != 0, "a get request");
        }
    }

    fn answer(status: u8, cmd: (u8, u8), value: u8) -> [u8; REPORT_LEN] {
        let mut a = request(0x1f, cmd);
        a[0] = status;
        a[9] = value;
        a
    }

    #[test]
    fn answers() {
        assert_eq!(parse(&answer(0x02, BATTERY, 255), BATTERY), Answer::Value(255));
        assert_eq!(parse(&answer(0x01, BATTERY, 0), BATTERY), Answer::Busy);
        assert_eq!(parse(&answer(0x04, BATTERY, 0), BATTERY), Answer::Unreachable);
        assert_eq!(parse(&answer(0x05, BATTERY, 0), BATTERY), Answer::NotSupported);
        // Another app's answer, or a short one.
        assert_eq!(parse(&answer(0x02, CHARGING, 1), BATTERY), Answer::Other);
        assert_eq!(parse(&[0x02; 10], BATTERY), Answer::Other);
        assert_eq!((percent(255), percent(128), percent(0), percent(3)), (100, 50, 0, 1));
    }

    #[test]
    fn statuses() {
        let wireless = model_for(0x00C1).unwrap();
        let wired = model_for(0x00C0).unwrap();
        assert_eq!(status(wireless, Answer::Value(204), Answer::Value(0)), Some(Status::Online { level: 80, charging: false }));
        assert_eq!(status(wireless, Answer::Value(204), Answer::Value(1)), Some(Status::Online { level: 80, charging: true }));
        assert_eq!(status(wireless, Answer::Value(0), Answer::Other), Some(Status::Offline), "asleep");
        assert_eq!(status(wireless, Answer::Unreachable, Answer::Other), Some(Status::Offline));
        assert_eq!(status(wired, Answer::Value(100), Answer::NotSupported), Some(Status::Online { level: 39, charging: true }));
        assert_eq!(status(wireless, Answer::Other, Answer::Other), None);
    }

    #[test]
    fn one_missed_answer_keeps_the_device() {
        let (m, mut c) = (model_for(0x00C1).unwrap(), Cache::default());
        assert_eq!(shown(m, &mut c, None), None, "never answered");
        assert_eq!(shown(m, &mut c, Some((Answer::Other, Answer::Other))), None);
        let on = Some(Status::Online { level: 80, charging: false });
        assert_eq!(shown(m, &mut c, Some((Answer::Value(204), Answer::Value(0)))), on);
        assert_eq!(shown(m, &mut c, None), Some(Status::Offline));
        for a in [Answer::Busy, Answer::Other] {
            assert_eq!(shown(m, &mut c, Some((a, Answer::Other))), Some(Status::Offline));
        }
        assert_eq!(shown(m, &mut c, Some((Answer::Value(204), Answer::Value(0)))), on);
    }

    #[test]
    fn model_table() {
        let mut pids: Vec<u16> = MODELS.iter().map(|m| m.pid).collect();
        pids.sort_unstable();
        let n = pids.len();
        pids.dedup();
        assert_eq!(pids.len(), n, "each product id once");
        for m in MODELS {
            assert!(m.name.starts_with("Razer "), "{}", m.name);
            assert!(matches!(m.tid, 0x1f | 0x3f | 0x9f | 0xff), "{}", m.name);
            assert!(matches!(m.iface, 0 | 2 | 3), "{}", m.name);
            assert!(matches!(m.kind, Kind::Mouse | Kind::Keyboard));
        }
        // Cable and dongle: one icon.
        assert_eq!(key_for(model_for(0x00C0).unwrap()), key_for(model_for(0x00C1).unwrap()));
        assert_eq!(key_for(model_for(0x00C1).unwrap()), "rz:razer viper v3 pro");
        assert_eq!(model_for(0x025C).unwrap().kind, Kind::Keyboard);
        assert!(model_for(0x0084).is_none(), "wired-only mice aren't listed");
    }
}
