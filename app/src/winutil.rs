//! Small Win32 helpers: wide strings, registry, message boxes.

use crate::autostart::Seen;
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    MessageBoxW, MB_ICONINFORMATION, MB_OK, MB_SETFOREGROUND, MB_TOPMOST, MESSAGEBOX_RESULT, MESSAGEBOX_STYLE,
};

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Copy `s` into a fixed-size, NUL-terminated UTF-16 buffer, truncating.
pub fn copy_wide(dst: &mut [u16], s: &str) {
    let mut v: Vec<u16> = s.encode_utf16().take(dst.len() - 1).collect();
    // Don't leave half a surrogate pair at the end.
    if v.last().is_some_and(|&c| (0xd800..0xdc00).contains(&c)) {
        v.pop();
    }
    dst[..v.len()].copy_from_slice(&v);
    dst[v.len()] = 0;
}

pub fn message_box(title: &str, text: &str) {
    let (t, m) = (wide(title), wide(text));
    unsafe { MessageBoxW(null_mut(), m.as_ptr(), t.as_ptr(), MB_OK | MB_ICONINFORMATION | MB_SETFOREGROUND) };
}

/// A question box; returns IDYES, IDNO, IDOK, IDCANCEL…
pub fn ask(text: &str, style: MESSAGEBOX_STYLE) -> MESSAGEBOX_RESULT {
    let (t, m) = (wide("Voltray"), wide(text));
    unsafe { MessageBoxW(null_mut(), m.as_ptr(), t.as_ptr(), style | MB_SETFOREGROUND | MB_TOPMOST) }
}

/// Dark or light popup menus, like the window they open from (menus are light
/// unless a program asks). Windows only has this in uxtheme.dll, by number
/// (135 and 136, the calls Explorer itself makes): when they're missing, menus stay light.
pub fn menu_theme(dark: bool) {
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
    const FORCE_DARK: i32 = 2;
    const FORCE_LIGHT: i32 = 3;
    unsafe {
        let lib = LoadLibraryExW(wide("uxtheme.dll").as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
        if lib.is_null() {
            return;
        }
        let (Some(set_mode), Some(flush)) = (GetProcAddress(lib, 135 as *const u8), GetProcAddress(lib, 136 as *const u8)) else {
            return;
        };
        let set_mode: unsafe extern "system" fn(i32) -> i32 = std::mem::transmute(set_mode);
        let flush: unsafe extern "system" fn() = std::mem::transmute(flush);
        set_mode(if dark { FORCE_DARK } else { FORCE_LIGHT });
        flush();
    }
}

/// Open a file or web address with its default program.
pub fn open(target: &str) {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let (verb, t) = (wide("open"), wide(target));
    unsafe { ShellExecuteW(null_mut(), verb.as_ptr(), t.as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL) };
}

/// Put text on the clipboard; false if another program is holding it.
pub fn copy_text(owner: windows_sys::Win32::Foundation::HWND, text: &str) -> bool {
    use windows_sys::Win32::Foundation::GlobalFree;
    use windows_sys::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
    use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
    const CF_UNICODETEXT: u32 = 13;
    let w = wide(&text.replace('\n', "\r\n"));
    unsafe {
        if OpenClipboard(owner) == 0 {
            return false;
        }
        EmptyClipboard();
        let mem = GlobalAlloc(GMEM_MOVEABLE, w.len() * 2);
        let to = if mem.is_null() { null_mut() } else { GlobalLock(mem) } as *mut u16;
        let mut done = false;
        if !to.is_null() {
            std::ptr::copy_nonoverlapping(w.as_ptr(), to, w.len());
            GlobalUnlock(mem);
            // The clipboard owns the memory once it takes it.
            done = !SetClipboardData(CF_UNICODETEXT, mem).is_null();
        }
        if !done && !mem.is_null() {
            GlobalFree(mem);
        }
        CloseClipboard();
        done
    }
}

/// The names of the running programs ("steam.exe").
pub fn running() -> Vec<String> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::*;
    let mut out = Vec::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return out;
        }
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(snap, &mut e) != 0;
        while more {
            let n = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
            out.push(String::from_utf16_lossy(&e.szExeFile[..n]));
            more = Process32NextW(snap, &mut e) != 0;
        }
        CloseHandle(snap);
    }
    out
}

