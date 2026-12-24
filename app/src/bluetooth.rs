//! Any Bluetooth device whose battery Windows already knows (the level shown in
//! Settings > Bluetooth & devices). Windows stores it as a device property:
//! {104EA319-6EE2-4701-BD47-8DDBF425BBE5} 2, and whether the device is
//! connected as {83DA6326-97A6-4088-9453-A1923F573B29} 15.
//!
//! AirPods and Beats also say the level of each side: `airpods.rs` hears it, and
//! it takes the place of Windows' one here, which some of them don't even have.

use crate::model::Kind;

/// The 12-hex-digit Bluetooth address inside a device instance id, e.g.
/// `BTHLE\DEV_A1B2C3D4E5F6\7&...` or `BTHENUM\{...}_LOCALMFG&0002\7&...&A1B2C3D4E5F6_C00000000`.
pub fn bt_address(id: &str) -> Option<String> {
    id.to_ascii_uppercase()
        .split(['\\', '&', '_', '#'])
        .rev()
        .find(|t| t.len() == 12 && t.chars().all(|c| c.is_ascii_hexdigit()))
        .map(str::to_string)
}

/// Guess the kind of device from its name.
pub fn kind_from_name(name: &str) -> Option<Kind> {
    let n = name.to_lowercase();
    let words: Vec<&str> = n.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let has = |needles: &[&str]| needles.iter().any(|k| n.contains(k));
    let word = |needles: &[&str]| needles.iter().any(|k| words.contains(k));

    // Over the head, with one battery.
    if has(&["airpods max"]) {
        return Some(Kind::Headset);
    }
    if has(&["earbud", "buds", "airpods", "freebuds", "galaxy buds", "pixel buds"]) || n.starts_with("wf-") {
        return Some(Kind::Earbuds);
    }
    if has(&["speaker", "enceinte", "lautsprecher", "altavoz", "soundlink", "boombox", "wonderboom", "megaboom", "soundcore motion"]) {
        return Some(Kind::Speaker);
    }
    if has(&["headset", "headphone", "casque", "arctis", "hands-free", "écouteur", "ecouteur", "kopfhörer", "auricular", "quietcomfort"])
        || n.starts_with("wh-")
    {
        return Some(Kind::Headset);
    }
    if has(&["controller", "gamepad", "manette", "dualsense", "dualshock", "joy-con", "xbox"]) {
        return Some(Kind::Controller);
    }
    if has(&["mouse", "souris", "maus", "ratón", "raton", "trackball", "mx master", "mx anywhere", "mx ergo", "superlight", "basilisk", "deathadder", "viper", "aerox"]) {
        return Some(Kind::Mouse);
    }
    if has(&["keyboard", "clavier", "tastatur", "teclado", "keyz", "keys", "keychron", "mx mechanical"]) || word(&["kb", "kbd"]) {
        return Some(Kind::Keyboard);
    }
    None
}

/// Strip the profile suffixes Windows adds to classic Bluetooth audio nodes.
pub fn clean_name(name: &str) -> String {
    let mut s = name.trim().to_string();
    for suffix in [" Hands-Free AG", " Hands-Free", " Avrcp Transport", " Stereo", " - Find My"] {
        if let Some(stripped) = s.strip_suffix(suffix) {
            s = stripped.trim().to_string();
        }
    }
    s
}

#[cfg(windows)]
pub use io::{connected, describe, found, poll, BtState};

#[cfg(windows)]
mod io {
    use super::*;
    use crate::model::{Reading, Status};
    use std::collections::{HashMap, HashSet};
    use std::ptr::null;
    use windows_sys::core::GUID;
    use windows_sys::Win32::Devices::DeviceAndDriverInstallation::*;
    use windows_sys::Win32::Devices::Properties::*;
    use windows_sys::Win32::Foundation::DEVPROPKEY;

