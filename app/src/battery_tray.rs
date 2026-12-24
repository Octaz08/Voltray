//! Battery Tray was Voltray's name until 0.19. The first Voltray that starts
//! on a PC that had it brings the settings, the battery history and "Start
//! with Windows" along, then removes what Battery Tray left, so there's one
//! app and not two. Nothing of the old copy is deleted before its copy is in
//! place. The setup removes an installed Battery Tray's program files.

use std::path::Path;

/// Settings that stay behind: what the sharing of 0.18 and before wrote
/// (nothing is shared any more), and the note an update leaves for its own
/// next start.
const LEFT_BEHIND: [&str; 10] = [
    "ShareUsage",
    "ShareDevices",
    "ShareCrashes",
    "InstallId",
    "LastUsageDay",
    "DevicesFingerprint",
    "LastDevicesDay",
    "SharingNoticeShown",
    "Endpoint",
    "UpdatedTo",
];

/// Does this setting come along?
pub fn comes_along(name: &str) -> bool {
    !LEFT_BEHIND.iter().any(|n| n.eq_ignore_ascii_case(name))
}

/// The files that come along, in %LOCALAPPDATA%\BatteryTray.
const FILES: [&str; 2] = ["history.tsv", "health.tsv"];
/// Its other files, which Voltray makes for itself or has no use for.
const LEFTOVERS: [&str; 4] = ["icon.png", "crash.txt", "history.tsv.new", "health.tsv.new"];

/// Moves the history and battery health into Voltray's folder, unless Voltray
/// has its own already. False if one couldn't be moved (it's still there, for
/// the next start).
pub fn move_files(from: &Path, to: &Path) -> bool {
    let mut all = true;
    for name in FILES {
        let (old, new) = (from.join(name), to.join(name));
        if !old.is_file() || new.exists() {
            continue;
        }
        let moved = std::fs::create_dir_all(to).is_ok() && std::fs::rename(&old, &new).is_ok();
        all &= moved;
    }
    all
}

/// Once everything came along: Battery Tray's folder goes. Only files it can
/// make again are deleted, and the folder only if nothing else is in it.
pub fn remove_folder(dir: &Path) {
    for name in LEFTOVERS {
        let _ = std::fs::remove_file(dir.join(name));
    }
    let _ = std::fs::remove_dir_all(dir.join("update"));
    let _ = std::fs::remove_dir(dir);
}

/// The exe in a "Start with Windows" command: `"C:\…\battery-tray.exe" --low 15`.
pub fn exe_of(command: &str) -> Option<&str> {
    let c = command.trim();
    let exe = match c.strip_prefix('"') {
        Some(rest) => rest.split('"').next()?,
        None => c.split(" --").next()?.trim_end(),
    };
    (!exe.is_empty()).then_some(exe)
}

#[cfg(windows)]
pub use win::{close_running, copy_settings, key_exists, move_in, Moved, KEY, NAME};

