//! Diagnostics report: what was found, and every HID interface and Bluetooth
//! battery Windows exposes. Useful to add support for a device that isn't
//! detected yet.

use crate::model::{Reading, Status};
use crate::providers::{self, State};
use crate::found::HidInfo;
use crate::{bluetooth, catalog, logitech, playstation, razer, steelseries};
use hidapi::HidApi;
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::PathBuf;

fn status_text(r: &Reading) -> String {
    match r.status {
        Status::Online { level, charging: true } => format!("{level:>3}% charging"),
        Status::Online { level, charging: false } => format!("{level:>3}%"),
        Status::Offline => "off / asleep".to_string(),
        Status::Silent => "connected, no level".to_string(),
    }
}

/// A HID interface that belongs to a Bluetooth device: its product string is
/// often the name the owner gave it, so it's never shared.
pub fn is_bluetooth(d: &hidapi::DeviceInfo) -> bool {
    if matches!(d.bus_type(), hidapi::BusType::Bluetooth) {
        return true;
    }
    let p = d.path().to_string_lossy().to_ascii_lowercase();
    p.contains("bthenum") || p.contains("bthledevice") || p.contains("{00001124-") || p.contains("{00001812-")
}

/// HID interfaces for the compatibility list and the offline checks.
pub fn hid_list(api: &HidApi) -> Vec<HidInfo> {
    api.device_list()
        .filter(|d| !is_bluetooth(d))
        .map(|d| HidInfo {
            vid: d.vendor_id(),
            pid: d.product_id(),
            usage_page: d.usage_page(),
            usage: d.usage(),
            product: d.product_string().unwrap_or("").trim().to_string(),
        })
        .collect()
}

/// First line of the report the menu opens and `--list` writes.
pub const SAFE_LINE: &str = "Safe to share: folder paths, your user name, the PC name and Bluetooth names and addresses are removed.";

/// The full report, with the program's folder and every name (`--list --full` only).
pub fn build(api: &HidApi, state: &mut State) -> String {
    let (readings, log) = providers::poll_all(api, state);
    build_from(&readings, &log, api, false)
}

/// The report the "Diagnostics report" menu item opens: the same cleaned text
/// "Fix a problem" would send, so whatever the user pastes somewhere is safe.
pub fn build_safe(api: &HidApi, state: &mut State) -> String {
    let (readings, log) = providers::poll_all(api, state);
    let bt = bluetooth::found();
    let text = crate::help::mask(&build_from(&readings, &log, api, true), &readings, &bt);
    format!("{SAFE_LINE}\n\n{text}")
}