    const BATTERY: DEVPROPKEY =
        DEVPROPKEY { fmtid: GUID::from_u128(0x104ea319_6ee2_4701_bd47_8ddbf425bbe5), pid: 2 };
    const CONNECTED: DEVPROPKEY =
        DEVPROPKEY { fmtid: GUID::from_u128(0x83da6326_97a6_4088_9453_a1923f573b29), pid: 15 };

    /// The maker and product a classic Bluetooth device gives when it's paired
    /// (DEVPKEY_Bluetooth_DeviceVID and DevicePID).
    const BT_VID: DEVPROPKEY = DEVPROPKEY { fmtid: GUID::from_u128(0x2bd67d8b_8beb_48d5_87e0_6cda3428040a), pid: 7 };
    const BT_PID: DEVPROPKEY = DEVPROPKEY { fmtid: GUID::from_u128(0x2bd67d8b_8beb_48d5_87e0_6cda3428040a), pid: 8 };

    const BT_VID_SOURCE: DEVPROPKEY = DEVPROPKEY { fmtid: GUID::from_u128(0x2bd67d8b_8beb_48d5_87e0_6cda3428040a), pid: 6 };
    /// What a classic device says it is (DEVPKEY_Bluetooth_ClassOfDevice).
    const BT_CLASS: DEVPROPKEY = DEVPROPKEY { fmtid: GUID::from_u128(0x2bd67d8b_8beb_48d5_87e0_6cda3428040a), pid: 10 };

    const CLASS_KEYBOARD: u128 = 0x4d36e96b_e325_11ce_bfc1_08002be10318;
    const CLASS_MOUSE: u128 = 0x4d36e96f_e325_11ce_bfc1_08002be10318;
    const CLASS_MEDIA: u128 = 0x4d36e96c_e325_11ce_bfc1_08002be10318;
    const CLASS_AUDIO_ENDPOINT: u128 = 0xc166523c_fe0c_4a94_a586_f1a80cfbbf3e;

    /// AirPods and Beats that were heard: they say when they charge.
    const AIRPODS: &str = "Bluetooth (AirPods)";

    #[derive(Default)]
    pub struct BtState {
        kinds: HashMap<String, Kind>,
        /// Devices seen connected during this session, or in the last days
        /// (`remember`): they stay, greyed, while they're off. Paired
        /// devices never seen stay hidden.
        seen: HashSet<String>,
        /// Hears the levels of AirPods and Beats.
        ears: crate::airpods::Ears,
    }

    impl BtState {
        /// The devices the history saw lately, by their keys.
        pub fn remember(&mut self, keys: &[String]) {
            self.seen.extend(keys.iter().filter_map(|k| k.strip_prefix("bt:")).map(str::to_string));
        }
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn guid_u128(g: &GUID) -> u128 {
        ((g.data1 as u128) << 96)
            | ((g.data2 as u128) << 80)
            | ((g.data3 as u128) << 64)
            | u64::from_be_bytes(g.data4) as u128
    }

    fn present_ids() -> Vec<String> {
        for _ in 0..3 {
            unsafe {
                let mut len = 0u32;
                if CM_Get_Device_ID_List_SizeW(&mut len, null(), CM_GETIDLIST_FILTER_PRESENT) != CR_SUCCESS {
                    return Vec::new();
                }
                let mut buf = vec![0u16; len as usize + 1];
                let cr = CM_Get_Device_ID_ListW(null(), buf.as_mut_ptr(), buf.len() as u32, CM_GETIDLIST_FILTER_PRESENT);
                if cr == CR_BUFFER_SMALL {
                    continue; // a device appeared in between
                }
                if cr != CR_SUCCESS {
                    return Vec::new();
                }
                return buf
                    .split(|&c| c == 0)
                    .filter(|s| !s.is_empty())
                    .map(String::from_utf16_lossy)
                    .collect();
            }
        }
        Vec::new()
    }