/// "Windows 11 24H2". Windows 11 still calls itself 10 there: the build number tells.
pub fn windows_version() -> String {
    const KEY: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
    let build: u32 = reg_text(HKEY_LOCAL_MACHINE, KEY, "CurrentBuildNumber").and_then(|b| b.parse().ok()).unwrap_or(0);
    let release = reg_text(HKEY_LOCAL_MACHINE, KEY, "DisplayVersion").unwrap_or_default();
    format!("Windows {} {release}", if build >= 22000 { 11 } else { 10 }).trim_end().to_string()
}

/// Open a text file in Notepad. Started by its full path: a bare
/// "notepad.exe" is looked up in the exe's own folder first (often
/// Downloads), where anything could be waiting under that name.
pub fn notepad(path: &std::path::Path) {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;
    let mut buf = [0u16; 260];
    let n = unsafe { GetSystemDirectoryW(buf.as_mut_ptr(), buf.len() as u32) } as usize;
    if n == 0 || n >= buf.len() {
        return;
    }
    let exe = std::path::PathBuf::from(std::ffi::OsString::from_wide(&buf[..n])).join("notepad.exe");
    let _ = std::process::Command::new(exe).arg(path).spawn();
}


/// Full path of the program that owns `hwnd`.
pub fn process_path(hwnd: windows_sys::Win32::Foundation::HWND) -> Option<String> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;
    unsafe {
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut len);
        CloseHandle(h);
        (ok != 0).then(|| String::from_utf16_lossy(&buf[..len as usize]))
    }
}
fn reg_text(root: HKEY, key: &str, name: &str) -> Option<String> {
    let (key, value) = (wide(key), wide(name));
    let mut size = 0u32;
    unsafe {
        if RegGetValueW(root, key.as_ptr(), value.as_ptr(), RRF_RT_REG_SZ, null_mut(), null_mut(), &mut size) != ERROR_SUCCESS {
            return None;
        }
        let mut buf = vec![0u16; (size as usize).div_ceil(2) + 1];
        let mut size = (buf.len() * 2) as u32;
        if RegGetValueW(root, key.as_ptr(), value.as_ptr(), RRF_RT_REG_SZ, null_mut(), buf.as_mut_ptr() as *mut _, &mut size)
            != ERROR_SUCCESS
        {
            return None;
        }
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        Some(String::from_utf16_lossy(&buf[..len]))
    }
}

/// Windows' display language (a LANGID, see langs.rs).
pub fn ui_lang() -> u16 {
    unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() }
}

/// True when the taskbar uses the light theme.
pub fn light_taskbar() -> bool {
    personalize("SystemUsesLightTheme")
}

/// True when apps use the light theme (Settings > Personalization > Colours).
pub fn light_apps() -> bool {
    personalize("AppsUseLightTheme")
}

/// Local time minus UTC, in minutes, now (daylight saving included).
pub fn tz_offset_min() -> i32 {
    use windows_sys::Win32::System::SystemInformation::{GetLocalTime, GetSystemTime};
    let (mut l, mut u) = unsafe { (std::mem::zeroed(), std::mem::zeroed()) };
    unsafe {
        GetLocalTime(&mut l);
        GetSystemTime(&mut u);
    }
    let minutes = |t: &windows_sys::Win32::Foundation::SYSTEMTIME| {
        crate::hub_model::days_from_civil(t.wYear as i32, t.wMonth as u32, t.wDay as u32) as i64 * 1440
            + t.wHour as i64 * 60
            + t.wMinute as i64
    };
    ((minutes(&l) - minutes(&u)) as f64 / 15.0).round() as i32 * 15
}

fn personalize(name: &str) -> bool {
    let key = wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
    let value = wide(name);
    let mut data: u32 = 0;
    let mut size = std::mem::size_of::<u32>() as u32;
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_DWORD,
            null_mut(),
            &mut data as *mut u32 as *mut _,
            &mut size,
        )
    };
    r == ERROR_SUCCESS && data != 0
}

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// Where Settings > Apps > Startup (and Task Manager) record "disabled".
const APPROVED_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
pub const RUN_VALUE: &str = "Voltray";

/// The command Windows runs at sign-in under this name, if any.
pub fn run_command(name: &str) -> Option<String> {
    reg_text(HKEY_CURRENT_USER, RUN_KEY, name)
}

/// Take this name out of "Start with Windows".
pub fn remove_run_entry(name: &str) {
    let value = wide(name);
    for key in [RUN_KEY, APPROVED_KEY] {
        let key = wide(key);
        unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), value.as_ptr()) };
    }
}

