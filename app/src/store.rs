//! The Microsoft Store's Voltray: the same exe inside a package (store/ at the
//! root of the repository). Windows tells it apart by its package identity.
//! What differs there:
//! - the Store installs new versions, so Voltray never looks for them;
//! - "Start with Windows" is the package's own startup task;
//! - settings and files have a place of their own. The first start copies what
//!   the normal version has on this PC, and changes nothing there;
//! - Windows' list of tray icons is left alone (a package can't write to it),
//!   so new icons wait in the ^ menu until the user drags them out.

/// The startup task's name in the package's manifest.
#[cfg(windows)]
const TASK: &str = "Voltray";

#[cfg(windows)]
pub use win::*;

#[cfg(not(windows))]
thread_local! {
    /// Tests draw the Store's version of a page with this.
    pub static PRETEND: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(not(windows))]
pub fn packaged() -> bool {
    PRETEND.with(|p| p.get())
}

/// The folder for the history and battery health: %LOCALAPPDATA%\Voltray, or
/// the package's own, which Windows removes with it.
pub fn data_dir() -> Option<std::path::PathBuf> {
    let base = std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA")?);
    #[cfg(windows)]
    if let Some(family) = win::family() {
        return Some(base.join("Packages").join(family).join("LocalState"));
    }
    Some(base.join("Voltray"))
}

/// Is this exe path inside a Store package?
pub fn is_store_path(path: &str) -> bool {
    path.to_ascii_lowercase().contains("\\windowsapps\\")
}

/// Copies the history and battery health of the normal version, unless there
/// is some here already. The originals stay.
pub fn copy_files(from: &std::path::Path, to: &std::path::Path) {
    for name in ["history.tsv", "health.tsv"] {
        let (old, new) = (from.join(name), to.join(name));
        if old.is_file() && !new.exists() && std::fs::create_dir_all(to).is_ok() {
            // Under another name first: a copy cut short is never taken for the real one.
            let tmp = to.join(format!("{name}.copy"));
            if std::fs::copy(&old, &tmp).is_ok() {
                let _ = std::fs::rename(&tmp, &new);
            }
        }
    }
}

#[cfg(windows)]
mod win {
    use super::{copy_files, data_dir, TASK};
    use crate::autostart::carried;
    use crate::{battery_tray, winutil};
    use std::path::PathBuf;
    use std::sync::{Mutex, OnceLock};
    use std::time::{Duration, Instant};
    use windows::core::HSTRING;
    use windows::ApplicationModel::{StartupTask, StartupTaskState};
    use windows_sys::Win32::Storage::Packaging::Appx::GetCurrentPackageFamilyName;
    use windows_sys::Win32::System::Recovery::{RegisterApplicationRestart, RESTART_NO_CRASH, RESTART_NO_HANG, RESTART_NO_REBOOT};

    /// Set once the first start looked for the normal version's settings.
    const DONE: &str = "FromNormalVersion";
    const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Voltray";

