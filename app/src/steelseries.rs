//! SteelSeries wireless headsets, read through their USB dongle / base station.
//!
//! Every model speaks a slightly different HID protocol. The product ids,
//! interfaces, commands and byte offsets below follow the open-source
//! HeadsetControl project (github.com/Sapd/HeadsetControl), which documents
//! them per model.

use crate::model::{clamp_pct, map_range, Buds, Side, Status};

pub const VID: u16 = 0x1038;

#[derive(Clone, Copy, Debug)]
pub enum Proto {
    /// Older Arctis: send `req`, battery byte in the reply.
    Legacy {
        req: &'static [u8],
        bat: usize,
        status: Option<usize>,
        offline: u8,
        charging: Option<u8>,
        min: i32,
        max: i32,
    },
    /// Arctis Nova 7 family: `00 b0` status query.
    Nova7,
    /// Arctis Nova 5 / Nova 3P / 3X: `00 b0` status query.
    Nova5,
    /// Arctis 7+: `00 b0` status query, battery in 0..4 steps.
    Nova7Plus,
    /// Arctis GameBuds: `00 b0`, one level per earbud.
    GameBuds,
    /// Arctis Nova Pro Wireless base station: `06 b0`.
    NovaProWireless,
    /// Arctis Pro Wireless: two-step `41 aa` / `40 aa`.
    ProWireless,
}

pub struct Model {
    pub name: &'static str,
    pub pids: &'static [u16],
    /// Preferred HID collection (usage page, usage).
    pub usage: Option<(u16, u16)>,
    /// USB interface number to fall back to; 0 means "first one".
    pub iface: i32,
    pub proto: Proto,
}

/// Nova 7 variants that report battery in five steps (0..4) rather than 0..100.
const NOVA7_DISCRETE: &[u16] = &[0x2202, 0x2206, 0x220a, 0x223a, 0x227a, 0x22a4];

pub static MODELS: &[Model] = &[
    Model {
        name: "SteelSeries Arctis Nova 7",
        pids: &[
            0x2202, 0x22a1, 0x227e, 0x2206, 0x2258, 0x229e, 0x22ad, 0x223a, 0x22a9, 0x227a, 0x22a4,
            0x22a5, // Nova 7 / 7X / Gen 2 / special editions
            0x220a, 0x22a7, 0x2298, // Nova 7P
        ],
        usage: Some((0xffc0, 0x0001)),
        iface: 3,
        proto: Proto::Nova7,
    },
    Model {
        name: "SteelSeries Arctis Nova 5",
        pids: &[0x2232, 0x2253],
        usage: Some((0xffc0, 0x0001)),
        iface: 3,
        proto: Proto::Nova5,
    },
    Model {
        name: "SteelSeries Arctis Nova 3P Wireless",
        pids: &[0x2269, 0x226d],
        usage: Some((0xffc0, 0x0001)),
        iface: 3,
        proto: Proto::Nova5,
    },
    Model {
        name: "SteelSeries Arctis Nova Pro Wireless",
        pids: &[0x12e0, 0x12e5],
        usage: None,
        iface: 4,
        proto: Proto::NovaProWireless,
    },
    Model {
        name: "SteelSeries Arctis 7+",
        pids: &[0x220e, 0x2212, 0x2216, 0x2236],
        usage: Some((0xffc0, 0x0001)),
        iface: 3,
        proto: Proto::Nova7Plus,
    },
    Model {
        name: "SteelSeries Arctis GameBuds",
        pids: &[0x230a],
        usage: Some((0xffc0, 0x0001)),
        iface: 3,
        proto: Proto::GameBuds,
    },
    Model {
        name: "SteelSeries Arctis 1 Wireless",
        pids: &[0x12b3, 0x12b6, 0x12d7, 0x12d5], // Arctis 1, 1 Xbox, 7X, 7P
        usage: Some((0xff43, 0x0202)),
        iface: 3,
        proto: Proto::Legacy {
            req: &[0x06, 0x12],
            bat: 3,
            status: Some(2),
            offline: 0x01,
            charging: None,
            min: 0,
            max: 100,
        },
    },
    Model {
        name: "SteelSeries Arctis 7",
        pids: &[0x1260, 0x12ad, 0x1252, 0x1280], // Arctis 7, 7 2019, Pro 2019, Pro GameDAC
        usage: Some((0xff43, 0x0202)),
        iface: 5,
        proto: Proto::Legacy {
            req: &[0x06, 0x18],
            bat: 2,
            status: None,
            offline: 0,
            charging: None,
            min: 0,
            max: 100,
        },
    },
    Model {
        name: "SteelSeries Arctis 9",
        pids: &[0x12c2, 0x12c4],
        usage: None,
        iface: 0,
        proto: Proto::Legacy {
            req: &[0x00, 0x20],
            bat: 3,
            status: Some(4),
            offline: 0xff,
            charging: Some(0x01),
            min: 0x64,
            max: 0x9a,
        },
    },
    Model {
        name: "SteelSeries Arctis Pro Wireless",
        pids: &[0x1290],
        usage: None,
        iface: 0,
        proto: Proto::ProWireless,
    },
];

