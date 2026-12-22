//! Where the tray icons go: on the taskbar or in the ^ menu.
//!
//! Each device's icon has its own GUID, derived from the exe path and the
//! device, so Windows remembers where the user put it (on the taskbar or in
//! the ^ menu) across restarts and updates. Windows ties an icon GUID to the
//! exe path that first used it, which is why the path is part of the GUID.
//!
//! Windows 11 puts every new icon in the ^ menu. Voltray moves each new
//! icon onto the taskbar once, by setting `IsPromoted` on the icon's entry in
//! HKCU\Control Panel\NotifyIconSettings (the same value Settings > Taskbar >
//! Other system tray icons writes), and records under
//! HKCU\Software\Voltray\TrayIcons that it did. After that it never
//! touches the icon again, so wherever the user drags it, it stays.

/// 128-bit FNV-1a over the parts, with a separator between them.
fn fnv128(parts: &[&str]) -> u128 {
    const PRIME: u128 = 0x0000_0000_0100_0000_0000_0000_0000_013B;
    let mut h: u128 = 0x6c62_272e_07bb_0142_62b8_2175_6295_c58d;
    for (i, p) in parts.iter().enumerate() {
        if i > 0 {
            h = h.wrapping_mul(PRIME); // a zero byte between parts
        }
        for b in p.bytes() {
            h ^= b as u128;
            h = h.wrapping_mul(PRIME);
        }
    }
    h
}

/// Lower-case, backslashes, no `\\?\` prefix and no trailing separator.
pub fn normalize(path: &str) -> String {
    let p = path.trim().replace('/', "\\");
    let p = p.strip_prefix(r"\\?\").unwrap_or(&p);
    p.trim_end_matches('\\').to_lowercase()
}

/// The icon GUID for one device (or the placeholder) of the exe at `exe`.
pub fn icon_guid(exe: &str, key: &str) -> u128 {
    let h = fnv128(&["Voltray icon", &normalize(exe), key]);
    // RFC 9562 version 8 (custom), variant 10.
    (h & !(0xF << 76) & !(0x3 << 62)) | (0x8 << 76) | (0x2 << 62)
}

/// The classic icon id, used only if Windows refuses the GUID. Stable per
/// device, and clear of the ids older versions used (100-599).
pub fn icon_uid(key: &str) -> u32 {
    ((fnv128(&["Voltray uid", key]) as u32) & 0x7fff_ffff) | 0x0100_0000
}

/// "{6B29FC40-CA47-1067-B31D-00DD010662DA}"
pub fn guid_string(g: u128) -> String {
    let h = format!("{g:032X}");
    format!("{{{}-{}-{}-{}-{}}}", &h[0..8], &h[8..12], &h[12..16], &h[16..20], &h[20..32])
}

/// Reads "{6B29FC40-CA47-1067-B31D-00DD010662DA}", with or without braces.
pub fn parse_guid(s: &str) -> Option<u128> {
    let s = s.trim();
    let s = s.strip_prefix('{').and_then(|t| t.strip_suffix('}')).unwrap_or(s);
    let groups: Vec<&str> = s.split('-').collect();
    if groups.iter().map(|g| g.len()).collect::<Vec<_>>() != [8, 4, 4, 4, 12] {
        return None;
    }
    let hex: String = groups.concat();
    if !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    u128::from_str_radix(&hex, 16).ok()
}

/// A GUID as Windows stores it in binary (first three groups little-endian).
pub fn guid_from_bytes(b: &[u8]) -> Option<u128> {
    let b: &[u8; 16] = b.try_into().ok()?;
    let d1 = u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as u128;
    let d2 = u16::from_le_bytes([b[4], b[5]]) as u128;
    let d3 = u16::from_le_bytes([b[6], b[7]]) as u128;
    let d4 = u64::from_be_bytes(b[8..16].try_into().unwrap()) as u128;
    Some((d1 << 96) | (d2 << 80) | (d3 << 64) | d4)
}

/// Windows writes paths under known folders as "{FOLDERID}\rest"
/// ("{374DE290-123F-4565-9164-39C4925E467B}\Voltray\voltray.exe"
/// for Downloads). `resolve` turns a folder id into its path.
pub fn expand(path: &str, resolve: impl Fn(u128) -> Option<String>) -> String {
    if let Some(rest) = path.strip_prefix('{') {
        if let Some(end) = rest.find('}') {
            if let Some(base) = parse_guid(&rest[..end]).and_then(resolve) {
                return format!("{}{}", base.trim_end_matches('\\'), &rest[end + 1..]);
            }
        }
    }
    path.to_string()
}

/// One entry of HKCU\Control Panel\NotifyIconSettings.
#[derive(Clone, Debug, Default)]
pub struct Entry {
    /// ExecutablePath, with any known-folder id expanded.
    pub path: String,
    pub uid: Option<u32>,
    pub promoted: Option<u32>,
    /// GUIDs found in the entry's other values (text or 16-byte binary).
    pub guids: Vec<u128>,
}

/// Is `e` the entry of our icon? The exe path must match; then the GUID if
/// Windows recorded one, else the classic id.
pub fn is_ours(e: &Entry, exe: &str, guid: Option<u128>, uid: u32) -> bool {
    if normalize(&e.path) != normalize(exe) {
        return false;
    }
    match guid {
        Some(g) if !e.guids.is_empty() => e.guids.contains(&g),
        _ => e.uid == Some(uid),
    }
}

/// What to do with our icon's entry on one pass.
#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    /// Shown on the taskbar: remember it's done, never touch it again.
    Done,
    /// In the ^ menu: put it on the taskbar.
    Promote,
}