    fn locate(id: &str) -> Option<u32> {
        let w = wide(id);
        let mut inst = 0u32;
        let cr = unsafe { CM_Locate_DevNodeW(&mut inst, w.as_ptr(), CM_LOCATE_DEVNODE_NORMAL) };
        (cr == CR_SUCCESS).then_some(inst)
    }

    fn prop(inst: u32, key: &DEVPROPKEY) -> Option<(u32, Vec<u8>)> {
        unsafe {
            let mut ty = 0u32;
            let mut size = 0u32;
            let cr = CM_Get_DevNode_PropertyW(inst, key, &mut ty, std::ptr::null_mut(), &mut size, 0);
            if cr != CR_BUFFER_SMALL || size == 0 {
                return None;
            }
            let mut buf = vec![0u8; size as usize];
            if CM_Get_DevNode_PropertyW(inst, key, &mut ty, buf.as_mut_ptr(), &mut size, 0) != CR_SUCCESS {
                return None;
            }
            buf.truncate(size as usize);
            Some((ty, buf))
        }
    }

    fn prop_u8(inst: u32, key: &DEVPROPKEY) -> Option<u8> {
        match prop(inst, key)? {
            (DEVPROP_TYPE_BYTE, b) if !b.is_empty() => Some(b[0]),
            _ => None,
        }
    }

    fn prop_u16(inst: u32, key: &DEVPROPKEY) -> Option<u16> {
        match prop(inst, key)? {
            (DEVPROP_TYPE_UINT16, b) if b.len() == 2 => Some(u16::from_le_bytes([b[0], b[1]])),
            _ => None,
        }
    }