pub fn model_for(pid: u16) -> Option<&'static Model> {
    MODELS.iter().find(|m| m.pids.contains(&pid))
}

/// The GameBuds' reply to `00 b0`: a status for left and right, then a level for
/// left and right. Only earbuds out of the case (status 0x03) give a real level.
pub fn parse_buds(d: &[u8]) -> Option<Buds> {
    let side = |status: u8, level: u8| (status == 0x03).then(|| Side { level: level.min(100), charging: false });
    (d.len() >= 7).then(|| Buds { left: side(d[3], d[5]), right: side(d[4], d[6]), case: None })
}

/// Parse the reply to the `00 b0` status query used by the Nova generation.
pub fn parse_nova_status(proto: Proto, pid: u16, d: &[u8]) -> Option<Status> {
    match proto {
        Proto::Nova7 => {
            if d.len() < 4 {
                return None;
            }
            if d[3] == 0x00 {
                return Some(Status::Offline);
            }
            let charging = d[3] == 0x01 || d[3] == 0x02;
            let level = if NOVA7_DISCRETE.contains(&pid) {
                map_range(d[2] as i32, 0, 4, 0, 100)
            } else {
                d[2] as i32
            };
            Some(Status::Online { level: clamp_pct(level), charging })
        }
        Proto::Nova5 => {
            if d.len() < 5 {
                return None;
            }
            if d[1] == 0x02 {
                return Some(Status::Offline);
            }
            Some(Status::Online { level: clamp_pct(d[3] as i32), charging: d[4] == 0x01 })
        }
        Proto::Nova7Plus => {
            if d.len() < 4 {
                return None;
            }
            if d[1] == 0x01 {
                return Some(Status::Offline);
            }
            let level = map_range(d[2] as i32, 0, 4, 0, 100);
            Some(Status::Online { level: clamp_pct(level), charging: d[3] == 0x01 })
        }
        Proto::GameBuds => parse_buds(d).map(|b| b.status()),
        _ => None,
    }
}

pub fn parse_legacy(proto: Proto, d: &[u8]) -> Option<Status> {
    let Proto::Legacy { bat, status, offline, charging, min, max, .. } = proto else {
        return None;
    };
    let mut is_charging = false;
    if let Some(si) = status {
        let s = *d.get(si)?;
        if s == offline {
            return Some(Status::Offline);
        }
        is_charging = charging == Some(s);
    }
    let raw = *d.get(bat)? as i32;
    Some(Status::Online { level: clamp_pct(map_range(raw, min, max, 0, 100)), charging: is_charging })
}

pub fn parse_nova_pro(d: &[u8]) -> Option<Status> {
    if d.len() < 16 {
        return None;
    }
    match d[15] {
        0x01 => Some(Status::Offline),
        s => Some(Status::Online {
            level: clamp_pct(map_range(d[6] as i32, 0, 8, 0, 100)),
            charging: s == 0x02,
        }),
    }
}

#[cfg(windows)]
pub use io::poll;

#[cfg(windows)]
mod io {
    use super::*;
    use crate::model::{Kind, Reading};
    use hidapi::{DeviceInfo, HidApi, HidDevice};

    const TIMEOUT_MS: i32 = 1500;