/// The report from readings already taken. `share`: the version meant to
/// leave the PC, without the program's folder or Bluetooth names (the rest is
/// masked by `found::mask_report`).
pub fn build_from(readings: &[Reading], log: &[String], api: &HidApi, share: bool) -> String {
    let mut s = String::new();
    let _ = writeln!(s, "Voltray {} - diagnostics report", env!("CARGO_PKG_VERSION"));
    if !share {
        if let Ok(exe) = std::env::current_exe() {
            let _ = writeln!(s, "Running from: {}", exe.display());
        }
    }
    s += "\n";

    s += "Batteries found\n---------------\n";
    if readings.is_empty() {
        s += "  (none)\n";
    }
    for r in readings {
        let name = if share && crate::help::name_from_windows(r) { "<bluetooth device>" } else { r.name.as_str() };
        let _ = writeln!(s, "  {:<9} {:<40} {:<14} via {}", r.kind.en(), name, status_text(r), r.source);
    }

    s += "\nNotes\n-----\n";
    if log.is_empty() {
        s += "  (none)\n";
    }
    for l in log {
        let _ = writeln!(s, "  {l}");
    }

    s += "\nHID interfaces\n--------------\n";
    let mut devs: Vec<_> = api.device_list().collect();
    devs.sort_by_key(|d| (d.vendor_id(), d.product_id(), d.interface_number(), d.usage_page(), d.usage()));
    for d in devs {
        if share && is_bluetooth(d) {
            let _ = writeln!(s, "  {:04X}:{:04X}  (Bluetooth device, name hidden)", d.vendor_id(), d.product_id());
            continue;
        }
        let mark = match (d.vendor_id(), d.usage_page()) {
            (steelseries::VID, _) if steelseries::model_for(d.product_id()).is_some() => {
                if crate::tried::tried("SteelSeries dongle", &format!("ss:{:04x}", d.product_id()), "") {
                    "<- SteelSeries, supported"
                } else {
                    "<- SteelSeries, supported (not confirmed yet)"
                }
            }
            (steelseries::VID, _) => "<- SteelSeries, model not in the table",
            (logitech::VID, 0xff00) => "<- Logitech HID++",
            (logitech::VID, 0xff43) if logitech::is_headset(d.product_id()) => "<- Logitech headset, HID++",
            (v, _) if catalog::known(v, d.product_id(), d.product_string().unwrap_or_default()).is_some() => "<- supported (not confirmed yet)",
            (razer::VID, _) if razer::model_for(d.product_id()).is_some() => "<- Razer, supported (not confirmed yet)",
            (razer::VID, _) => "<- Razer, model not in the table",
            (playstation::VID, 0x01) if playstation::model_for(d.product_id()).is_some() => "<- PlayStation controller, supported (not confirmed yet)",
            _ => "",
        };
        let _ = writeln!(
            s,
            "  {:04X}:{:04X}  if {:>2}  usage {:04X}:{:04X}  {} / {}  {}",
            d.vendor_id(),
            d.product_id(),
            d.interface_number(),
            d.usage_page(),
            d.usage(),
            d.manufacturer_string().unwrap_or("?").trim(),
            d.product_string().unwrap_or("?").trim(),
            mark
        );
    }

    s += "\nBluetooth devices with a battery level (as Windows reports it)\n--------------------------------------------------------------\n";
    if share {
        let bt = bluetooth::found();
        if bt.is_empty() {
            s += "  (none)\n";
        }
        for d in bt {
            let _ = writeln!(s, "  <bluetooth device>  {:>3}%  {}", d.level, if d.connected { "connected" } else { "disconnected" });
        }
    } else {
        let bt = bluetooth::describe();
        if bt.is_empty() {
            s += "  (none)\n";
        }
        for l in bt {
            let _ = writeln!(s, "  {l}");
        }
    }
    // No name or address in these, shared or not.
    s += "\nBluetooth devices connected without a level\n------------------------------------------\n";
    let (silent, _) = bluetooth::connected();
    if silent.is_empty() {
        s += "  (none)\n";
    }
    for b in silent {
        let ids = b.ids.map_or("no ids".into(), |i| format!("{:04x}:{:04x}{}", i.vid, i.pid, if i.usb { "" } else { " (Bluetooth's list)" }));
        let _ = writeln!(s, "  {ids}  {:?}  classic {} low energy {}  class {:06x}  {}", b.kind(), b.classic, b.low_energy, b.class.unwrap_or(0), b.services_line());
    }
    s
}

fn report_path() -> PathBuf {
    if crate::store::packaged() {
        // What a package writes to the temp folder is only visible to itself: Notepad wouldn't find it.
        if let Some(dir) = crate::store::data_dir() {
            return dir.join("voltray-report.txt");
        }
    }
    std::env::temp_dir().join("voltray-report.txt")
}

pub fn save_and_open(text: &str) {
    let path = report_path();
    if std::fs::write(&path, text).is_ok() {
        crate::winutil::notepad(&path);
    }
}

/// `voltray --list`: print to the console it was started from, or open
/// the report in Notepad when started by double-click.
pub fn run_list(full: bool) {
    let api = match HidApi::new() {
        Ok(a) => a,
        Err(e) => {
            crate::winutil::message_box("Voltray", &format!("Could not access HID devices: {e}"));
            return;
        }
    };
    let text = if full { build(&api, &mut State::default()) } else { build_safe(&api, &mut State::default()) };
    let path = report_path();
    let _ = std::fs::write(&path, &text);

    use windows_sys::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
    if unsafe { AttachConsole(ATTACH_PARENT_PROCESS) } != 0 {
        if let Ok(mut con) = std::fs::OpenOptions::new().write(true).open("CONOUT$") {
            let _ = writeln!(con, "\n{text}\nSaved to {}", path.display());
            return;
        }
    }
    crate::winutil::notepad(&path);
}
