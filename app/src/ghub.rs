//! Logitech G HUB, when it's running. Its background agent serves the G HUB
//! window through a local websocket (ws://localhost:9010); asking it for the
//! battery gives exactly the percentage G HUB displays. Logitech mice that only
//! report a voltage (like the G Pro Wireless) are estimated differently by
//! G HUB than by any generic curve, so this is the source to trust when present.
//!
//! The messages follow what LGSTrayBattery (github.com/andyvorld/LGSTrayBattery)
//! uses: GET /devices/list, then GET /battery/<id>/state for each device.

use crate::model::{clamp_pct, Kind, Reading, Status};
use crate::tried::short;
use serde_json::{json, Value};
use std::net::{SocketAddr, TcpStream};
use std::time::{Duration, Instant};
use tungstenite::client::IntoClientRequest;
use tungstenite::http::HeaderValue;
use tungstenite::{Message, WebSocket};

pub const ADDR: &str = "127.0.0.1:9010";
/// Far more than anyone has.
const MAX_DEVICES: usize = 16;

#[derive(Debug, PartialEq)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub kind: Kind,
}

pub fn kind_from_type(t: &str) -> Kind {
    let t = t.to_ascii_lowercase();
    if t.contains("mouse") {
        Kind::Mouse
    } else if t.contains("keyboard") {
        Kind::Keyboard
    } else if t.contains("headset") || t.contains("headphone") || t.contains("audio") {
        Kind::Headset
    } else if t.contains("gamepad") || t.contains("controller") || t.contains("wheel") || t.contains("joystick") {
        Kind::Controller
    } else {
        Kind::Other
    }
}

fn display_name(n: &str) -> String {
    let n = n.trim();
    if n.to_ascii_lowercase().starts_with("logitech") {
        n.to_string()
    } else {
        format!("Logitech {n}")
    }
}

/// Devices that have a battery, from a `/devices/list` reply.
pub fn parse_device_list(v: &Value) -> Vec<Device> {
    let Some(list) = v["payload"]["deviceInfos"].as_array() else { return Vec::new() };
    list.iter()
        .filter(|d| d["capabilities"]["hasBatteryStatus"].as_bool().unwrap_or(false))
        .filter_map(|d| {
            let id = d["id"].as_str()?.to_string();
            let name = d["extendedDisplayName"]
                .as_str()
                .or_else(|| d["displayName"].as_str())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("device");
            Some(Device { id, name: display_name(name), kind: kind_from_type(d["deviceType"].as_str().unwrap_or("")) })
        })
        // Each one gets an icon: a program posing as G HUB can't fill the taskbar.
        .take(MAX_DEVICES)
        .collect()
}

/// A `/battery/<id>/state` reply. Anything but a successful reply with a
/// percentage means the device isn't connected.
pub fn parse_battery(v: &Value) -> Status {
    let ok = v["result"]["code"].as_str().is_none_or(|c| c == "SUCCESS");
    match (ok, v["payload"]["percentage"].as_f64()) {
        (true, Some(p)) => Status::Online {
            level: clamp_pct(p.round() as i32),
            charging: v["payload"]["charging"].as_bool().unwrap_or(false),
        },
        _ => Status::Offline,
    }
}

/// Is this device, read from its receiver, one that G HUB doesn't have? It
/// names some differently, so a gaming mouse is its own as soon as it has a
/// mouse. One on an `office` receiver isn't, unless the names agree.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn lacks(ghub: &[Reading], name: &str, kind: Kind, office: bool) -> bool {
    let named = ghub.iter().any(|g| short(&g.name) == short(name));
    !named && (office || !ghub.iter().any(|g| g.kind == kind))
}

/// Double-check G HUB's readings against the receiver's own (`logitech::poll`
/// while G HUB runs: mice that only report a voltage, through the curve learned
/// from G HUB). Matched by key, or by kind when there's one of that kind on each
/// side. G HUB's level stays the one shown; a difference goes to the log.
pub fn check(ghub: Vec<Reading>, receiver: &[Reading], log: &mut Vec<String>) -> Vec<Reading> {
    let level = |s: Status| match s {
        Status::Online { level, .. } => Some(level),
        Status::Offline | Status::Silent => None,
    };
    let kinds = |k: Kind| (ghub.iter().filter(|g| g.kind == k).count(), receiver.iter().filter(|o| o.kind == k).count());
    let found: Vec<Option<&Reading>> = ghub
        .iter()
        .map(|g| receiver.iter().find(|o| o.key == g.key).or_else(|| (kinds(g.kind) == (1, 1)).then(|| receiver.iter().find(|o| o.kind == g.kind)).flatten()))
        .collect();
    ghub.iter()
        .zip(found)
        .map(|(g, o)| {
            let mut g = g.clone();
            if let (Some(shown), Some(o)) = (level(g.status), o) {
                let theirs = level(o.status);
                if let Some(t) = theirs.filter(|t| *t != shown) {
                    log.push(format!("{}: G HUB says {shown}%, the receiver {t}%", g.name));
                }
                g.check = Some(crate::model::Check { from: o.source, level: theirs });
            }
            g
        })
        .collect()
}