/// `tries` = how many times we already set it for this icon. Windows may write
/// the entry again just after creating it; after three tries, leave it.
pub fn step(e: &Entry, tries: u32) -> Step {
    if e.promoted == Some(1) || tries >= 3 {
        Step::Done
    } else {
        Step::Promote
    }
}

#[cfg(windows)]
pub mod win {
    use super::{expand, guid_from_bytes, guid_string, parse_guid, Entry};
    use crate::winutil::wide;
    use std::ptr::{null, null_mut};
    use windows_sys::core::{GUID, PWSTR};
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Com::CoTaskMemFree;
    use windows_sys::Win32::System::Registry::*;
    use windows_sys::Win32::UI::Shell::SHGetKnownFolderPath;

    const SETTINGS: &str = r"Control Panel\NotifyIconSettings";
    const DONE: &str = r"Software\Voltray\TrayIcons";

    fn known_folder(id: u128) -> Option<String> {
        let g = GUID::from_u128(id);
        let mut p: PWSTR = null_mut();
        unsafe {
            let hr = SHGetKnownFolderPath(&g, 0, null_mut(), &mut p);
            if hr < 0 || p.is_null() {
                if !p.is_null() {
                    CoTaskMemFree(p as *const _);
                }
                return None;
            }
            let mut len = 0;
            while *p.add(len) != 0 {
                len += 1;
            }
            let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, len));
            CoTaskMemFree(p as *const _);
            Some(s)
        }
    }

    fn text(data: &[u8]) -> String {
        let w: Vec<u16> = data.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        let end = w.iter().position(|&c| c == 0).unwrap_or(w.len());
        String::from_utf16_lossy(&w[..end])
    }

    /// Read one entry's values.
    unsafe fn read_entry(k: HKEY) -> Entry {
        let mut e = Entry::default();
        let (mut max_name, mut max_data) = (0u32, 0u32);
        RegQueryInfoKeyW(
            k,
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
            let mut nlen = name.len() as u32;
            let mut dlen = data.len() as u32;
            let mut ty = 0u32;
            let r = RegEnumValueW(k, i, name.as_mut_ptr(), &mut nlen, null(), &mut ty, data.as_mut_ptr(), &mut dlen);
            if r != ERROR_SUCCESS {
                break;
            }
            let n = String::from_utf16_lossy(&name[..nlen as usize]);
            let d = &data[..dlen as usize];
            match ty {
                REG_SZ | REG_EXPAND_SZ if n.eq_ignore_ascii_case("ExecutablePath") => e.path = expand(&text(d), known_folder),
                REG_SZ | REG_EXPAND_SZ => e.guids.extend(parse_guid(&text(d))),
                REG_BINARY => e.guids.extend(guid_from_bytes(d)),
                REG_DWORD if d.len() >= 4 => {
                    let v = u32::from_le_bytes([d[0], d[1], d[2], d[3]]);
                    if n.eq_ignore_ascii_case("UID") {
                        e.uid = Some(v);
                    } else if n.eq_ignore_ascii_case("IsPromoted") {
                        e.promoted = Some(v);
                    }
                }
                _ => {}
            }
        }
        e
    }

    /// Every icon entry, with its subkey name. None where Windows keeps no
    /// such list (Windows 10).
    pub fn entries() -> Option<Vec<(String, Entry)>> {
        let path = wide(SETTINGS);
        let mut root: HKEY = null_mut();
        unsafe {
            if RegOpenKeyExW(HKEY_CURRENT_USER, path.as_ptr(), 0, KEY_READ, &mut root) != ERROR_SUCCESS {
                return None;
            }
            let mut out = Vec::new();
            let mut buf = [0u16; 256];
            for i in 0.. {
                let mut len = buf.len() as u32;
                let r = RegEnumKeyExW(root, i, buf.as_mut_ptr(), &mut len, null(), null_mut(), null_mut(), null_mut());
                if r != ERROR_SUCCESS {
                    break;
                }
                let sub = String::from_utf16_lossy(&buf[..len as usize]);
                let w = wide(&sub);
                let mut k: HKEY = null_mut();
                if RegOpenKeyExW(root, w.as_ptr(), 0, KEY_READ, &mut k) == ERROR_SUCCESS {
                    out.push((sub, read_entry(k)));
                    RegCloseKey(k);
                }
            }
            RegCloseKey(root);
            Some(out)
        }
    }

    /// Put the icon of this entry on the taskbar.
    pub fn promote(sub: &str) -> bool {
        let path = wide(&format!(r"{SETTINGS}\{sub}"));
        let name = wide("IsPromoted");
        let one: u32 = 1;
        unsafe {
            RegSetKeyValueW(HKEY_CURRENT_USER, path.as_ptr(), name.as_ptr(), REG_DWORD, &one as *const u32 as *const _, 4)
                == ERROR_SUCCESS
        }
    }

    /// Did we already put this icon on the taskbar once?
    pub fn done(guid: u128) -> bool {
        let (key, name) = (wide(DONE), wide(&guid_string(guid)));
        let mut v = 0u32;
        let mut size = 4u32;
        unsafe {
            RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), RRF_RT_REG_DWORD, null_mut(), &mut v as *mut u32 as *mut _, &mut size)
                == ERROR_SUCCESS
        }
    }

    pub fn mark_done(guid: u128) {
        let (key, name) = (wide(DONE), wide(&guid_string(guid)));
        let one: u32 = 1;
        unsafe {
            RegSetKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), REG_DWORD, &one as *const u32 as *const _, 4);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXE: &str = r"C:\Users\Camille\Downloads\Voltray\voltray.exe";
    const DOWNLOADS: u128 = 0x374DE290_123F_4565_9164_39C4925E467B;

    #[test]
    fn guid_is_stable_per_device_and_exe() {
        let a = icon_guid(EXE, "ss:2232");
        assert_eq!(a, icon_guid(&EXE.to_uppercase(), "ss:2232"), "path case doesn't matter");
        assert_eq!(a, icon_guid(&format!(r"\\?\{EXE}"), "ss:2232"));
        assert_ne!(a, icon_guid(EXE, "lg:pro wireless"));
        assert_ne!(a, icon_guid(r"C:\Tools\voltray.exe", "ss:2232"), "another exe path gets its own GUID");
        let s = guid_string(a);
        assert_eq!(s.len(), 38);
        assert_eq!(&s[15..16], "8", "version 8: {s}");
        assert!("89AB".contains(&s[20..21]), "variant: {s}");
        assert_eq!(parse_guid(&s), Some(a));
    }

    #[test]
    fn uid_is_stable_and_clear_of_old_ids() {
        assert_eq!(icon_uid("bt:aa"), icon_uid("bt:aa"));
        assert_ne!(icon_uid("bt:aa"), icon_uid("bt:ab"));
        for k in ["ss:2232", "lg:pro wireless", "_none"] {
            assert!(icon_uid(k) >= 0x0100_0000);
        }
    }

    #[test]
    fn guid_text_and_binary() {
        let g = 0x6B29FC40_CA47_1067_B31D_00DD010662DA;
        assert_eq!(guid_string(g), "{6B29FC40-CA47-1067-B31D-00DD010662DA}");
        assert_eq!(parse_guid("6b29fc40-ca47-1067-b31d-00dd010662da"), Some(g));
        assert_eq!(parse_guid("Voltray"), None);
        assert_eq!(parse_guid("{6B29FC40-CA47-1067-B31D-00DD010662D}"), None);
        let bytes = [0x40, 0xFC, 0x29, 0x6B, 0x47, 0xCA, 0x67, 0x10, 0xB3, 0x1D, 0x00, 0xDD, 0x01, 0x06, 0x62, 0xDA];
        assert_eq!(guid_from_bytes(&bytes), Some(g));
        assert_eq!(guid_from_bytes(&bytes[..15]), None);
    }

    #[test]
    fn expands_known_folders() {
        let resolve = |id: u128| (id == DOWNLOADS).then(|| r"C:\Users\Camille\Downloads".to_string());
        let stored = r"{374DE290-123F-4565-9164-39C4925E467B}\Voltray\voltray.exe";
        assert_eq!(expand(stored, resolve), EXE);
        assert_eq!(expand(EXE, resolve), EXE);
        let unknown = r"{00000000-0000-0000-0000-000000000000}\x.exe";
        assert_eq!(expand(unknown, resolve), unknown);
    }

    #[test]
    fn finds_our_entry() {
        let g = icon_guid(EXE, "ss:2232");
        let uid = icon_uid("ss:2232");
        let by_guid = Entry { path: EXE.to_lowercase(), uid: Some(0), promoted: None, guids: vec![g] };
        assert!(is_ours(&by_guid, EXE, Some(g), uid));
        assert!(!is_ours(&by_guid, EXE, Some(icon_guid(EXE, "lg:pro wireless")), uid));
        assert!(!is_ours(&by_guid, r"C:\Other\voltray.exe", Some(g), uid));

        // No GUID recorded: fall back to the classic id.
        let by_uid = Entry { path: EXE.into(), uid: Some(uid), promoted: Some(0), guids: vec![] };
        assert!(is_ours(&by_uid, EXE, Some(g), uid));
        assert!(is_ours(&by_uid, EXE, None, uid));
        // An entry left by an older version (id 100) is not ours.
        let old = Entry { path: EXE.into(), uid: Some(100), promoted: Some(1), guids: vec![] };
        assert!(!is_ours(&old, EXE, Some(g), uid));
    }

    #[test]
    fn promotes_once_then_leaves_it() {
        let hidden = Entry { promoted: Some(0), ..Default::default() };
        let new = Entry { promoted: None, ..Default::default() };
        let shown = Entry { promoted: Some(1), ..Default::default() };
        assert_eq!(step(&new, 0), Step::Promote);
        assert_eq!(step(&hidden, 0), Step::Promote);
        assert_eq!(step(&shown, 1), Step::Done);
        assert_eq!(step(&hidden, 3), Step::Done, "gives up if Windows keeps resetting it");
    }
}
