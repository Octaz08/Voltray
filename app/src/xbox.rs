//! Xbox controllers through Windows' own game controller API
//! (Windows.Gaming.Input): on the Xbox Wireless Adapter, a USB cable or
//! Bluetooth. It gives a percentage and whether the controller is charging,
//! which Bluetooth alone never says.
//!
//! A controller on Bluetooth is also read by the Bluetooth provider. It keeps
//! its icon: `merge` gives it the charging state from here, and when the same
//! controller moves to its USB cable (Bluetooth then says it's off), the
//! cable's reading goes on that icon too.

use crate::model::{clamp_pct, Kind, Reading, Status};

pub const SOURCE_WIRELESS: &str = "Xbox wireless";
pub const SOURCE_CABLE: &str = "USB cable";

/// Percentage from Windows' battery report (milliwatt-hours left and when full).
pub fn percent(remaining: i32, full: i32) -> Option<u8> {
    if full <= 0 || remaining < 0 {
        return None;
    }
    Some(clamp_pct(((remaining as f64) * 100.0 / (full as f64)).round() as i32))
}

/// Short stable id from Windows' per-device id, so the raw id never ends up in a key.
pub fn key_for(non_roamable_id: &str) -> String {
    let mut h: u32 = 0x811c_9dc5;
    for b in non_roamable_id.bytes() {
        h ^= u32::from(b);
        h = h.wrapping_mul(0x0100_0193);
    }
    format!("xb:{h:08x}")
}

/// More controllers than anyone has on.
const PADS_MAX: u32 = 16;

/// A list from Windows read by its size and one place at a time. Never walk
/// Windows' controller list with an iterator: on Windows 11 its `GetMany`
/// gives the same controller again and again, so the walk never ends and
/// fills the memory (seen with one Xbox controller on Bluetooth).
fn by_place<T>(size: u32, get: impl Fn(u32) -> Option<T>) -> Vec<T> {
    (0..size.min(PADS_MAX)).filter_map(get).collect()
}

fn is_xbox_bluetooth(r: &Reading) -> bool {
    r.kind == Kind::Controller && r.source.starts_with("Bluetooth (Windows)") && r.name.to_lowercase().contains("xbox")
}

fn level(s: Status) -> Option<u8> {
    match s {
        Status::Online { level, .. } => Some(level),
        Status::Offline | Status::Silent => None,
    }
}

/// Fold the Xbox readings into the others.
///
/// 1. Each wireless Xbox reading is paired with an online Bluetooth Xbox
///    controller, closest level first. The Bluetooth reading keeps its icon,
///    name and level and takes the charging state; the Xbox reading is dropped.
/// 2. A cable reading takes the place of a Bluetooth Xbox controller that went
///    off (it switched to its cable), on the same icon.
/// 3. Whatever is left (the Xbox Wireless Adapter, a cable with no Bluetooth
///    history) gets its own icon.
pub fn merge(out: &mut Vec<Reading>, pads: Vec<Reading>) {
    let mut left: Vec<Reading> = Vec::new();
    let (wireless, cable): (Vec<Reading>, Vec<Reading>) = pads.into_iter().partition(|p| p.source == SOURCE_WIRELESS);

    let mut wireless = wireless;
    // Pair by closest level, best pairs first.
    loop {
        let mut best: Option<(usize, usize, i32)> = None;
        for (wi, w) in wireless.iter().enumerate() {
            let Some(wl) = level(w.status) else { continue };
            for (bi, b) in out.iter().enumerate() {
                if !is_xbox_bluetooth(b) {
                    continue;
                }
                let Some(bl) = level(b.status) else { continue };
                let d = (i32::from(wl) - i32::from(bl)).abs();
                if best.is_none_or(|(_, _, bd)| d < bd) {
                    best = Some((wi, bi, d));
                }
            }
        }
        let Some((wi, bi, _)) = best else { break };
        let w = wireless.remove(wi);
        let b = &mut out[bi];
        if let (Status::Online { charging: true, .. }, Status::Online { level, .. }) = (w.status, b.status) {
            b.status = Status::Online { level, charging: true };
        }
        // Mark it so it isn't paired twice.
        b.source = "Bluetooth (Windows, Xbox)";
    }
    left.extend(wireless);

    for c in cable {
        match out.iter_mut().find(|b| is_xbox_bluetooth(b) && b.status == Status::Offline) {
            Some(b) => {
                b.status = c.status;
                b.source = SOURCE_CABLE;
            }
            None => left.push(c),
        }
    }
    for b in out.iter_mut() {
        if b.source == "Bluetooth (Windows, Xbox)" {
            b.source = "Bluetooth (Windows)";
        }
    }
    out.extend(left);
}

