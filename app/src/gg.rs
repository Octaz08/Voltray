//! SteelSeries GG, when it's open: the battery level GG itself shows. The tray
//! then follows GG, and double-checks it against the dongle (see `follow`).
//!
//! GG has no public API for this; its own window asks GG's local server, and so
//! does this (the same requests others use, e.g. github.com/ersinkoc/phonebox#1521):
//!
//! - the addresses are in `%PROGRAMDATA%\SteelSeries\SteelSeries Engine 3\coreProps.json`:
//!   `encryptedAddress` (the engine) and `ggEncryptedAddress` (GG), HTTPS with
//!   GG's own self-signed certificate;
//! - `GET https://<gg>/v1/loadouts/active` gives `activeLoadout.id`;
//! - `GET https://<engine>/v2/device/config/loadout?device=<name>&loadoutId=<id>`
//!   gives `loadoutConfiguration.statuses.batteryLevels`, which is what GG's
//!   window draws (`percent` and `charging` for a headset).
//!
//! Only GET requests, only to 127.0.0.1 (an address in the file that isn't
//! this PC is ignored, so the certificate check can be skipped safely), only
//! while GG answers. If a GG update changes any of this, the tray goes back to
//! the dongle and the device page says GG gave no number.

use crate::model::{Buds, Check, Reading, Side, Status};
use serde_json::Value;

pub const SOURCE: &str = "SteelSeries GG";
pub const DONGLE: &str = "SteelSeries dongle";

/// GG's name for a SteelSeries dongle, by USB product id (its device table
/// keys them as 0x1038_0000 | pid).
pub fn gg_name(pid: u16) -> Option<&'static str> {
    Some(match pid {
        0x2232 => "arctis_nova_5_tx",
        0x2253 => "arctis_nova_5x_tx",
        _ => return None,
    })
}

/// GG's level and charging for one dongle (keyed like its reading, "ss:2232"),
/// None when GG gave no number.
pub type GgLevel = (String, Option<Battery>);

/// What GG shows for one device.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Battery {
    pub level: u8,
    pub charging: bool,
    /// Earbuds: each one's.
    pub buds: Option<Buds>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Addrs {
    pub engine: String,
    pub gg: String,
}

/// "127.0.0.1:6327" back, for an address on this PC only.
pub fn loopback(addr: &str) -> Option<String> {
    let addr = addr.trim().trim_start_matches("https://").trim_start_matches("http://").trim_end_matches('/');
    let (host, port) = addr.rsplit_once(':')?;
    let port: u16 = port.parse().ok().filter(|p| *p > 0)?;
    matches!(host, "127.0.0.1" | "localhost").then(|| format!("127.0.0.1:{port}"))
}

/// The two addresses from coreProps.json.
pub fn parse_core_props(text: &str) -> Option<Addrs> {
    let v: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    Some(Addrs {
        engine: loopback(v.get("encryptedAddress")?.as_str()?)?,
        gg: loopback(v.get("ggEncryptedAddress")?.as_str()?)?,
    })
}