    /// The package's name for Windows, if this copy is in one.
    pub fn family() -> Option<&'static str> {
        static FAMILY: OnceLock<Option<String>> = OnceLock::new();
        FAMILY
            .get_or_init(|| {
                let mut buf = [0u16; 256];
                let mut len = buf.len() as u32;
                // Anything but 0: not in a package.
                let r = unsafe { GetCurrentPackageFamilyName(&mut len, buf.as_mut_ptr()) };
                (r == 0 && len > 1).then(|| String::from_utf16_lossy(&buf[..len as usize - 1]))
            })
            .as_deref()
    }

    pub fn packaged() -> bool {
        family().is_some()
    }

    /// Is the normal version installed for this user?
    pub fn normal_installed() -> bool {
        battery_tray::key_exists(UNINSTALL_KEY)
    }

    /// At the first start: the settings, history and "Start with Windows" of
    /// the normal version (or of Battery Tray, its name before 0.19).
    pub fn bring_along() {
        if winutil::get_setting(DONE).is_some() {
            return;
        }
        let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
        let from = [("Voltray", winutil::NORMAL_KEY), (battery_tray::NAME, battery_tray::KEY)]
            .into_iter()
            .find(|(_, key)| battery_tray::key_exists(key));
        if let Some((name, key)) = from {
            let seen = winutil::autostart_seen(name, key);
            if !battery_tray::copy_settings(key) {
                return; // Tried again at the next start.
            }
            // Battery Tray's icons showed the number unless told otherwise.
            if key == battery_tray::KEY && winutil::get_setting("TrayStyle").is_none() {
                winutil::set_setting("TrayStyle", 0);
            }
            // The first-start text says where the icons are: it's new here.
            winutil::delete_setting("Welcomed");
            if let (Some(base), Some(to)) = (base, data_dir()) {
                copy_files(&base.join(name), &to);
            }
            if let Some(on) = carried(Default::default(), seen) {
                set_autostart(on);
                winutil::set_setting("AutostartDefaultApplied", 1);
            }
        }
        winutil::set_setting(DONE, 1);
    }

    /// Runs on a thread of its own: waiting for Windows' answer isn't allowed on a window's thread.
    fn on_task<T: Send + 'static>(f: impl FnOnce(StartupTask) -> windows::core::Result<T> + Send + 'static) -> Option<T> {
        std::thread::spawn(move || {
            let task = StartupTask::GetAsync(&HSTRING::from(TASK)).and_then(|t| t.join());
            task.and_then(f).ok()
        })
        .join()
        .ok()
        .flatten()
    }

    fn is_on(s: StartupTaskState) -> bool {
        s == StartupTaskState::Enabled || s == StartupTaskState::EnabledByPolicy
    }

    /// The last answer, kept a few seconds: the windows ask at every redraw.
    static SEEN: Mutex<Option<(Instant, bool)>> = Mutex::new(None);

    pub fn autostart_enabled() -> bool {
        let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((at, on)) = *seen {
            if at.elapsed() < Duration::from_secs(5) {
                return on;
            }
        }
        let on = on_task(|t| t.State()).is_some_and(is_on);
        *seen = Some((Instant::now(), on));
        on
    }

    /// False if Windows didn't do it: once switched off in Windows' Settings
    /// or Task Manager, only the user can switch it on again, there.
    pub fn set_autostart(on: bool) -> bool {
        let state = on_task(move |t| {
            if on {
                t.RequestEnableAsync()?.join()
            } else {
                t.Disable()?;
                t.State()
            }
        });
        *SEEN.lock().unwrap_or_else(|e| e.into_inner()) = None;
        state.is_some_and(|s| is_on(s) == on)
    }

    /// The Store closes Voltray to update it: Windows then starts it again.
    pub fn restart_after_update(args: &str) {
        let args = winutil::wide(args.trim());
        unsafe { RegisterApplicationRestart(args.as_ptr(), RESTART_NO_CRASH | RESTART_NO_HANG | RESTART_NO_REBOOT) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_a_store_copy_by_its_folder() {
        assert!(is_store_path(r"C:\Program Files\WindowsApps\Voltray_0.20.0.0_x64__abc\voltray.exe"));
        assert!(!is_store_path(r"C:\Users\Camille\AppData\Local\Programs\Voltray\voltray.exe"));
    }

    #[test]
    fn history_is_copied_once_and_the_original_stays() {
        let d = std::env::temp_dir().join(format!("voltray-store-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (normal, store) = (d.join("Voltray"), d.join("LocalState"));
        std::fs::create_dir_all(&normal).unwrap();
        std::fs::write(normal.join("history.tsv"), "levels").unwrap();
        copy_files(&normal, &store);
        assert_eq!(std::fs::read_to_string(store.join("history.tsv")).unwrap(), "levels");
        assert_eq!(std::fs::read_to_string(normal.join("history.tsv")).unwrap(), "levels");
        assert!(!store.join("health.tsv").exists());
        std::fs::write(store.join("history.tsv"), "mine").unwrap();
        copy_files(&normal, &store);
        assert_eq!(std::fs::read_to_string(store.join("history.tsv")).unwrap(), "mine", "never replaced");
        std::fs::remove_dir_all(d).unwrap();
    }
}