    fn prop_u32(inst: u32, key: &DEVPROPKEY) -> Option<u32> {
        match prop(inst, key)? {
            (DEVPROP_TYPE_UINT32, b) if b.len() == 4 => Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]])),
            _ => None,
        }
    }

    fn prop_bool(inst: u32, key: &DEVPROPKEY) -> Option<bool> {
        match prop(inst, key)? {
            (DEVPROP_TYPE_BOOLEAN, b) if !b.is_empty() => Some(b[0] != 0),
            _ => None,
        }
    }

    fn prop_string(inst: u32, key: &DEVPROPKEY) -> Option<String> {
        match prop(inst, key)? {
            (DEVPROP_TYPE_STRING, b) => {
                let w: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|&c| c != 0).collect();
                let s = String::from_utf16_lossy(&w);
                (!s.trim().is_empty()).then_some(s)
            }
            _ => None,
        }
    }

    fn prop_guid(inst: u32, key: &DEVPROPKEY) -> Option<u128> {
        match prop(inst, key)? {
            (DEVPROP_TYPE_GUID, b) if b.len() >= 16 => {
                let g = GUID {
                    data1: u32::from_le_bytes([b[0], b[1], b[2], b[3]]),
                    data2: u16::from_le_bytes([b[4], b[5]]),
                    data3: u16::from_le_bytes([b[6], b[7]]),
                    data4: [b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15]],
                };
                Some(guid_u128(&g))
            }
            _ => None,
        }
    }

    fn name_of(inst: u32) -> Option<String> {
        prop_string(inst, &DEVPKEY_Device_FriendlyName).or_else(|| prop_string(inst, &DEVPKEY_Device_DeviceDesc))
    }

    fn is_bt(id: &str) -> bool {
        let u = id.to_ascii_uppercase();
        u.starts_with("BTHENUM\\") || u.starts_with("BTHLE\\")
    }

    /// Look at the other devices in the same container (the keyboard, mouse or
    /// audio endpoint Windows created for this Bluetooth device).
    fn kind_from_container(container: u128, ids: &[String]) -> Option<Kind> {
        let (mut audio, mut keyboard, mut mouse) = (false, false, false);
        for id in ids {
            let Some(inst) = locate(id) else { continue };
            if prop_guid(inst, &DEVPKEY_Device_ContainerId) != Some(container) {
                continue;
            }
            match prop_guid(inst, &DEVPKEY_Device_ClassGuid) {
                Some(CLASS_AUDIO_ENDPOINT) | Some(CLASS_MEDIA) => audio = true,
                Some(CLASS_KEYBOARD) => keyboard = true,
                Some(CLASS_MOUSE) => mouse = true,
                _ => {}
            }
        }
        match (audio, keyboard, mouse) {
            (true, _, _) => Some(Kind::Headset),
            (false, false, true) => Some(Kind::Mouse),
            // Many keyboards also expose a mouse collection; mice whose name
            // gives them away were already caught by `kind_from_name`.
            (false, true, _) => Some(Kind::Keyboard),
            _ => None,
        }
    }

    struct Found {
        addr: String,
        battery_id: String,
        name: String,
        /// None: AirPods Windows has no level for.
        level: Option<u8>,
        /// The model of AirPods or Beats.
        apple: Option<u16>,
        connected: bool,
        inst: u32,
    }

    fn scan(ids: &[String]) -> Vec<Found> {
        let bt: Vec<&String> = ids.iter().filter(|i| is_bt(i)).collect();
        let mut found: Vec<Found> = Vec::new();
        for id in &bt {
            let Some(inst) = locate(id) else { continue };
            let level = prop_u8(inst, &BATTERY).map(|l| l.min(100));
            let model = crate::airpods::paired_model(id).or_else(|| {
                let vid = prop_u16(inst, &BT_VID)?;
                crate::airpods::sound_model(vid, prop_u16(inst, &BT_PID)?)
            });
            if level.is_none() && model.is_none() {
                continue;
            }
            let Some(addr) = bt_address(id) else { continue };
            // AirPods have several nodes: one tells the model, another may have the level.
            if let Some(f) = found.iter_mut().find(|f| f.addr == addr) {
                f.apple = f.apple.or(model);
                if f.level.is_none() && level.is_some() {
                    (f.level, f.battery_id) = (level, id.to_string());
                }
                continue;
            }
            // The device's own node ("...\DEV_<address>") has the clean name
            // and usually the connection flag.
            let dev_inst = bt
                .iter()
                .find(|i| {
                    let u = i.to_ascii_uppercase();
                    u.starts_with(&format!("BTHENUM\\DEV_{addr}")) || u.starts_with(&format!("BTHLE\\DEV_{addr}"))
                })
                .and_then(|i| locate(i));
            let own = prop_bool(inst, &CONNECTED);
            let device = dev_inst.and_then(|d| prop_bool(d, &CONNECTED));
            // For AirPods the device itself knows best, not one of its services.
            let connected = if model.is_some() { device.or(own) } else { own.or(device) }.unwrap_or(level.is_some());
            let name = dev_inst
                .and_then(name_of)
                .or_else(|| name_of(inst))
                .map(|n| clean_name(&n))
                .unwrap_or_else(|| format!("Bluetooth device {addr}"));
            found.push(Found { addr, battery_id: id.to_string(), name, level, apple: model, connected, inst });
        }
        found
    }

    /// For the report: connected devices that give no level, by their maker's and
    /// product's numbers only.
    fn no_level(ids: &[String], found: &[Found], log: &mut Vec<String>) {
        for id in ids.iter().filter(|i| i.to_ascii_uppercase().starts_with("BTHENUM\\DEV_")) {
            let Some(inst) = locate(id) else { continue };
            if prop_bool(inst, &CONNECTED) != Some(true) || bt_address(id).is_some_and(|a| found.iter().any(|f| f.addr == a)) {
                continue;
            }
            let hex = |key| prop_u16(inst, key).map_or_else(|| "?".to_string(), |n| format!("{n:04x}"));
            log.push(format!("Bluetooth: {}:{} is connected, without a level", hex(&BT_VID), hex(&BT_PID)));
        }
    }

    pub fn poll(state: &mut BtState, log: &mut Vec<String>) -> Vec<Reading> {
        let ids = present_ids();
        let mut out = Vec::new();
        let all = scan(&ids);
        let pairs: Vec<(String, u16)> = all.iter().filter(|f| f.connected).filter_map(|f| Some((f.addr.clone(), f.apple?))).collect();
        let heard = state.ears.poll(&pairs, log);
        no_level(&ids, &all, log);
        for f in all {
            let own = heard.get(&f.addr).copied();
            // Bluetooth doesn't report charging; while disconnected Windows
            // keeps a stale value, so show the device as offline.
            let (status, buds) = match (own, f.level) {
                _ if !f.connected => (Status::Offline, None),
                (Some(own), _) => own,
                (None, Some(level)) => (Status::Online { level, charging: false }, None),
                // On this PC, but not heard yet.
                (None, None) => (Status::Silent, None),
            };
            if status != Status::Offline {
                state.seen.insert(f.addr.clone());
            } else if !state.seen.contains(&f.addr) {
                continue;
            }
            let kind = match state.kinds.get(&f.addr) {
                Some(k) => *k,
                None => {
                    let audio_profile = ids.iter().any(|i| {
                        let u = i.to_ascii_uppercase();
                        u.contains(&f.addr) && (u.contains("{0000111E-") || u.contains("{0000110B-") || u.contains("{00001108-"))
                    });
                    let k = kind_from_name(&f.name)
                        .or(audio_profile.then_some(Kind::Headset))
                        .or_else(|| prop_guid(f.inst, &DEVPKEY_Device_ContainerId).and_then(|c| kind_from_container(c, &ids)))
                        .unwrap_or(Kind::Other);
                    // No name or address: the log goes in the report people share.
                    log.push(format!("Bluetooth: a device classified as {k:?}"));
                    state.kinds.insert(f.addr.clone(), k);
                    k
                }
            };
            out.push(Reading {
                key: format!("bt:{}", f.addr),
                kind,
                name: f.name,
                status,
                source: if own.is_some() || f.level.is_none() { AIRPODS } else { "Bluetooth (Windows)" },
                buds,
                check: None,
            });
        }
        out
    }

    /// The connected devices Windows has no level for (`unread.rs` keeps the ones
    /// worth a card), and the names of the ones it has a level for. Only what
    /// Windows already knows: no device is asked anything.
    pub fn connected() -> (Vec<crate::unread::BtInfo>, Vec<String>) {
        use crate::unread::{self, BtInfo};
        let ids = present_ids();
        let read = scan(&ids);
        let mut out: Vec<BtInfo> = Vec::new();
        for id in &ids {
            let up = id.to_ascii_uppercase();
            let classic = up.starts_with("BTHENUM\\DEV_");
            if !classic && !up.starts_with("BTHLE\\DEV_") {
                continue;
            }
            let (Some(addr), Some(inst)) = (bt_address(id), locate(id)) else { continue };
            if prop_bool(inst, &CONNECTED) != Some(true) || read.iter().any(|f| f.addr == addr) {
                continue;
            }
            let i = out.iter().position(|b| b.addr == addr).unwrap_or_else(|| {
                let name = name_of(inst).map(|n| clean_name(&n)).unwrap_or_else(|| "Bluetooth".into());
                let mut b = BtInfo { addr: addr.clone(), name, ..BtInfo::default() };
                for s in ids.iter().filter(|s| s.len() > addr.len() && s.to_ascii_uppercase().starts_with("BTH") && s.to_ascii_uppercase().contains(&addr)) {
                    b.ids = b.ids.or_else(|| unread::ids(s));
                    if let Some(s) = unread::service(s, &addr).filter(|s| !b.services.contains(s)) {
                        b.services.push(s);
                    }
                }
                b.kind = prop_guid(inst, &DEVPKEY_Device_ContainerId).and_then(|c| kind_from_container(c, &ids));
                out.push(b);
                out.len() - 1
            });
            let b = &mut out[i];
            if classic {
                b.classic = true;
                b.class = prop_u32(inst, &BT_CLASS);
                if let (Some(vid), Some(pid)) = (prop_u16(inst, &BT_VID), prop_u16(inst, &BT_PID)) {
                    // Where the number comes from (DEVPKEY_Bluetooth_DeviceVIDSource): 2 is USB's list.
                    let usb = b.ids.map_or_else(|| prop_u8(inst, &BT_VID_SOURCE) == Some(2), |i| i.usb);
                    b.ids = b.ids.or((vid != 0).then_some(unread::Ids { vid, pid, usb }));
                }
            } else {
                b.low_energy = true;
            }
        }
        (out, read.into_iter().map(|f| f.name).collect())
    }

    /// Lines for the diagnostics report.
    /// Bluetooth devices with a battery level, for the offline checks of
    /// "Fix a problem…". Their names stay on the PC.
    pub fn found() -> Vec<crate::found::BtDevice> {
        scan(&present_ids())
            .into_iter()
            .filter_map(|f| Some(crate::found::BtDevice { name: f.name, level: f.level?, connected: f.connected }))
            .collect()
    }

    pub fn describe() -> Vec<String> {
        let ids = present_ids();
        scan(&ids)
            .into_iter()
            .filter_map(|f| {
                Some(format!(
                    "{:<32} {:>3}%  {}  [{}]",
                    f.name,
                    f.level?,
                    if f.connected { "connected" } else { "disconnected" },
                    f.battery_id
                ))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses() {
        assert_eq!(bt_address(r"BTHLE\DEV_A1B2C3D4E5F6\7&1234ABCD&0&A1B2C3D4E5F6").as_deref(), Some("A1B2C3D4E5F6"));
        assert_eq!(
            bt_address(r"BTHENUM\{0000111e-0000-1000-8000-00805f9b34fb}_LOCALMFG&0002\7&2a2b3c&0&a1b2c3d4e5f6_C00000000").as_deref(),
            Some("A1B2C3D4E5F6")
        );
        assert_eq!(bt_address(r"USB\VID_046D&PID_C539\5&1"), None);
    }

    #[test]
    fn names() {
        assert_eq!(kind_from_name("KEYZ ELITE 300"), Some(Kind::Keyboard));
        assert_eq!(kind_from_name("MX Master 3S"), Some(Kind::Mouse));
        assert_eq!(kind_from_name("MX Keys S"), Some(Kind::Keyboard));
        assert_eq!(kind_from_name("WH-1000XM4"), Some(Kind::Headset));
        assert_eq!(kind_from_name("WF-1000XM5"), Some(Kind::Earbuds));
        assert_eq!(kind_from_name("Camille's AirPods Pro"), Some(Kind::Earbuds));
        assert_eq!(kind_from_name("Camille's AirPods Max"), Some(Kind::Headset));
        assert_eq!(kind_from_name("Galaxy Buds2 Pro"), Some(Kind::Earbuds));
        assert_eq!(kind_from_name("JBL Flip 6 speaker"), Some(Kind::Speaker));
        assert_eq!(kind_from_name("Bose SoundLink Flex"), Some(Kind::Speaker));
        assert_eq!(kind_from_name("Arctis Nova 7"), Some(Kind::Headset));
        assert_eq!(kind_from_name("BT5.0 KB"), Some(Kind::Keyboard));
        assert_eq!(kind_from_name("Xbox Wireless Controller"), Some(Kind::Controller));
        assert_eq!(kind_from_name("DualSense Wireless Controller"), Some(Kind::Controller));
        assert_eq!(kind_from_name("Pixel Watch"), None);
        assert_eq!(clean_name("WH-1000XM4 Hands-Free AG"), "WH-1000XM4");
        assert_eq!(clean_name("AirPods Pro - Find My"), "AirPods Pro");
    }
}
