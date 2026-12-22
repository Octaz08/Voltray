//! PlayStation controllers (DualSense, DualSense Edge, DualShock 4) over USB
//! or Bluetooth. Windows never shows their battery, but the controller puts it
//! in the input reports it sends all the time. Offsets and values follow
//! Linux's hid-playstation driver.
//!
//! Over USB Voltray only listens. Over Bluetooth a controller starts in a short
//! report that has no battery, and switches to the full one, until it
//! disconnects, once an app reads its calibration (Steam, DS4Windows and games
//! with native support do). Games that use the controller through DirectInput
//! don't see it in that mode, so Voltray never asks by itself: the controller
//! shows as connected, without a level (`Status::Silent`), and its page has a
//! switch, off by default, that lets Voltray ask. That one read (`ASK`) is all
//! that's ever sent, and nothing in what comes back is kept.

use crate::model::{clamp_pct, Status};

pub const VID: u16 = 0x054c;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    DualSense,
    DualShock4,
}

pub struct Model {
    pub name: &'static str,
    pub pids: &'static [u16],
    pub family: Family,
}

pub static MODELS: &[Model] = &[
    Model { name: "DualSense", pids: &[0x0ce6], family: Family::DualSense },
    Model { name: "DualSense Edge", pids: &[0x0df2], family: Family::DualSense },
    Model { name: "DualShock 4", pids: &[0x05c4, 0x09cc], family: Family::DualShock4 },
];

pub fn model_for(pid: u16) -> Option<&'static Model> {
    MODELS.iter().find(|m| m.pids.contains(&pid))
}

/// The switch on the controller's page (HKCU\Software\Voltray): 1 lets Voltray
/// ask a controller on Bluetooth for its full reports.
pub const ALLOWED: &str = "PlayStationBluetooth";

/// The feature report whose reading makes a controller on Bluetooth send full
/// reports: its motion calibration, the same number for all of them (Linux's
/// hid-playstation reads it as it connects).
pub const ASK: u8 = 0x05;

/// A controller that still sends short reports after this many asks is left alone
/// until it reconnects.
pub const MAX_ASKS: u8 = 3;

/// Whether to ask a controller that gave no level for its full reports.
pub fn may_ask(bluetooth: bool, allowed: bool, asked: u8) -> bool {
    bluetooth && allowed && asked < MAX_ASKS
}

/// Whether a device is one whose level over Bluetooth waits for the switch.
pub fn waits_for_switch(key: &str, source: &str) -> bool {
    key.starts_with("ps:") && source.starts_with("Bluetooth")
}

/// What one input report says about the battery.
#[derive(Debug, PartialEq, Eq)]
pub enum Parsed {
    Battery(Status),
    /// The controller reports a battery error (too hot, too cold, faulty).
    Error(u8),
    /// A report without the battery: the short Bluetooth one, or another kind.
    NoBattery,
}

/// DualSense status byte: low nibble is the level in tenths, high nibble the
/// power state (0 on battery, 1 charging, 2 full, others are errors).
pub fn dualsense_status(b: u8) -> Parsed {
    let level = clamp_pct(i32::from(b & 0x0f) * 10 + 5);
    match b >> 4 {
        0x0 => Parsed::Battery(Status::Online { level, charging: false }),
        0x1 => Parsed::Battery(Status::Online { level, charging: true }),
        // Full while plugged in: shown as charging at 100%, like Logitech's "full".
        0x2 => Parsed::Battery(Status::Online { level: 100, charging: true }),
        e => Parsed::Error(e),
    }
}

/// DualShock 4 status byte: low nibble is the level, bit 4 says a cable is in.
/// On the cable 0..9 means charging and 10 or 11 full.
pub fn dualshock4_status(b: u8) -> Parsed {
    let data = b & 0x0f;
    if b & 0x10 == 0 {
        return Parsed::Battery(Status::Online { level: clamp_pct(i32::from(data) * 10 + 5), charging: false });
    }
    match data {
        0..=9 => Parsed::Battery(Status::Online { level: i32::from(data * 10 + 5) as u8, charging: true }),
        10 | 11 => Parsed::Battery(Status::Online { level: 100, charging: true }),
        e => Parsed::Error(e),
    }
}

/// One input report as hidapi returns it (report id first). `bluetooth` says
/// how the controller is connected: Windows pads every report to the longest
/// one, so the length alone can't tell the short Bluetooth report from the
/// USB one.
pub fn parse_report(family: Family, bluetooth: bool, r: &[u8]) -> Parsed {
    let at = match (family, bluetooth, r.first()) {
        (Family::DualSense, false, Some(0x01)) => 53,
        (Family::DualSense, true, Some(0x31)) => 54,
        (Family::DualShock4, false, Some(0x01)) => 30,
        (Family::DualShock4, true, Some(0x11)) => 32,
        _ => return Parsed::NoBattery,
    };
    match (family, r.get(at)) {
        (Family::DualSense, Some(&b)) => dualsense_status(b),
        (Family::DualShock4, Some(&b)) => dualshock4_status(b),
        (_, None) => Parsed::NoBattery,
    }
}