/// `activeLoadout.id` (a string or a number).
pub fn parse_loadout_id(v: &Value) -> Option<String> {
    let id = &v["activeLoadout"]["id"];
    let id = id.as_str().map(str::to_string).or_else(|| id.as_i64().map(|n| n.to_string()))?;
    (!id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')).then_some(id)
}

/// The level and charging GG shows, from a device's loadout configuration;
/// None when GG doesn't know it (headset off, or a shape this doesn't read).
pub fn parse_battery(v: &Value) -> Option<Battery> {
    let b = if v["loadoutConfiguration"].is_object() { &v["loadoutConfiguration"] } else { v };
    let b = &b["statuses"]["batteryLevels"];
    let pct = |x: &Value| x.as_f64().filter(|p| (0.0..=100.0).contains(p)).map(|p| p.round() as u8);
    let known = |k: &str| b[k].as_bool() != Some(false);
    if b.get("percent").is_some() {
        // One battery (headsets, mice): GG draws it only when statusKnown.
        return known("statusKnown").then(|| pct(&b["percent"])).flatten().map(|level| Battery {
            level,
            charging: b["charging"].as_bool().unwrap_or(false),
            buds: None,
        });
    }
    if b.get("leftPercent").is_some() || b.get("rightPercent").is_some() {
        let side = |name: &str| {
            let level = pct(&b[format!("{name}Percent")])?;
            (b[format!("{name}StatusKnown")].as_bool() == Some(true)).then(|| Side { level, charging: b[format!("{name}Charging")].as_bool().unwrap_or(false) })
        };
        let buds = Buds { left: side("left"), right: side("right"), case: None };
        return match buds.status() {
            Status::Online { level, charging } => Some(Battery { level, charging, buds: Some(buds) }),
            Status::Offline | Status::Silent => None,
        };
    }
    None
}

/// Follow GG: each dongle reading that GG has a number for shows GG's level
/// (source "SteelSeries GG") and keeps the dongle's as its check; one GG
/// gave nothing for keeps the dongle's level, checked against "no number".
/// `gg` is None when GG isn't open: the readings stay as they are.
/// Differences go to the log (the diagnostics report).
pub fn follow(dongle: Vec<Reading>, gg: Option<&[GgLevel]>, log: &mut Vec<String>) -> Vec<Reading> {
    let Some(gg) = gg else { return dongle };
    dongle
        .into_iter()
        .map(|mut r| {
            let theirs = gg.iter().find(|(k, _)| *k == r.key).and_then(|(_, l)| *l);
            let ours = match r.status {
                Status::Online { level, .. } => Some(level),
                Status::Offline | Status::Silent => None,
            };
            match theirs {
                Some(Battery { level, charging, buds }) => {
                    if let Some(o) = ours.filter(|o| *o != level) {
                        log.push(format!("{}: SteelSeries GG says {level}%, the dongle {o}% (showing GG's)", r.name));
                    }
                    r.check = Some(Check { from: DONGLE, level: ours });
                    r.status = Status::Online { level, charging };
                    r.buds = buds;
                    r.source = SOURCE;
                }
                None => r.check = Some(Check { from: SOURCE, level: None }),
            }
            r
        })
        .collect()
}

#[cfg(windows)]
pub use io::poll;

#[cfg(windows)]
mod io {
    use super::*;
    use std::time::Duration;

    fn agent() -> ureq::Agent {
        use ureq::tls::{TlsConfig, TlsProvider};
        ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_millis(1500)))
            .http_status_as_error(false)
            .proxy(None)
            // GG answers itself: a redirect could lead off this PC, and nothing
            // checks the certificate there.
            .max_redirects(0)
            .max_redirects_will_error(false)
            // GG's certificate is its own; the address is always 127.0.0.1 (see `loopback`).
            .tls_config(TlsConfig::builder().provider(TlsProvider::NativeTls).disable_verification(true).build())
            .build()
            .into()
    }

    fn get(agent: &ureq::Agent, addr: &str, path: &str) -> Result<Value, String> {
        let mut res = agent.get(&format!("https://{addr}{path}")).call().map_err(|e| e.to_string())?;
        if res.status() != 200 {
            return Err(format!("HTTP {}", res.status().as_u16()));
        }
        res.body_mut().with_config().limit(1 << 20).read_json::<Value>().map_err(|e| e.to_string())
    }

    fn core_props() -> Option<Addrs> {
        let base = std::env::var_os("PROGRAMDATA").unwrap_or_else(|| "C:\\ProgramData".into());
        let path = std::path::Path::new(&base).join("SteelSeries").join("SteelSeries Engine 3").join("coreProps.json");
        parse_core_props(&std::fs::read_to_string(path).ok()?)
    }

    /// GG's level for each SteelSeries dongle in `pids` (keyed like the dongle's
    /// readings), or None when GG isn't open.
    pub fn poll(pids: &[u16], log: &mut Vec<String>) -> Option<Vec<GgLevel>> {
        let addrs = core_props()?;
        let agent = agent();
        let loadout = match get(&agent, &addrs.gg, "/v1/loadouts/active") {
            Ok(v) => parse_loadout_id(&v),
            // Not running (connection refused): nothing to compare with.
            Err(_) => return None,
        };
        let Some(loadout) = loadout else {
            log.push("SteelSeries GG: open, but no active loadout".into());
            return Some(pids.iter().map(|p| (format!("ss:{p:04x}"), None)).collect());
        };
        let mut out = Vec::new();
        for &pid in pids {
            let level = gg_name(pid).and_then(|name| {
                match get(&agent, &addrs.engine, &format!("/v2/device/config/loadout?device={name}&loadoutId={loadout}")) {
                    Ok(v) => parse_battery(&v),
                    Err(e) => {
                        log.push(format!("SteelSeries GG {pid:04x}: {e}"));
                        None
                    }
                }
            });
            out.push((format!("ss:{pid:04x}"), level));
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Kind;
    use serde_json::json;

    #[test]
    fn only_this_pc() {
        assert_eq!(loopback("127.0.0.1:6327"), Some("127.0.0.1:6327".into()));
        assert_eq!(loopback("localhost:51248"), Some("127.0.0.1:51248".into()));
        assert_eq!(loopback("https://127.0.0.1:6327/"), Some("127.0.0.1:6327".into()));
        assert_eq!(loopback("192.168.1.20:6327"), None);
        assert_eq!(loopback("example.com:443"), None);
        assert_eq!(loopback("127.0.0.1"), None);
        assert_eq!(loopback("127.0.0.1:0"), None);
        let props = r#"{"address":"127.0.0.1:51248","encryptedAddress":"127.0.0.1:51249","ggEncryptedAddress":"127.0.0.1:6327"}"#;
        assert_eq!(parse_core_props(props), Some(Addrs { engine: "127.0.0.1:51249".into(), gg: "127.0.0.1:6327".into() }));
        assert_eq!(parse_core_props(&props.replace("127.0.0.1:6327", "10.0.0.5:6327")), None);
    }

    #[test]
    fn loadout_ids() {
        assert_eq!(parse_loadout_id(&json!({"activeLoadout": {"id": "0196f9a2-b3c1"}})), Some("0196f9a2-b3c1".into()));
        assert_eq!(parse_loadout_id(&json!({"activeLoadout": {"id": 12}})), Some("12".into()));
        assert_eq!(parse_loadout_id(&json!({"activeLoadout": {"id": "a&b=c"}})), None);
        assert_eq!(parse_loadout_id(&json!({})), None);
    }

    #[test]
    fn battery_levels() {
        let one = |known: bool, pct: f64, charging: bool| {
            json!({"loadoutConfiguration": {"statuses": {"batteryLevels": {"type": "single", "statusKnown": known, "percent": pct, "charging": charging}}}})
        };
        let is = |level, charging| Some(Battery { level, charging, buds: None });
        assert_eq!(parse_battery(&one(true, 68.0, false)), is(68, false));
        assert_eq!(parse_battery(&one(true, 100.0, true)), is(100, true));
        assert_eq!(parse_battery(&one(false, 0.0, false)), None);
        assert_eq!(parse_battery(&one(true, 140.0, false)), None);
        let buds = json!({"statuses": {"batteryLevels": {"leftStatusKnown": true, "leftPercent": 80, "rightStatusKnown": true, "rightPercent": 64}}});
        // Each one's level, and the lower for both.
        let side = |level, charging| Some(Side { level, charging });
        let both = Buds { left: side(80, false), right: side(64, false), case: None };
        assert_eq!(parse_battery(&buds), Some(Battery { level: 64, charging: false, buds: Some(both) }));
        let one = json!({"statuses": {"batteryLevels": {"leftStatusKnown": true, "leftPercent": 90, "leftCharging": true, "rightStatusKnown": false, "rightPercent": 0}}});
        let left = Buds { left: side(90, true), right: None, case: None };
        assert_eq!(parse_battery(&one), Some(Battery { level: 90, charging: true, buds: Some(left) }));
        let docked = json!({"statuses": {"batteryLevels": {"leftStatusKnown": false, "leftPercent": 0, "rightStatusKnown": false, "rightPercent": 0}}});
        assert_eq!(parse_battery(&docked), None);
        assert_eq!(parse_battery(&json!({"loadoutConfiguration": {}})), None);
    }

    fn reading(level: Option<u8>) -> Reading {
        Reading {
            key: "ss:2232".into(),
            kind: Kind::Headset,
            name: "SteelSeries Arctis Nova 5".into(),
            status: level.map_or(Status::Offline, |level| Status::Online { level, charging: false }),
            source: DONGLE,
            buds: None,
            check: None,
        }
    }

    #[test]
    fn follows_gg_and_keeps_the_dongle_as_check() {
        let mut log = Vec::new();
        // GG closed: nothing changes.
        let r = follow(vec![reading(Some(68))], None, &mut log);
        assert_eq!((r[0].source, r[0].check), (DONGLE, None));
        // Both say 68%.
        let gg = [("ss:2232".to_string(), Some(Battery { level: 68, charging: false, buds: None }))];
        let r = follow(vec![reading(Some(68))], Some(&gg), &mut log);
        assert_eq!(r[0].source, SOURCE);
        assert_eq!(r[0].status, Status::Online { level: 68, charging: false });
        assert_eq!(r[0].check, Some(Check { from: DONGLE, level: Some(68) }));
        assert!(log.is_empty());
        // They differ: GG's is shown, the difference is noted.
        let r = follow(vec![reading(Some(66))], Some(&gg), &mut log);
        assert_eq!(r[0].status, Status::Online { level: 68, charging: false });
        assert_eq!(r[0].check, Some(Check { from: DONGLE, level: Some(66) }));
        assert_eq!(log, ["SteelSeries Arctis Nova 5: SteelSeries GG says 68%, the dongle 66% (showing GG's)"]);
        // GG open but gave no number: the dongle's stays.
        let none = [("ss:2232".to_string(), None)];
        let r = follow(vec![reading(Some(66))], Some(&none), &mut log);
        assert_eq!((r[0].source, r[0].status), (DONGLE, Status::Online { level: 66, charging: false }));
        assert_eq!(r[0].check, Some(Check { from: SOURCE, level: None }));
    }

    #[test]
    fn names_for_known_dongles() {
        assert_eq!(gg_name(0x2232), Some("arctis_nova_5_tx"));
        assert_eq!(gg_name(0x1234), None);
    }
}