/// What's known of "Start with Windows" for this name (Voltray's, or Battery
/// Tray's), whose settings are under `settings`.
pub fn autostart_seen(name: &str, settings: &str) -> Seen {
    // StartupApproved holds 12 bytes; an odd first byte means "disabled".
    let (approved, value) = (wide(APPROVED_KEY), wide(name));
    let mut data = [0u8; 12];
    let mut size = data.len() as u32;
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            approved.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_BINARY,
            null_mut(),
            data.as_mut_ptr() as *mut _,
            &mut size,
        )
    };
    Seen {
        entry: run_command(name).is_some(),
        disabled: r == ERROR_SUCCESS && size > 0 && data[0] & 1 == 1,
        chosen: number(settings, "AutostartDefaultApplied").is_some(),
    }
}

/// True when Windows will start the app at sign-in: the Run entry exists and
/// it hasn't been switched off in Settings or Task Manager.
pub fn autostart_enabled() -> bool {
    if crate::store::packaged() {
        return crate::store::autostart_enabled();
    }
    autostart_seen(RUN_VALUE, app_key()).choice() == Some(true)
}

pub fn set_autostart(on: bool, args: &str) -> bool {
    if crate::store::packaged() {
        return crate::store::set_autostart(on);
    }
    let (key, approved, value) = (wide(RUN_KEY), wide(APPROVED_KEY), wide(RUN_VALUE));
    unsafe {
        // Clear any "disabled" mark left by Settings so the menu is the one switch.
        RegDeleteKeyValueW(HKEY_CURRENT_USER, approved.as_ptr(), value.as_ptr());
        if on {
            let Ok(exe) = std::env::current_exe() else { return false };
            let cmd = wide(&format!("\"{}\"{}", exe.display(), args));
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                value.as_ptr(),
                REG_SZ,
                cmd.as_ptr() as *const _,
                (cmd.len() * 2) as u32,
            ) == ERROR_SUCCESS
        } else {
            let r = RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), value.as_ptr());
            r == ERROR_SUCCESS || r == ERROR_FILE_NOT_FOUND
        }
    }
}

/// Keeps the "Start with Windows" entry pointing at this exe if it was moved.
pub fn refresh_autostart_path(args: &str) {
    if crate::store::packaged() || run_command(RUN_VALUE).is_none() {
        return;
    }
    let Ok(exe) = std::env::current_exe() else { return };
    let (key, value) = (wide(RUN_KEY), wide(RUN_VALUE));
    let cmd = wide(&format!("\"{}\"{}", exe.display(), args));
    unsafe {
        RegSetKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), value.as_ptr(), REG_SZ, cmd.as_ptr() as *const _, (cmd.len() * 2) as u32);
    }
}

/// The normal version's settings.
pub const NORMAL_KEY: &str = r"Software\Voltray";

/// Where this copy keeps its settings, under HKCU. The Store's has a key of
/// its own, so it never mixes with what the normal version wrote.
pub fn app_key() -> &'static str {
    if crate::store::packaged() {
        r"Software\Voltray.Store"
    } else {
        NORMAL_KEY
    }
}

/// A number saved under HKCU\Software\Voltray.
pub fn get_setting(name: &str) -> Option<u32> {
    number(app_key(), name)
}

fn number(key: &str, name: &str) -> Option<u32> {
    let (key, value) = (wide(key), wide(name));
    let mut data: u32 = 0;
    let mut size = std::mem::size_of::<u32>() as u32;
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_DWORD,
            null_mut(),
            &mut data as *mut u32 as *mut _,
            &mut size,
        )
    };
    (r == ERROR_SUCCESS).then_some(data)
}

/// Text saved under HKCU\Software\Voltray.
pub fn get_text(name: &str) -> Option<String> {
    reg_text(HKEY_CURRENT_USER, app_key(), name)
}

pub fn set_text(name: &str, v: &str) {
    let (key, value, data) = (wide(app_key()), wide(name), wide(v));
    unsafe {
        RegSetKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), value.as_ptr(), REG_SZ, data.as_ptr() as *const _, (data.len() * 2) as u32);
    }
}

pub fn delete_setting(name: &str) {
    let (key, value) = (wide(app_key()), wide(name));
    unsafe {
        RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), value.as_ptr());
    }
}

pub fn set_setting(name: &str, v: u32) {
    let (key, value) = (wide(app_key()), wide(name));
    unsafe {
        RegSetKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), value.as_ptr(), REG_DWORD, &v as *const u32 as *const _, 4);
    }
}