/// A controller seen on one connection.
#[derive(Clone, Debug, PartialEq)]
pub struct Seen {
    pub model: &'static str,
    pub bluetooth: bool,
    pub status: Status,
}

/// Turn what was seen into readings. A controller charging on its cable while
/// still paired can show up on both links: the USB one wins. Two controllers
/// of the same model get "2", "3" after the name.
pub fn readings(mut seen: Vec<Seen>) -> Vec<crate::model::Reading> {
    // Drop one Bluetooth entry per USB entry of the same model.
    let mut i = 0;
    while i < seen.len() {
        let s = &seen[i];
        if !s.bluetooth {
            let model = s.model;
            if let Some(j) = seen.iter().position(|o| o.bluetooth && o.model == model) {
                seen.remove(j);
                if j < i {
                    i -= 1;
                }
            }
        }
        i += 1;
    }
    // USB first so the cable reading gets the plain name.
    seen.sort_by_key(|s| (s.model, s.bluetooth));
    let mut out = Vec::new();
    let mut count: Vec<(&str, u32)> = Vec::new();
    for s in seen {
        let n = match count.iter_mut().find(|c| c.0 == s.model) {
            Some(c) => {
                c.1 += 1;
                c.1
            }
            None => {
                count.push((s.model, 1));
                1
            }
        };
        let (key, name) = if n == 1 {
            (format!("ps:{}", s.model.to_ascii_lowercase()), s.model.to_string())
        } else {
            (format!("ps:{}:{n}", s.model.to_ascii_lowercase()), format!("{} {n}", s.model))
        };
        out.push(crate::model::Reading {
            key,
            kind: crate::model::Kind::Controller,
            name,
            status: s.status,
            source: if s.bluetooth { "Bluetooth (PlayStation)" } else { "USB cable" },
            buds: None,
            check: None,
        });
    }
    out
}

/// Controllers that gave their level lately stay, greyed, once they're off:
/// `known` holds their keys, and any that isn't in `out` is added.
pub fn add_off(out: &mut Vec<crate::model::Reading>, known: &mut std::collections::BTreeSet<String>) {
    known.extend(out.iter().filter(|r| matches!(r.status, Status::Online { .. })).map(|r| r.key.clone()));
    for key in known.iter() {
        if out.iter().any(|r| r.key == *key) {
            continue;
        }
        let Some(name) = name_of(key) else { continue };
        out.push(crate::model::Reading {
            key: key.clone(),
            kind: crate::model::Kind::Controller,
            name,
            status: Status::Offline,
            source: "Bluetooth (PlayStation)",
            buds: None,
            check: None,
        });
    }
}

/// "DualSense 2" for the key "ps:dualsense:2".
fn name_of(key: &str) -> Option<String> {
    let mut parts = key.strip_prefix("ps:")?.splitn(2, ':');
    let model = parts.next()?;
    let name = MODELS.iter().map(|m| m.name).find(|n| n.eq_ignore_ascii_case(model))?;
    Some(parts.next().map_or_else(|| name.to_string(), |n| format!("{name} {n}")))
}

#[cfg(windows)]
pub use io::{poll, Cache};

#[cfg(windows)]
mod io {
    use super::*;
    use crate::model::Reading;
    use hidapi::{HidApi, HidDevice};
    use std::collections::{BTreeSet, HashMap};
    use std::time::{Duration, Instant};

    #[derive(Default)]
    pub struct Cache {
        /// How many times each connected controller was asked, by its path.
        asked: HashMap<String, u8>,
        /// The controllers that gave their level lately, by key.
        known: BTreeSet<String>,
    }

    impl Cache {
        /// The controllers the history saw lately, by their keys.
        pub fn remember(&mut self, keys: &[String]) {
            self.known.extend(keys.iter().filter(|k| k.starts_with("ps:")).cloned());
        }
    }

    /// What listening for a while gave.
    enum Heard {
        Battery(Status),
        Error(String),
        /// Only reports without the battery, or none: in the short mode a
        /// controller lying still sends nothing.
        NoBattery,
    }