#[cfg(windows)]
mod win {
    use super::*;
    use crate::autostart::carried;
    use crate::winutil::{self, wide};
    use std::path::PathBuf;
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS, ERROR_NO_MORE_ITEMS, ERROR_SUCCESS, WAIT_ABANDONED, WAIT_OBJECT_0};
    use windows_sys::Win32::System::Registry::*;
    use windows_sys::Win32::System::Threading::{CreateMutexW, WaitForSingleObject};
    use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, PostMessageW, WM_CLOSE};

    /// Its names in the registry and in Windows' "Start with Windows" list.
    pub const NAME: &str = "BatteryTray";
    pub const KEY: &str = r"Software\BatteryTray";
    const AUMID_KEY: &str = r"Software\Classes\AppUserModelId\BatteryTray.App";
    const LINK_KEY: &str = r"Software\Classes\battery-tray";
    const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\BatteryTray";
    /// Set in Voltray's settings once Battery Tray's came along.
    const DONE: &str = "FromBatteryTray";

    /// Closes a Battery Tray that's running (every version closes on
    /// WM_CLOSE), and says where it ran from. Its "one copy at a time" mark
    /// stays ours while Voltray runs, so an old copy started later says it's
    /// already running instead of adding a second set of icons.
    /// Err: it didn't close.
    pub fn close_running() -> Result<Option<String>, ()> {
        unsafe {
            let name = wide("Local\\BatteryTray.SingleInstance");
            let mutex = CreateMutexW(null(), 1, name.as_ptr());
            if mutex.is_null() || GetLastError() != ERROR_ALREADY_EXISTS {
                return Ok(None);
            }
            let class = wide("BatteryTrayWindow");
            let other = FindWindowW(class.as_ptr(), null());
            let path = if other.is_null() { None } else { winutil::process_path(other) };
            if !other.is_null() {
                PostMessageW(other, WM_CLOSE, 0, 0);
            }
            match WaitForSingleObject(mutex, 8000) {
                WAIT_OBJECT_0 | WAIT_ABANDONED => Ok(path),
                _ => Err(()),
            }
        }
    }

    /// What came along, for the note shown once.
    pub struct Moved {
        /// Battery Tray is still in Settings > Apps.
        pub installed: bool,
        /// Its exe, if it's still there and wasn't installed.
        pub exe: Option<String>,
    }

    /// At every start, once no Battery Tray runs: brings everything along the
    /// first time, and never lets Windows start the old copy next to Voltray.
    pub fn move_in(closed: Option<&str>) -> Option<Moved> {
        let old_run = winutil::run_command(NAME);
        let had = key_exists(KEY);
        let mut moved = None;
        if had && winutil::get_setting(DONE).is_none() {
            let choice = carried(winutil::autostart_seen(winutil::RUN_VALUE, winutil::app_key()), winutil::autostart_seen(NAME, KEY));
            let settings = copy_settings(KEY);
            // Its icons showed the number unless told otherwise; Voltray's start
            // as a ring. Nobody's taskbar changes by itself: 0 is the number.
            if winutil::get_setting("TrayStyle").is_none() {
                winutil::set_setting("TrayStyle", 0);
            }
            let files = match folders() {
                Some((from, to)) => {
                    let ok = move_files(&from, &to);
                    if ok && settings {
                        remove_folder(&from);
                    }
                    ok
                }
                None => true,
            };
            if let Some(on) = choice {
                winutil::set_autostart(on, "");
                winutil::set_setting("AutostartDefaultApplied", 1);
            }
            if settings && files {
                winutil::set_setting(DONE, 1);
                delete_tree(KEY);
            }
            let installed = key_exists(UNINSTALL_KEY);
            let exe = closed.or(old_run.as_deref().and_then(exe_of)).filter(|p| Path::new(p).is_file()).map(str::to_string);
            moved = Some(Moved { installed, exe: exe.filter(|_| !installed) });
        }
        if old_run.is_some() {
            winutil::remove_run_entry(NAME);
        }
        // Its name in notifications, and its "Update now" link.
        for key in [AUMID_KEY, LINK_KEY] {
            if key_exists(key) {
                delete_tree(key);
            }
        }
        moved
    }

    fn folders() -> Option<(PathBuf, PathBuf)> {
        let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from)?;
        Some((base.join("BatteryTray"), base.join("Voltray")))
    }

    fn open(key: &str) -> Option<HKEY> {
        let k = wide(key);
        let mut out: HKEY = null_mut();
        (unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, k.as_ptr(), 0, KEY_READ, &mut out) } == ERROR_SUCCESS).then_some(out)
    }

    pub fn key_exists(key: &str) -> bool {
        let Some(k) = open(key) else { return false };
        unsafe { RegCloseKey(k) };
        true
    }

    fn delete_tree(key: &str) {
        let k = wide(key);
        unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, k.as_ptr()) };
    }

    /// Copies each setting under `from` as it is, except those Voltray has already (the
    /// setup writes one before the first start). The list of icons already
    /// moved to the taskbar (a key of its own) stays behind: Voltray's icons
    /// are new to Windows. False if anything couldn't be read or written.
    pub fn copy_settings(from: &str) -> bool {
        let Some(from) = open(from) else { return false };
        let to = wide(winutil::app_key());
        let (mut max_name, mut max_data) = (0u32, 0u32);
        let mut ok = true;
        unsafe {
            RegQueryInfoKeyW(
                from,
                null_mut(),
                null_mut(),
                null(),
                null_mut(),
                null_mut(),
                null_mut(),
                null_mut(),
                &mut max_name,
                &mut max_data,
                null_mut(),
                null_mut(),
            );
            let mut name = vec![0u16; max_name as usize + 2];
            let mut data = vec![0u8; max_data as usize + 4];
            for i in 0.. {
                let mut name_len = name.len() as u32;
                let mut len = data.len() as u32;
                let mut kind = 0u32;
                match RegEnumValueW(from, i, name.as_mut_ptr(), &mut name_len, null(), &mut kind, data.as_mut_ptr(), &mut len) {
                    ERROR_SUCCESS => {}
                    ERROR_NO_MORE_ITEMS => break,
                    _ => {
                        ok = false;
                        break;
                    }
                }
                let n = String::from_utf16_lossy(&name[..name_len as usize]);
                if !comes_along(&n) {
                    continue;
                }
                let n = wide(&n);
                let there = RegGetValueW(HKEY_CURRENT_USER, to.as_ptr(), n.as_ptr(), RRF_RT_ANY, null_mut(), null_mut(), null_mut());
                if there != ERROR_SUCCESS {
                    ok &= RegSetKeyValueW(HKEY_CURRENT_USER, to.as_ptr(), n.as_ptr(), kind, data.as_ptr() as *const _, len) == ERROR_SUCCESS;
                }
            }
            RegCloseKey(from);
        }
        ok
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("voltray-move-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("BatteryTray").join("update")).unwrap();
        d
    }

    #[test]
    fn history_and_health_come_along_and_the_folder_goes() {
        let d = folder("all");
        let (old, new) = (d.join("BatteryTray"), d.join("Voltray"));
        std::fs::write(old.join("history.tsv"), "levels").unwrap();
        std::fs::write(old.join("health.tsv"), "months").unwrap();
        std::fs::write(old.join("icon.png"), "icon").unwrap();
        std::fs::write(old.join("update").join("BatteryTraySetup-0.18.0.exe"), "setup").unwrap();
        assert!(move_files(&old, &new));
        remove_folder(&old);
        assert_eq!(std::fs::read_to_string(new.join("history.tsv")).unwrap(), "levels");
        assert_eq!(std::fs::read_to_string(new.join("health.tsv")).unwrap(), "months");
        assert!(!old.exists());
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn voltrays_own_history_is_never_replaced() {
        let d = folder("own");
        let (old, new) = (d.join("BatteryTray"), d.join("Voltray"));
        std::fs::create_dir_all(&new).unwrap();
        std::fs::write(old.join("history.tsv"), "old").unwrap();
        std::fs::write(new.join("history.tsv"), "mine").unwrap();
        assert!(move_files(&old, &new));
        remove_folder(&old);
        assert_eq!(std::fs::read_to_string(new.join("history.tsv")).unwrap(), "mine");
        assert_eq!(std::fs::read_to_string(old.join("history.tsv")).unwrap(), "old", "kept, as it didn't come along");
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn other_files_in_the_old_folder_stay() {
        let d = folder("others");
        let old = d.join("BatteryTray");
        std::fs::write(old.join("battery-tray.exe"), "app").unwrap();
        remove_folder(&old);
        assert!(old.join("battery-tray.exe").is_file(), "someone kept the app there");
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn nothing_to_move_is_fine() {
        let d = std::env::temp_dir().join(format!("voltray-move-none-{}", std::process::id()));
        assert!(move_files(&d.join("BatteryTray"), &d.join("Voltray")));
        assert!(!d.exists());
    }

    #[test]
    fn choices_come_along_but_not_the_old_sharing() {
        for name in ["Devices", "Learned", "LogitechCurves", "AutostartDefaultApplied", "HideOffline", "Language", "LastSeen"] {
            assert!(comes_along(name), "{name}");
        }
        for name in ["InstallId", "installid", "ShareUsage", "Endpoint", "UpdatedTo"] {
            assert!(!comes_along(name), "{name}");
        }
    }

    #[test]
    fn finds_the_exe_in_a_start_command() {
        let exe = r"C:\Users\Camille\Downloads\BatteryTray\battery-tray.exe";
        assert_eq!(exe_of(&format!("\"{exe}\"")), Some(exe));
        assert_eq!(exe_of(&format!("\"{exe}\" --interval 30 --low 15")), Some(exe));
        assert_eq!(exe_of(&format!("{exe} --low 15")), Some(exe));
        assert_eq!(exe_of(""), None);
        assert_eq!(exe_of("\"\""), None);
    }
}