#[cfg(windows)]
pub use io::poll;

#[cfg(windows)]
mod io {
    use super::*;
    use crate::catalog::Open;
    use std::sync::atomic::{AtomicBool, Ordering};
    use windows::Gaming::Input::{Gamepad, RawGameController};
    use windows::System::Power::BatteryStatus;

    static TOUCHED: AtomicBool = AtomicBool::new(false);

    fn pads() -> windows::core::Result<Vec<Gamepad>> {
        let list = Gamepad::Gamepads()?;
        Ok(by_place(list.Size()?, |i| list.GetAt(i).ok()))
    }

    pub fn poll(log: &mut Vec<String>) -> Vec<Reading> {
        unsafe {
            // Any apartment works for these calls; this only makes sure COM is
            // initialised on the polling thread.
            let _ = windows_sys::Win32::System::Com::CoInitializeEx(
                std::ptr::null(),
                windows_sys::Win32::System::Com::COINIT_MULTITHREADED as u32,
            );
        }
        let mut list = match pads() {
            Ok(l) => l,
            Err(e) => {
                log.push(format!("Xbox: game controller list unavailable: {e}"));
                return Vec::new();
            }
        };
        // Windows fills the list a moment after the first call.
        if list.is_empty() && !TOUCHED.swap(true, Ordering::Relaxed) {
            std::thread::sleep(std::time::Duration::from_millis(400));
            list = pads().unwrap_or_default();
        }
        TOUCHED.store(true, Ordering::Relaxed);

        let mut out = Vec::new();
        for pad in list {
            let raw = RawGameController::FromGameController(&pad).ok();
            let vid = raw.as_ref().and_then(|r| r.HardwareVendorId().ok()).unwrap_or(0);
            let pid = raw.as_ref().and_then(|r| r.HardwareProductId().ok()).unwrap_or(0);
            if vid == crate::playstation::VID {
                continue; // read from its own reports
            }
            // Asked on its own dongle: here it would only ever say 100 %.
            if crate::catalog::models_for(vid, pid).any(|m| m.kind == Kind::Controller && !m.open.contains(&Open::Pad)) {
                log.push(format!("Xbox {vid:04x}:{pid:04x}: read with the other brands"));
                continue;
            }
            let name = raw
                .as_ref()
                .and_then(|r| r.DisplayName().ok())
                .map(|s| s.to_string_lossy())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "Xbox controller".to_string());
            let id = raw.as_ref().and_then(|r| r.NonRoamableId().ok()).map(|s| s.to_string_lossy()).unwrap_or_default();
            let wireless = pad.IsWireless().unwrap_or(false);

            // The log goes in the report people share, and the name may be one the
            // owner picked: only the ids are noted.
            let Ok(report) = pad.TryGetBatteryReport() else {
                log.push(format!("Xbox {vid:04x}:{pid:04x}: no battery report"));
                continue;
            };
            let status = report.Status().unwrap_or(BatteryStatus::NotPresent);
            if status == BatteryStatus::NotPresent {
                log.push(format!("Xbox {vid:04x}:{pid:04x}: no battery (wired pad)"));
                continue;
            }
            let remaining = report.RemainingCapacityInMilliwattHours().and_then(|v| v.Value()).ok();
            let full = report.FullChargeCapacityInMilliwattHours().and_then(|v| v.Value()).ok();
            let Some(level) = remaining.zip(full).and_then(|(r, f)| percent(r, f)) else {
                log.push(format!("Xbox {vid:04x}:{pid:04x}: battery report without a level ({status:?})"));
                continue;
            };
            // Idle: on external power but not charging, i.e. full.
            let charging = status == BatteryStatus::Charging || status == BatteryStatus::Idle;
            log.push(format!(
                "Xbox {vid:04x}:{pid:04x}: {level}% ({status:?}, {} mWh of {}){}",
                remaining.unwrap_or(0),
                full.unwrap_or(0),
                if wireless { ", wireless" } else { ", cable" }
            ));
            out.push(Reading {
                key: key_for(&id),
                kind: Kind::Controller,
                name,
                status: Status::Online { level, charging },
                source: if wireless { SOURCE_WIRELESS } else { SOURCE_CABLE },
                buds: None,
                check: None,
            });
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(key: &str, name: &str, status: Status, source: &'static str) -> Reading {
        Reading { key: key.into(), kind: Kind::Controller, name: name.into(), status, source, buds: None, check: None }
    }
    fn on(level: u8, charging: bool) -> Status {
        Status::Online { level, charging }
    }

    #[test]
    fn percent_from_report() {
        assert_eq!(percent(660, 1000), Some(66));
        assert_eq!(percent(1, 3), Some(33));
        assert_eq!(percent(1200, 1000), Some(100));
        assert_eq!(percent(10, 0), None);
        assert_eq!(percent(-1, 100), None);
    }

    #[test]
    fn a_list_that_never_ends_is_read_once() {
        // Windows' list answers for ever, whatever its size says.
        let endless = |_| Some("Xbox Wireless Controller");
        assert_eq!(by_place(1, endless), ["Xbox Wireless Controller"]);
        assert!(by_place(0, endless).is_empty());
        assert_eq!(by_place(u32::MAX, endless).len(), PADS_MAX as usize);
        // One that left in between is skipped.
        assert_eq!(by_place(3, |i| (i != 1).then_some(i)), [0, 2]);
    }

    #[test]
    fn key_hides_the_raw_id() {
        let k = key_for(r"{wgi/nrid/]Xk\4-FR[N5-H5Z\-d}");
        assert!(k.starts_with("xb:") && k.len() == 11);
        assert_eq!(k, key_for(r"{wgi/nrid/]Xk\4-FR[N5-H5Z\-d}"));
        assert_ne!(k, key_for("other"));
    }

    #[test]
    fn bluetooth_controller_keeps_its_icon_and_gets_charging() {
        let mut out = vec![
            r("bt:A1B2C3D4E5F6", "Xbox Wireless Controller", on(74, false), "Bluetooth (Windows)"),
            r("ss:2232", "SteelSeries Arctis Nova 5", on(50, false), "SteelSeries dongle"),
        ];
        merge(&mut out, vec![r("xb:1", "Xbox Wireless Controller", on(70, true), SOURCE_WIRELESS)]);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].key, "bt:A1B2C3D4E5F6");
        assert_eq!(out[0].status, on(74, true));
        assert_eq!(out[0].source, "Bluetooth (Windows)");
    }

    #[test]
    fn adapter_controller_gets_its_own_icon() {
        let mut out = vec![r("bt:A1B2C3D4E5F6", "Xbox Wireless Controller", on(74, false), "Bluetooth (Windows)")];
        merge(
            &mut out,
            vec![
                r("xb:1", "Xbox Wireless Controller", on(72, false), SOURCE_WIRELESS),
                r("xb:2", "Xbox Wireless Controller", on(20, false), SOURCE_WIRELESS),
            ],
        );
        // The 72% one pairs with Bluetooth (closest level), the 20% one is on the adapter.
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].status, on(74, false));
        assert_eq!(out[1].key, "xb:2");
        assert_eq!(out[1].status, on(20, false));
    }

    #[test]
    fn cable_takes_over_a_bluetooth_controller_that_went_off() {
        let mut out = vec![r("bt:A1B2C3D4E5F6", "Xbox Wireless Controller", Status::Offline, "Bluetooth (Windows)")];
        merge(&mut out, vec![r("xb:9", "Xbox Controller", on(66, true), SOURCE_CABLE)]);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].key, "bt:A1B2C3D4E5F6");
        assert_eq!(out[0].name, "Xbox Wireless Controller");
        assert_eq!(out[0].status, on(66, true));
        assert_eq!(out[0].source, SOURCE_CABLE);
    }

    #[test]
    fn other_bluetooth_devices_are_left_alone() {
        let mut out = vec![r("bt:111111111111", "DualSense Wireless Controller", on(50, false), "Bluetooth (Windows)")];
        merge(&mut out, vec![r("xb:1", "Xbox Wireless Controller", on(80, true), SOURCE_WIRELESS)]);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].status, on(50, false));
        assert_eq!(out[1].key, "xb:1");
    }
}
