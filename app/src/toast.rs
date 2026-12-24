//! Windows notifications ("toasts") for an app that isn't installed from the
//! Store: Voltray registers a name and an icon for itself under
//! HKCU\Software\Classes\AppUserModelId, then shows toasts under that id.
//! If Windows refuses, the caller falls back to a tray balloon.

use crate::winutil::wide;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::core::HSTRING;
use windows::Data::Xml::Dom::XmlDocument;
use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};
use windows_sys::Win32::System::Registry::{RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ};
use windows_sys::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows_sys::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;

pub const AUMID: &str = "Voltray.App";
static PNG: &[u8] = include_bytes!("../assets/voltray.png");
static READY: AtomicBool = AtomicBool::new(false);

fn set_reg(key: &str, name: &str, value: &str) {
    let (k, n, v) = (wide(key), wide(name), wide(value));
    unsafe {
        RegSetKeyValueW(HKEY_CURRENT_USER, k.as_ptr(), n.as_ptr(), REG_SZ, v.as_ptr() as *const _, (v.len() * 2) as u32);
    }
}

/// Once at start, on the UI thread.
pub fn register() {
    unsafe {
        // WinRT needs COM on this thread (a single-threaded apartment, as for any UI thread).
        CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32);
    }
    if crate::store::packaged() {
        // A package has its name and icon from its manifest.
        READY.store(true, Ordering::Relaxed);
        return;
    }
    let base = std::env::var_os("LOCALAPPDATA").map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir);
    let dir = base.join("Voltray");
    let icon = dir.join("icon.png");
    let _ = std::fs::create_dir_all(&dir);
    if std::fs::read(&icon).ok().as_deref() != Some(PNG) {
        let _ = std::fs::write(&icon, PNG);
    }
    let key = format!("Software\\Classes\\AppUserModelId\\{AUMID}");
    set_reg(&key, "DisplayName", "Voltray");
    set_reg(&key, "IconUri", &icon.to_string_lossy());
    set_reg(&key, "IconBackgroundColor", "00000000");
    let id = wide(AUMID);
    unsafe {
        SetCurrentProcessExplicitAppUserModelID(id.as_ptr());
    }
    READY.store(true, Ordering::Relaxed);
}

/// The group Voltray's tagged toasts are in.
const GROUP: &str = "battery";

/// Show a toast from its XML (toast_xml.rs builds it).
pub fn show(xml: &str) -> Result<(), String> {
    show_as(xml, None, false)
}

/// Show a toast that takes the place of the one with the same tag, on screen
/// and in the notification centre, so a second alert joins the first instead
/// of covering it. `quiet`: only update the one in the notification centre.
pub fn show_tagged(xml: &str, tag: &str, quiet: bool) -> Result<(), String> {
    show_as(xml, Some(tag), quiet)
}

fn show_as(xml: &str, tag: Option<&str>, quiet: bool) -> Result<(), String> {
    if !READY.load(Ordering::Relaxed) {
        return Err("not registered".into());
    }
    let run = || -> windows::core::Result<()> {
        let doc = XmlDocument::new()?;
        doc.LoadXml(&HSTRING::from(xml))?;
        let toast = ToastNotification::CreateToastNotification(&doc)?;
        if let Some(tag) = tag {
            toast.SetTag(&HSTRING::from(tag))?;
            toast.SetGroup(&HSTRING::from(GROUP))?;
            toast.SetSuppressPopup(quiet)?;
        }
        let notifier = if crate::store::packaged() {
            ToastNotificationManager::CreateToastNotifier()?
        } else {
            ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(AUMID))?
        };
        notifier.Show(&toast)
    };
    run().map_err(|e| e.message().to_string())
}

/// Is the toast with this tag still on screen or in the notification
/// centre? None if Windows doesn't say.
pub fn present(tag: &str) -> Option<bool> {
    if !READY.load(Ordering::Relaxed) {
        return None;
    }
    let run = || -> windows::core::Result<bool> {
        let history = ToastNotificationManager::History()?;
        let list = if crate::store::packaged() { history.GetHistory()? } else { history.GetHistoryWithId(&HSTRING::from(AUMID))? };
        for i in 0..list.Size()? {
            let t = list.GetAt(i)?;
            if t.Tag()? == tag && t.Group()? == GROUP {
                return Ok(true);
            }
        }
        Ok(false)
    };
    run().ok()
}

/// Take the toast with this tag away (nothing left to say in it).
pub fn remove(tag: &str) {
    if READY.load(Ordering::Relaxed) {
        if let Ok(h) = ToastNotificationManager::History() {
            let (tag, group) = (HSTRING::from(tag), HSTRING::from(GROUP));
            let _ = if crate::store::packaged() {
                h.RemoveGroupedTag(&tag, &group)
            } else {
                h.RemoveGroupedTagWithId(&tag, &group, &HSTRING::from(AUMID))
            };
        }
    }
}
