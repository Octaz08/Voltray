//! What the help pages need from Windows: the settings that leave devices
//! out, what "Fix a problem" (fix.rs) just read, and the names to take out of
//! the report. "My device isn't recognised…" is in ask.rs.

use crate::i18n::tr;
use crate::fix::Seen;
use crate::found::{self, BtDevice};
use crate::model::{Kind, Reading};
use crate::winutil::{get_setting, wide};
use std::sync::Mutex;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub const ID_FIX: usize = 36;
pub const ID_NOT_RECOGNISED: usize = 37;

/// Where problems are posted (opened in the browser, only on a click).
pub const ISSUES_PAGE: &str = "https://github.com/Octaz08/voltray/issues";

pub fn names() -> (String, String) {
    let user = std::env::var("USERNAME").unwrap_or_default();
    let pc = std::env::var("COMPUTERNAME").unwrap_or_default();
    (user, pc)
}

/// Names Windows gives a device, which the user can change (Bluetooth and
/// Xbox adapter pads): replaced by `<bluetooth device>` in the report. A
/// Bluetooth pad on its cable keeps its key and its name, not its source.
pub fn name_from_windows(r: &Reading) -> bool {
    r.key.starts_with("bt:") || r.source.starts_with("Bluetooth") || r.source == crate::xbox::SOURCE_WIRELESS
}

/// Remove names and folders from a report built with `report::build_from(.., true)`.
pub fn mask(report: &str, readings: &[Reading], bt: &[BtDevice]) -> String {
    let (user, pc) = names();
    let mut bt_names: Vec<String> = bt.iter().map(|d| d.name.clone()).collect();
    bt_names.extend(readings.iter().filter(|r| name_from_windows(r)).map(|r| r.name.clone()));
    found::mask_report(report, &bt_names, &user, &pc)
}

/// What "Fix a problem" read, on its way from the thread that asks the
/// devices to the main window.
static CHECKED: Mutex<Option<Seen>> = Mutex::new(None);

pub fn checked(seen: Seen) {
    *CHECKED.lock().unwrap_or_else(|e| e.into_inner()) = Some(seen);
}

pub fn take_checked() -> Option<Seen> {
    CHECKED.lock().unwrap_or_else(|e| e.into_inner()).take()
}

/// Which kinds of device are listed (tray menu > Show).
pub fn shown_kinds() -> [bool; Kind::ALL.len()] {
    Kind::ALL.map(|k| {
        let (name, default, _) = k.show_setting();
        get_setting(name).map_or(default, |v| v != 0)
    })
}

/// "Hide devices that are off": on until it's turned off.
pub fn hide_offline() -> bool {
    get_setting("HideOffline").is_none_or(|v| v != 0)
}

unsafe fn append(menu: HMENU, flags: u32, id: usize, text: &str) {
    let w = wide(text);
    AppendMenuW(menu, flags, id, w.as_ptr());
}

/// "Fix a problem…" and "My device isn't recognised…".
pub unsafe fn append_menu(menu: HMENU) {
    append(menu, MF_STRING, ID_FIX, tr("Fix a problem\u{2026}"));
    append(menu, MF_STRING, ID_NOT_RECOGNISED, tr("My device isn't recognised\u{2026}"));
}