/// Ask `path` and wait for the reply to it (the agent may push other messages).
fn request(ws: &mut WebSocket<TcpStream>, path: &str, deadline: Instant) -> Option<Value> {
    ws.send(Message::text(json!({ "msgId": "", "verb": "GET", "path": path }).to_string())).ok()?;
    while Instant::now() < deadline {
        match ws.read() {
            Ok(Message::Text(t)) => {
                if let Ok(v) = serde_json::from_str::<Value>(t.as_str()) {
                    if v["path"].as_str() == Some(path) {
                        return Some(v);
                    }
                }
            }
            Ok(_) => {}
            Err(_) => return None, // read timeout or connection closed
        }
    }
    None
}

/// Battery readings from G HUB, or None when G HUB isn't running/answering.
pub fn poll(log: &mut Vec<String>) -> Option<Vec<Reading>> {
    poll_at(ADDR, log)
}

pub fn poll_at(addr: &str, log: &mut Vec<String>) -> Option<Vec<Reading>> {
    let sock: SocketAddr = addr.parse().ok()?;
    // Refused immediately when G HUB isn't running.
    let stream = TcpStream::connect_timeout(&sock, Duration::from_millis(300)).ok()?;
    stream.set_read_timeout(Some(Duration::from_millis(1500))).ok()?;
    stream.set_write_timeout(Some(Duration::from_millis(1500))).ok()?;

    let mut req = format!("ws://localhost:{}", sock.port()).into_client_request().ok()?;
    req.headers_mut().insert("Origin", HeaderValue::from_static("file://"));
    req.headers_mut().insert("Sec-WebSocket-Protocol", HeaderValue::from_static("json"));
    // G HUB's answers are a few kilobytes; anything far bigger isn't G HUB.
    let config = tungstenite::protocol::WebSocketConfig::default().max_message_size(Some(1 << 20)).max_frame_size(Some(1 << 20));
    let mut ws = match tungstenite::client::client_with_config(req, stream, Some(config)) {
        Ok((ws, _)) => ws,
        Err(e) => {
            log.push(format!("G HUB: connection refused by the agent ({e})"));
            return None;
        }
    };

    let deadline = Instant::now() + Duration::from_secs(5);
    let Some(list) = request(&mut ws, "/devices/list", deadline) else {
        log.push("G HUB: no device list (still starting?)".into());
        return None;
    };
    let mut out = Vec::new();
    for d in parse_device_list(&list) {
        let status = request(&mut ws, &format!("/battery/{}/state", d.id), deadline)
            .map_or(Status::Offline, |v| parse_battery(&v));
        out.push(Reading {
            key: format!("lg:{}", d.name.to_lowercase()),
            kind: d.kind,
            name: d.name,
            status,
            source: "Logitech G HUB",
            buds: None,
            check: None,
        });
    }
    let _ = ws.close(None);
    let _ = ws.flush();
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(key: &str, kind: Kind, level: Option<u8>, source: &'static str) -> Reading {
        let status = level.map_or(Status::Offline, |level| Status::Online { level, charging: false });
        Reading { key: key.into(), kind, name: key.into(), status, source, buds: None, check: None }
    }

    #[test]
    fn devices_g_hub_does_not_have() {
        let mouse = [r("Logitech PRO WIRELESS", Kind::Mouse, Some(76), "Logitech G HUB")];
        // An MX keyboard and an MX mouse on their own receiver.
        assert!(lacks(&mouse, "Logitech MX Keys", Kind::Keyboard, true));
        assert!(lacks(&mouse, "Logitech MX Master 3S", Kind::Mouse, true));
        // The same mouse, under another name or on its cable, isn't shown twice.
        assert!(!lacks(&mouse, "Logitech G Pro Wireless Gaming Mouse", Kind::Mouse, true));
        assert!(!lacks(&mouse, "Logitech PRO X", Kind::Mouse, false));
        // A gaming keyboard G HUB doesn't list.
        assert!(lacks(&mouse, "Logitech G915", Kind::Keyboard, false));
    }

    #[test]
    fn checked_against_the_receiver() {
        let mut log = Vec::new();
        let ghub = vec![r("lg:pro wireless mouse", Kind::Mouse, Some(76), "Logitech G HUB"), r("lg:g915", Kind::Keyboard, Some(50), "Logitech G HUB")];
        // The receiver names the mouse differently: matched as the only mouse.
        let receiver = [r("lg:pro", Kind::Mouse, Some(76), "Logitech receiver")];
        let out = check(ghub.clone(), &receiver, &mut log);
        assert_eq!(out[0].check, Some(crate::model::Check { from: "Logitech receiver", level: Some(76) }));
        assert_eq!(out[1].check, None);
        assert!(log.is_empty());
        let receiver = [r("lg:pro", Kind::Mouse, Some(73), "Logitech receiver")];
        let out = check(ghub, &receiver, &mut log);
        assert_eq!(out[0].status, Status::Online { level: 76, charging: false });
        assert_eq!(log, ["lg:pro wireless mouse: G HUB says 76%, the receiver 73%"]);
    }
    use std::net::TcpListener;
    use tungstenite::handshake::server::{Request, Response};

    fn device_list() -> Value {
        json!({
            "msgId": "", "verb": "GET", "path": "/devices/list",
            "result": { "code": "SUCCESS" },
            "payload": { "deviceInfos": [
                { "id": "dev00000001", "extendedDisplayName": "PRO WIRELESS", "deviceType": "MOUSE",
                  "capabilities": { "hasBatteryStatus": true } },
                { "id": "dev00000002", "extendedDisplayName": "LIGHTSPEED Receiver", "deviceType": "RECEIVER",
                  "capabilities": { "hasBatteryStatus": false } },
                { "id": "dev00000003", "displayName": "G915", "deviceType": "KEYBOARD",
                  "capabilities": { "hasBatteryStatus": true } }
            ]}
        })
    }

    #[test]
    fn parses_device_list_and_battery() {
        let devices = parse_device_list(&device_list());
        assert_eq!(devices.len(), 2);
        assert_eq!(devices[0], Device { id: "dev00000001".into(), name: "Logitech PRO WIRELESS".into(), kind: Kind::Mouse });
        assert_eq!(devices[1].kind, Kind::Keyboard);

        let ok = json!({ "result": { "code": "SUCCESS" }, "payload": { "percentage": 39, "charging": false } });
        assert_eq!(parse_battery(&ok), Status::Online { level: 39, charging: false });
        let off = json!({ "result": { "code": "NO_SUCH_PATH" } });
        assert_eq!(parse_battery(&off), Status::Offline);
    }

    /// A stand-in for the G HUB agent: checks the handshake headers the real
    /// one expects and answers like it.
    #[test]
    fn talks_to_a_fake_ghub() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        let server = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut ws = tungstenite::accept_hdr(stream, |req: &Request, mut resp: Response| {
                assert_eq!(req.headers()["Origin"], "file://");
                assert_eq!(req.headers()["Sec-WebSocket-Protocol"], "json");
                resp.headers_mut().insert("Sec-WebSocket-Protocol", HeaderValue::from_static("json"));
                Ok(resp)
            })
            .unwrap();
            // An unrelated push first, like the agent does.
            ws.send(Message::text(json!({ "path": "/updates/state" }).to_string())).unwrap();
            loop {
                let Ok(Message::Text(t)) = ws.read() else { break };
                let v: Value = serde_json::from_str(t.as_str()).unwrap();
                let reply = match v["path"].as_str().unwrap() {
                    "/devices/list" => device_list(),
                    "/battery/dev00000001/state" => json!({
                        "path": "/battery/dev00000001/state", "result": { "code": "SUCCESS" },
                        "payload": { "deviceId": "dev00000001", "percentage": 39, "charging": false }
                    }),
                    p => json!({ "path": p, "result": { "code": "NO_SUCH_PATH" } }),
                };
                ws.send(Message::text(reply.to_string())).unwrap();
            }
        });

        let mut log = Vec::new();
        let readings = poll_at(&addr, &mut log).expect("connected");
        server.join().unwrap();
        assert_eq!(readings.len(), 2);
        assert_eq!(readings[0].name, "Logitech PRO WIRELESS");
        assert_eq!(readings[0].kind, Kind::Mouse);
        assert_eq!(readings[0].status, Status::Online { level: 39, charging: false });
        assert_eq!(readings[1].status, Status::Offline); // the keyboard is off
    }

    #[test]
    fn no_ghub_means_none_quickly() {
        // Bind and drop to get a port nobody listens on.
        let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let t = Instant::now();
        assert!(poll_at(&format!("127.0.0.1:{port}"), &mut Vec::new()).is_none());
        assert!(t.elapsed() < Duration::from_secs(1));
    }
}
