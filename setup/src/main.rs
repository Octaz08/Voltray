//! Voltray setup: one small exe that never changes. When the user clicks
//! Install it asks GitHub for the latest release, downloads that version's
//! setup, checks it against the SHA-256 GitHub lists for it, and runs it
//! silently. Nothing is contacted before the click.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![cfg_attr(not(windows), allow(dead_code))]

#[allow(dead_code)] // the app's half too
mod autostart;
mod dwrite;
mod i18n;
mod langs;
mod logo;
mod release;
mod screen;
#[cfg(windows)]
mod win;
#[cfg(windows)]
mod work;

/// DependentLoadFlags = LOAD_LIBRARY_SEARCH_SYSTEM32, as in the app: the DLLs
/// this exe needs at start come from System32, never from the folder it sits
/// in (usually Downloads). Run scripts/pe_load_config.py on the built exe.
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
        b[0] = Self::SIZE as u8;
        b[Self::DEPENDENT_LOAD_FLAGS + 1] = 0x08;
        LoadConfig(b)
    }
}

#[cfg(windows)]
fn main() {
    win::run();
}

#[cfg(not(windows))]
fn main() {
    eprintln!("The Voltray setup runs on Windows only.");
    std::process::exit(1);
}
