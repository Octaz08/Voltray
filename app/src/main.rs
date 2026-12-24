//! Voltray: headset, mouse and keyboard battery levels in the Windows 11
//! notification area, one icon per device showing the percentage.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![cfg_attr(not(windows), allow(dead_code))]

mod a11y;
mod airpods;
mod ask;
/// "Start with Windows" under both names, shared with the online setup.
#[path = "../../setup/src/autostart.rs"]
#[allow(dead_code)] // the online setup's half too
mod autostart;
mod battery_tray;
mod bluetooth;
mod catalog;
mod curve;
/// Text drawn by DirectWrite, shared with the online setup.
#[path = "../../setup/src/dwrite.rs"]
#[cfg_attr(not(windows), allow(dead_code))]
mod dwrite;
mod gg;
mod ghub;
mod guess;
mod icon;
mod logitech;
/// The logo's shape, shared with the online setup.
#[path = "../../setup/src/logo.rs"]
mod logo;
mod look;
mod discord;
mod estimate;
mod health;
mod history;
mod i18n;
/// The languages, shared with the online setup.
#[path = "../../setup/src/langs.rs"]
mod langs;
mod fr;
mod de;
mod es;
mod pl;
mod pt_br;
mod zh_hans;
mod hub_draw;
mod hub_model;
mod model;
mod models;
mod overlay_draw;
mod overlay_model;
mod panel_model;
mod pictogram;
mod playstation;
mod prefs;
/// The rules for GitHub's latest release, shared with the online setup.
#[path = "../../setup/src/release.rs"]
#[allow(dead_code)] // the online setup's own helpers too
mod release;
mod razer;
mod recipe;
mod scan;
mod found;
mod unread;
mod fix;
mod scrub;
mod steelseries;
mod store;
mod taskbar;
mod tried;
mod toast_xml;
mod update;
mod xbox;

#[cfg(windows)]
mod hid_wire;
#[cfg(windows)]
mod providers;
#[cfg(windows)]
mod hub;
#[cfg(windows)]
mod overlay;
#[cfg(windows)]
mod msaa;
#[cfg(windows)]
mod panel;
#[cfg(windows)]
mod report;
#[cfg(windows)]
mod help;
#[cfg(windows)]
mod toast;
#[cfg(windows)]
mod tray;
#[cfg(windows)]
mod winutil;

/// Windows' "load configuration" for this exe, found by the linker under this
/// name. Only one field is set: DependentLoadFlags = LOAD_LIBRARY_SEARCH_SYSTEM32,
/// so the DLLs the exe needs at start (hid.dll, dwmapi.dll…) are taken from
/// System32 only, never from the folder the exe sits in (often Downloads, where
/// a file named like one of them could be waiting). Same as MSVC's
/// /DEPENDENTLOADFLAG:0x800 (which build.rs passes for MSVC builds, whose C
/// runtime has its own `_load_config_used`). 0x70 bytes is the long-standing
/// x64 layout; the other fields stay zero (no security cookie, no Control Flow
/// Guard). GNU ld doesn't point the PE header at it: after building, run
/// scripts/pe_load_config.py on the exe.
#[cfg(all(windows, target_env = "gnu", target_arch = "x86_64"))]
#[used]
#[no_mangle]
#[allow(non_upper_case_globals)]
pub static _load_config_used: LoadConfig = LoadConfig::new();

#[cfg(all(windows, target_env = "gnu", target_arch = "x86_64"))]
#[repr(C, align(8))]
pub struct LoadConfig([u8; LoadConfig::SIZE]);

#[cfg(all(windows, target_env = "gnu", target_arch = "x86_64"))]
impl LoadConfig {
    const SIZE: usize = 0x70;
    const DEPENDENT_LOAD_FLAGS: usize = 0x4e;
    const fn new() -> Self {
        let mut b = [0u8; Self::SIZE];
        b[0] = Self::SIZE as u8; // Size, little-endian u32
        b[Self::DEPENDENT_LOAD_FLAGS + 1] = 0x08; // 0x0800, little-endian u16
        LoadConfig(b)
    }
}

#[cfg(windows)]
fn main() {
    // DLLs loaded later on (by Windows itself, for toasts, TLS…) also come
    // from System32 only. Before anything else runs.
    unsafe {
        use windows_sys::Win32::System::LibraryLoader::{SetDefaultDllDirectories, LOAD_LIBRARY_SEARCH_SYSTEM32};
        SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32);
    }
    // The language: Windows' unless the user picked one (Settings).
    i18n::set_windows(winutil::ui_lang());
    i18n::apply(look::load().language);
    let opts = match model::Options::parse(std::env::args().skip(1)) {
        Ok(o) => o,
        Err(e) => {
            let text = if e.is_empty() { model::USAGE.to_string() } else { format!("{e}\n\n{}", model::USAGE) };
            winutil::message_box("Voltray", &text);
            return;
        }
    };
    if opts.list {
        report::run_list(opts.full);
        return;
    }
    if let Some(dir) = &opts.snapshot {
        if let Some(code) = &opts.lang {
            i18n::speak(code);
        }
        let dir = std::path::Path::new(dir);
        let mut report = panel::snapshot(dir, opts.scale);
        report.push_str(&icon::snapshot(dir));
        report.push_str(&overlay::snapshot(dir, opts.scale));
        report.push_str(&hub::snapshot(dir, opts.scale));
        let _ = std::fs::write(dir.join("snapshot.txt"), report);
        return;
    }
    if opts.test_alerts {
        toast::register();
        let left = estimate::left_text(0.67);
        let low = toast::show(&toast_xml::low(model::Kind::Mouse.label(), "PRO Wireless", 15, Some(&left), 1));
        std::thread::sleep(std::time::Duration::from_secs(2));
        let full = toast::show(&toast_xml::charged(model::Kind::Headset.label(), "Arctis Nova 5", 1));
        let text = format!("low: {low:?}\ncharged: {full:?}\n");
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                let _ = std::fs::write(dir.join("voltray-test-alerts.txt"), &text);
            }
        }
        // Give Windows a moment to take the toasts before the process ends.
        std::thread::sleep(std::time::Duration::from_secs(3));
        return;
    }
    tray::run(opts);
}

#[cfg(not(windows))]
fn main() {
    eprintln!("voltray runs on Windows only.");
    std::process::exit(1);
}