    pub fn poll(api: &HidApi, log: &mut Vec<String>) -> Vec<Reading> {
        let mut pids: Vec<u16> = api
            .device_list()
            .filter(|d| d.vendor_id() == VID)
            .map(|d| d.product_id())
            .collect();
        pids.sort_unstable();
        pids.dedup();

        let mut out = Vec::new();
        for pid in pids {
            let Some(model) = model_for(pid) else {
                continue;
            };
            let infos: Vec<&DeviceInfo> =
                api.device_list().filter(|d| d.vendor_id() == VID && d.product_id() == pid).collect();
            let name = infos
                .iter()
                .find_map(|d| d.product_string().map(str::trim).filter(|s| !s.is_empty()))
                .map(|s| if s.to_ascii_lowercase().starts_with("steelseries") { s.to_string() } else { format!("SteelSeries {s}") })
                .unwrap_or_else(|| model.name.to_string());

            let mut status = None;
            let mut buds = None;
            let mut errors = Vec::new();
            for info in candidates(&infos, model) {
                match info.open_device(api) {
                    Ok(dev) => match query(&dev, pid, model.proto, &mut buds) {
                        Ok(s) => {
                            status = Some(s);
                            break;
                        }
                        Err(e) => errors.push(format!("if{} {:04x}:{:04x}: {e}", info.interface_number(), info.usage_page(), info.usage())),
                    },
                    Err(e) => errors.push(format!("open if{}: {e}", info.interface_number())),
                }
            }
            if status.is_none() {
                log.push(format!("SteelSeries {pid:04x} ({name}): no battery reply ({})", errors.join("; ")));
            }
            out.push(Reading {
                key: format!("ss:{pid:04x}"),
                kind: if pid == 0x230a { Kind::Earbuds } else { Kind::Headset },
                name,
                status: status.unwrap_or(Status::Offline),
                source: "SteelSeries dongle",
                buds: buds.and_then(Buds::known),
                check: None,
            });
        }
        out
    }