    fn listen(dev: &HidDevice, model: &Model, bluetooth: bool, wait: Duration) -> Heard {
        let mut buf = [0u8; 128];
        let deadline = Instant::now() + wait;
        while Instant::now() < deadline {
            match dev.read_timeout(&mut buf, 60) {
                Ok(0) => continue,
                Ok(n) => match parse_report(model.family, bluetooth, &buf[..n]) {
                    Parsed::Battery(s) => return Heard::Battery(s),
                    Parsed::Error(e) => return Heard::Error(format!("battery error 0x{e:x}")),
                    Parsed::NoBattery => {}
                },
                Err(e) => return Heard::Error(format!("read failed: {e}")),
            }
        }
        Heard::NoBattery
    }

    pub fn poll(api: &HidApi, cache: &mut Cache, log: &mut Vec<String>) -> Vec<Reading> {
        let allowed = crate::winutil::get_setting(ALLOWED) == Some(1);
        let mut here = Vec::new();
        let mut seen = Vec::new();
        for info in api.device_list().filter(|d| d.vendor_id() == VID) {
            let Some(model) = model_for(info.product_id()) else { continue };
            // The gamepad collection; skip any other collection of the same device.
            if !(info.usage_page() == 0x01 && info.usage() == 0x05) {
                continue;
            }
            let bluetooth = crate::report::is_bluetooth(info);
            let link = if bluetooth { "Bluetooth" } else { "USB" };
            let dev = match info.open_device(api) {
                Ok(d) => d,
                Err(e) => {
                    log.push(format!("{} ({link}): cannot open: {e}", model.name));
                    continue;
                }
            };
            let path = info.path().to_string_lossy().into_owned();
            // In full mode, and over USB, a report comes every few milliseconds.
            let mut heard = listen(&dev, model, bluetooth, Duration::from_millis(250));
            let asked = cache.asked.get(&path).copied().unwrap_or(0);
            if matches!(heard, Heard::NoBattery) && may_ask(bluetooth, allowed, asked) {
                cache.asked.insert(path.clone(), asked + 1);
                // As long as the longest one, or Windows refuses.
                let mut answer = [0u8; 64];
                answer[0] = ASK;
                match dev.get_feature_report(&mut answer) {
                    Ok(_) => heard = listen(&dev, model, bluetooth, Duration::from_millis(500)),
                    Err(e) => log.push(format!("{} (Bluetooth): asking for full reports failed: {e}", model.name)),
                }
            }
            match heard {
                Heard::Battery(status) => {
                    // It answers: it may be asked again if it goes back to short reports.
                    cache.asked.remove(&path);
                    seen.push(Seen { model: model.name, bluetooth, status });
                }
                Heard::NoBattery if bluetooth => {
                    log.push(format!(
                        "{} (Bluetooth): no level in its short reports ({})",
                        model.name,
                        if allowed { "asked for the full ones" } else { "not asked for the full ones: the switch on its page is off" }
                    ));
                    seen.push(Seen { model: model.name, bluetooth, status: Status::Silent });
                }
                Heard::NoBattery => log.push(format!("{} (USB): no report in 250 ms", model.name)),
                Heard::Error(e) => log.push(format!("{} ({link}): {e}", model.name)),
            }
            here.push(path);
        }
        // One that left starts again when it comes back.
        cache.asked.retain(|p, _| here.contains(p));
        let mut out = readings(seen);
        add_off(&mut out, &mut cache.known);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(id: u8, len: usize, at: usize, b: u8) -> Vec<u8> {
        let mut r = vec![0u8; len];
        r[0] = id;
        r[at] = b;
        r
    }

    #[test]
    fn dualsense_usb_and_bluetooth() {
        // USB report 0x01, 64 bytes: 7 tenths on battery.
        assert_eq!(
            parse_report(Family::DualSense, false, &report(0x01, 64, 53, 0x07)),
            Parsed::Battery(Status::Online { level: 75, charging: false })
        );
        // Bluetooth full report 0x31: charging at 4 tenths.
        assert_eq!(
            parse_report(Family::DualSense, true, &report(0x31, 78, 54, 0x14)),
            Parsed::Battery(Status::Online { level: 45, charging: true })
        );
        // Full on the cable.
        assert_eq!(
            parse_report(Family::DualSense, false, &report(0x01, 64, 53, 0x2a)),
            Parsed::Battery(Status::Online { level: 100, charging: true })
        );
        // 10 tenths would be 105: capped.
        assert_eq!(dualsense_status(0x0a), Parsed::Battery(Status::Online { level: 100, charging: false }));
        // Temperature error.
        assert_eq!(dualsense_status(0xb3), Parsed::Error(0xb));
    }

    #[test]
    fn short_bluetooth_report_has_no_battery() {
        // Windows pads the short 0x01 report to the longest report (78 bytes):
        // over Bluetooth it must not be read as the USB report.
        let padded = report(0x01, 78, 53, 0x00);
        assert_eq!(parse_report(Family::DualSense, true, &padded), Parsed::NoBattery);
        assert_eq!(parse_report(Family::DualShock4, true, &report(0x01, 78, 30, 0x00)), Parsed::NoBattery);
        // A USB report too short to hold the status byte.
        assert_eq!(parse_report(Family::DualSense, false, &[0x01, 0, 0]), Parsed::NoBattery);
        assert_eq!(parse_report(Family::DualSense, false, &[]), Parsed::NoBattery);
    }

    #[test]
    fn dualshock4_usb_and_bluetooth() {
        // On battery, 8 of 10.
        assert_eq!(
            parse_report(Family::DualShock4, true, &report(0x11, 78, 32, 0x08)),
            Parsed::Battery(Status::Online { level: 85, charging: false })
        );
        // Cable in, charging at 3.
        assert_eq!(
            parse_report(Family::DualShock4, false, &report(0x01, 64, 30, 0x13)),
            Parsed::Battery(Status::Online { level: 35, charging: true })
        );
        // Cable in, full.
        assert_eq!(dualshock4_status(0x1b), Parsed::Battery(Status::Online { level: 100, charging: true }));
        assert_eq!(dualshock4_status(0x1f), Parsed::Error(0xf));
    }

    #[test]
    fn asks_only_over_bluetooth_when_allowed() {
        assert!(may_ask(true, true, 0));
        assert!(!may_ask(true, false, 0), "the switch is off");
        assert!(!may_ask(false, true, 0), "USB gives the level by itself");
        assert!(!may_ask(true, true, MAX_ASKS), "it was asked enough");
        assert!(waits_for_switch("ps:dualsense", "Bluetooth (PlayStation)"));
        assert!(!waits_for_switch("ps:dualsense", "USB cable"));
        assert!(!waits_for_switch("bt:1", "Bluetooth (Windows)"));
    }

    #[test]
    fn a_silent_controller_still_shows() {
        let r = readings(vec![Seen { model: "DualSense", bluetooth: true, status: Status::Silent }]);
        assert_eq!((r.len(), r[0].status, r[0].key.as_str()), (1, Status::Silent, "ps:dualsense"));
    }

    #[test]
    fn models() {
        assert_eq!(model_for(0x0ce6).unwrap().name, "DualSense");
        assert_eq!(model_for(0x0df2).unwrap().name, "DualSense Edge");
        assert_eq!(model_for(0x09cc).unwrap().family, Family::DualShock4);
        assert!(model_for(0x0ba0).is_none()); // the DualShock 4 USB adapter
    }

    #[test]
    fn readings_prefer_usb_and_number_duplicates() {
        let on = |level| Status::Online { level, charging: false };
        let seen = vec![
            Seen { model: "DualSense", bluetooth: true, status: on(40) },
            Seen { model: "DualSense", bluetooth: false, status: Status::Online { level: 45, charging: true } },
            Seen { model: "DualShock 4", bluetooth: true, status: on(85) },
        ];
        let r = readings(seen);
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].key, "ps:dualsense");
        assert_eq!(r[0].source, "USB cable");
        assert_eq!(r[0].status, Status::Online { level: 45, charging: true });
        assert_eq!(r[1].name, "DualShock 4");
        assert_eq!(r[1].source, "Bluetooth (PlayStation)");