    /// HID collections to try, best first (at most three).
    fn candidates<'a>(infos: &[&'a DeviceInfo], m: &Model) -> Vec<&'a DeviceInfo> {
        let mut out: Vec<&DeviceInfo> = Vec::new();
        if let Some((page, usage)) = m.usage {
            out.extend(infos.iter().filter(|d| d.usage_page() == page && d.usage() == usage));
        }
        for d in infos {
            if (m.iface == 0 || d.interface_number() == m.iface) && !out.iter().any(|o| o.path() == d.path()) {
                out.push(d);
            }
        }
        out.truncate(3);
        out
    }

    fn drain(dev: &HidDevice) {
        let mut buf = [0u8; 128];
        for _ in 0..16 {
            match dev.read_timeout(&mut buf, 0) {
                Ok(n) if n > 0 => continue,
                _ => break,
            }
        }
    }

    fn write(dev: &HidDevice, data: &[u8]) -> Result<(), String> {
        dev.write(data).map(|_| ()).map_err(|e| format!("write failed: {e}"))
    }

    fn read(dev: &HidDevice) -> Result<Vec<u8>, String> {
        let mut buf = vec![0u8; 128];
        let n = dev.read_timeout(&mut buf, TIMEOUT_MS).map_err(|e| format!("read failed: {e}"))?;
        if n == 0 {
            return Err("timed out".into());
        }
        buf.truncate(n);
        Ok(buf)
    }

    /// Read up to four reports, looking for the one that starts with `prefix`
    /// (dongles also send unsolicited volume/chat-mix reports). With `strict`,
    /// anything else is an error rather than a fallback.
    fn read_reply(dev: &HidDevice, prefix: &[u8], strict: bool) -> Result<Vec<u8>, String> {
        let first = read(dev)?;
        if first.starts_with(prefix) {
            return Ok(first);
        }
        for _ in 0..3 {
            match read(dev) {
                Ok(r) if r.starts_with(prefix) => return Ok(r),
                Ok(_) => continue,
                Err(_) => break,
            }
        }
        if strict {
            Err("no status reply".into())
        } else {
            Ok(first)
        }
    }

    fn padded(cmd: &[u8], len: usize) -> Vec<u8> {
        let mut v = vec![0u8; len];
        v[..cmd.len()].copy_from_slice(cmd);
        v
    }

    /// The level; for earbuds, `buds` gets each one's.
    fn query(dev: &HidDevice, pid: u16, proto: Proto, buds: &mut Option<Buds>) -> Result<Status, String> {
        drain(dev);
        let bad = || "unexpected reply".to_string();
        match proto {
            Proto::Legacy { req, .. } => {
                write(dev, req)?;
                parse_legacy(proto, &read(dev)?).ok_or_else(bad)
            }
            Proto::Nova7 | Proto::Nova5 | Proto::Nova7Plus | Proto::GameBuds => {
                write(dev, &[0x00, 0xb0])?;
                let reply = read_reply(dev, &[0xb0], true)?;
                if matches!(proto, Proto::GameBuds) {
                    *buds = parse_buds(&reply);
                }
                parse_nova_status(proto, pid, &reply).ok_or_else(bad)
            }
            Proto::NovaProWireless => {
                write(dev, &padded(&[0x06, 0xb0], 31))?;
                parse_nova_pro(&read_reply(dev, &[0x06, 0xb0], false)?).ok_or_else(bad)
            }
            Proto::ProWireless => {
                write(dev, &padded(&[0x41, 0xaa], 31))?;
                let s = read(dev)?;
                if s.first() == Some(&0x02) {
                    return Ok(Status::Offline);
                }
                write(dev, &padded(&[0x40, 0xaa], 31))?;
                let b = read(dev)?;
                let raw = *b.first().ok_or_else(bad)? as i32;
                Ok(Status::Online { level: clamp_pct(map_range(raw, 0, 4, 0, 100)), charging: false })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_pid_is_listed_once() {
        let mut all: Vec<u16> = MODELS.iter().flat_map(|m| m.pids.iter().copied()).collect();
        let n = all.len();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), n);
    }

    #[test]
    fn nova7_percentage_and_discrete() {
        // Gen 2 firmware: percentage in byte 2, status in byte 3.
        let d = [0xb0, 0x00, 73, 0x03];
        assert_eq!(parse_nova_status(Proto::Nova7, 0x227e, &d), Some(Status::Online { level: 73, charging: false }));
        // Original Nova 7: 0..4 steps, 0x01 = charging.
        let d = [0xb0, 0x00, 3, 0x01];
        assert_eq!(parse_nova_status(Proto::Nova7, 0x2202, &d), Some(Status::Online { level: 75, charging: true }));
        // Headset off.
        assert_eq!(parse_nova_status(Proto::Nova7, 0x2202, &[0xb0, 0, 0, 0]), Some(Status::Offline));
    }

    #[test]
    fn nova5_and_7plus() {
        assert_eq!(
            parse_nova_status(Proto::Nova5, 0x2232, &[0xb0, 0x08, 0, 55, 0x01]),
            Some(Status::Online { level: 55, charging: true })
        );
        assert_eq!(parse_nova_status(Proto::Nova5, 0x2232, &[0xb0, 0x02, 0, 55, 0]), Some(Status::Offline));
        assert_eq!(
            parse_nova_status(Proto::Nova7Plus, 0x220e, &[0xb0, 0x03, 4, 0]),
            Some(Status::Online { level: 100, charging: false })
        );
    }

    #[test]
    fn gamebuds_takes_lowest_active_bud() {
        let d = [0xb0, 0, 0, 0x03, 0x03, 80, 64];
        assert_eq!(parse_nova_status(Proto::GameBuds, 0x230a, &d), Some(Status::Online { level: 64, charging: false }));
        let docked = [0xb0, 0, 0, 0x02, 0x02, 0, 0];
        assert_eq!(parse_nova_status(Proto::GameBuds, 0x230a, &docked), Some(Status::Offline));
        assert_eq!(parse_buds(&docked).and_then(Buds::known), None);
        // Left and right each have their own; one in the case is away.
        let side = |level| Some(Side { level, charging: false });
        assert_eq!(parse_buds(&d), Some(Buds { left: side(80), right: side(64), case: None }));
        assert_eq!(parse_buds(&[0xb0, 0, 0, 0x02, 0x03, 0, 50]), Some(Buds { left: None, right: side(50), case: None }));
        assert_eq!(parse_buds(&[0xb0, 0, 0]), None);
    }

    #[test]
    fn legacy_models() {
        let a9 = model_for(0x12c2).unwrap().proto;
        assert_eq!(
            parse_legacy(a9, &[0x00, 0x20, 0, 0x9a, 0x01]),
            Some(Status::Online { level: 100, charging: true })
        );
        let a1 = model_for(0x12b3).unwrap().proto;
        assert_eq!(parse_legacy(a1, &[0x06, 0x12, 0x01, 0]), Some(Status::Offline));
        assert_eq!(parse_legacy(a1, &[0x06, 0x12, 0x03, 42]), Some(Status::Online { level: 42, charging: false }));
    }

    #[test]
    fn nova_pro() {
        let mut d = [0u8; 16];
        d[6] = 4;
        d[15] = 0x08;
        assert_eq!(parse_nova_pro(&d), Some(Status::Online { level: 50, charging: false }));
        d[15] = 0x01;
        assert_eq!(parse_nova_pro(&d), Some(Status::Offline));
    }
}