        let two = readings(vec![
            Seen { model: "DualSense", bluetooth: true, status: on(40) },
            Seen { model: "DualSense", bluetooth: true, status: on(90) },
        ]);
        assert_eq!(two.len(), 2);
        assert_eq!(two[0].key, "ps:dualsense");
        assert_eq!(two[1].key, "ps:dualsense:2");
        assert_eq!(two[1].name, "DualSense 2");
    }

    #[test]
    fn a_controller_that_is_off_stays() {
        let on = Status::Online { level: 65, charging: false };
        let mut known: std::collections::BTreeSet<String> = ["ps:dualsense:2", "ps:gone"].map(String::from).into();
        let mut out = readings(vec![Seen { model: "DualSense", bluetooth: true, status: on }]);
        add_off(&mut out, &mut known);
        // One the history saw is off; a model that no longer exists is left out.
        assert_eq!(out.iter().map(|r| (r.name.as_str(), r.status)).collect::<Vec<_>>(), [("DualSense", on), ("DualSense 2", Status::Offline)]);
        // Both off now.
        let mut out = Vec::new();
        add_off(&mut out, &mut known);
        assert_eq!(out.iter().map(|r| r.key.as_str()).collect::<Vec<_>>(), ["ps:dualsense", "ps:dualsense:2"]);
        // One that never gave its level isn't remembered.
        let mut known = Default::default();
        add_off(&mut readings(vec![Seen { model: "DualShock 4", bluetooth: true, status: Status::Silent }]), &mut known);
        assert!(known.is_empty());
    }
}
