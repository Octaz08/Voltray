//! "Add a device": the devices on this PC that Voltray can't read yet,
//! and learning one by listening to what it reports, then reading it that way.
//!
//! Only ever reads: nothing is sent to a device. Only vendor-defined HID
//! interfaces (usage page 0xFF00 and up) are opened, never the keyboard and
//! mouse ones Windows uses for keys and movement. What a scan catches is kept
//! as a few numbers per byte position, in memory, for that scan only.

use crate::catalog;
use crate::i18n::{tr, trf};
use crate::hub_model::{Candidate, Found};
use crate::model::{Kind, Reading, Status};
use crate::prefs::{kind_code, kind_from};
use crate::found::{self, HidInfo};
use serde_json::{json, Value};

/// How long a scan listens.
pub const SCAN_SECS: u32 = 30;
/// The source of a learned device's readings.
pub const SOURCE: &str = "Learned";
/// Where the learned devices are kept, under HKCU\Software\Voltray.
pub const RULES: &str = "Learned";

/// One byte position in one kind of report, over a scan.
#[derive(Clone, Debug, PartialEq)]
pub struct Pos {
    pub last: u8,
    pub min: u8,
    pub max: u8,
    /// How many times it changed from one report to the next.
    pub changes: u32,
    /// The different values seen, up to 5.
    pub seen: Vec<u8>,
}

/// One kind of report from one interface: same first byte (the report id) and length.
#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    pub iface: usize,
    pub id: u8,
    pub len: usize,
    pub count: u32,
    pub pos: Vec<Pos>,
}

/// Count one report in. The report itself isn't kept.
pub fn note(shapes: &mut Vec<Shape>, iface: usize, report: &[u8]) {
    if report.is_empty() || report.len() > 64 {
        return;
    }
    let id = report[0];
    let i = match shapes.iter().position(|s| s.iface == iface && s.id == id && s.len == report.len()) {
        Some(i) => i,
        None if shapes.len() < 32 => {
            let pos = report.iter().map(|&b| Pos { last: b, min: b, max: b, changes: 0, seen: vec![b] }).collect();
            shapes.push(Shape { iface, id, len: report.len(), count: 0, pos });
            shapes.len() - 1
        }
        None => return,
    };
    let s = &mut shapes[i];
    if s.count > 0 {
        for (p, &b) in s.pos.iter_mut().zip(report) {
            if b != p.last {
                p.changes += 1;
            }
            p.last = b;
            p.min = p.min.min(b);
            p.max = p.max.max(b);
            if p.seen.len() < 5 && !p.seen.contains(&b) {
                p.seen.push(b);
            }
        }
    }
    s.count = s.count.saturating_add(1);
}

/// A number that could be the battery level, and where it is.
#[derive(Clone, Debug, PartialEq)]
pub struct Pick {
    pub iface: usize,
    pub id: u8,
    pub len: usize,
    pub at: usize,
    pub value: u8,
    pub title: String,
    pub sub: String,
}

impl Pick {
    pub fn candidate(&self) -> Candidate {
        Candidate { value: self.value, title: self.title.clone(), sub: self.sub.clone() }
    }
}

/// The numbers that look most like a battery level: between 1 and 100, and
/// either changed a little (when the device woke up) or never changed. Ones
/// that change all the time (counters, movement) are left out. Best first, at most 4.
pub fn analyse(shapes: &[Shape]) -> Vec<Pick> {
    let mut found: Vec<(u8, u32, Pick)> = Vec::new();
    for s in shapes {
        let times = if s.count == 1 { tr("once").to_string() } else { trf("{} times", &[&s.count]) };
        // Byte 0 is the report id.
        for (at, p) in s.pos.iter().enumerate().skip(1) {
            if !(1..=100).contains(&p.last) || p.max > 100 || p.seen.len() > 4 {
                continue;
            }
            let (score, title, sub) = if p.changes == 0 {
                if p.last == 1 {
                    (1, tr("Always the same"), tr("Probably on or off").to_string())
                } else {
                    (2, tr("Always the same"), trf("Seen {}, never changed", &[&times]))
                }
            } else if p.changes <= 3 && p.min >= 1 {
                (3, tr("Changed when it woke up"), trf("Seen {}, between {} and {}", &[&times, &p.min, &p.max]))
            } else {
                continue;
            };
            let pick = Pick { iface: s.iface, id: s.id, len: s.len, at, value: p.last, title: title.to_string(), sub };
            found.push((score, s.count, pick));
        }
    }
    // Best kind first; then the rarer report (a level isn't sent often), then the earlier byte.
    found.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)).then(a.2.at.cmp(&b.2.at)));
    let mut out: Vec<Pick> = Vec::new();
    for (_, _, p) in found {
        // The same number twice in one report shows once.
        if !out.iter().any(|o| o.iface == p.iface && o.id == p.id && o.len == p.len && o.value == p.value) {
            out.push(p);
        }
        if out.len() == 4 {
            break;
        }
    }
    out
}

/// How to read a learned device: which interface, which report, which byte.
#[derive(Clone, Debug, PartialEq)]
pub struct Rule {
    pub vid: u16,
    pub pid: u16,
    pub page: u16,
    pub usage: u16,
    pub id: u8,
    pub len: u16,
    pub at: u16,
    pub name: String,
    pub kind: Kind,
}

impl Rule {
    pub fn key(&self) -> String {
        format!("learned:{:04x}:{:04x}", self.vid, self.pid)
    }

    /// The level in a report of the learned kind.
    pub fn level(&self, report: &[u8]) -> Option<u8> {
        if report.len() != self.len as usize || report.first() != Some(&self.id) {
            return None;
        }
        report.get(self.at as usize).copied().filter(|v| (1..=100).contains(v))
    }
}

pub fn encode(rules: &[Rule]) -> String {
    let list: Vec<Value> = rules
        .iter()
        .map(|r| {
            json!({
                "vid": r.vid, "pid": r.pid, "page": r.page, "usage": r.usage,
                "id": r.id, "len": r.len, "at": r.at,
                "name": r.name, "kind": kind_code(r.kind),
            })
        })
        .collect();
    Value::Array(list).to_string()
}

pub fn decode(text: &str) -> Vec<Rule> {
    let Ok(Value::Array(list)) = serde_json::from_str::<Value>(text) else { return Vec::new() };
    let num = |v: &Value, k: &str, max: u64| v.get(k).and_then(Value::as_u64).filter(|n| *n <= max);
    list.iter()
        .filter_map(|v| {
            let r = Rule {
                vid: num(v, "vid", 0xffff)? as u16,
                pid: num(v, "pid", 0xffff)? as u16,
                page: num(v, "page", 0xffff)? as u16,
                usage: num(v, "usage", 0xffff)? as u16,
                id: num(v, "id", 0xff)? as u8,
                len: num(v, "len", 64)? as u16,
                at: num(v, "at", 63)? as u16,
                name: v.get("name").and_then(Value::as_str)?.chars().take(64).collect(),
                kind: v.get("kind").and_then(Value::as_str).and_then(kind_from).unwrap_or(Kind::Other),
            };
            // Only vendor interfaces are ever read.
            (r.page >= 0xff00 && r.at > 0 && r.at < r.len).then_some(r)
        })
        .take(16)
        .collect()
}

/// Add a rule, replacing an older one for the same device.
pub fn upsert(rules: &mut Vec<Rule>, r: Rule) {
    rules.retain(|x| (x.vid, x.pid) != (r.vid, r.pid));
    rules.push(r);
}

/// A device learned in an earlier version that Voltray now reads by itself
/// (it has a reading in `others`) shows once, not twice.
pub fn still_needed(learned: &Reading, others: &[Reading]) -> bool {
    let ids = learned.key.strip_prefix("learned:").and_then(|rest| rest.split_once(':'));
    let model = ids.and_then(|(v, p)| catalog::model_for(u16::from_str_radix(v, 16).ok()?, u16::from_str_radix(p, 16).ok()?));
    model.is_none_or(|m| others.iter().all(|r| r.key != catalog::key_for(m)))
}

/// "hid:258a:0150" for a device that can be scanned.
pub fn scan_key(vid: u16, pid: u16) -> String {
    format!("hid:{vid:04x}:{pid:04x}")
}

pub fn parse_scan_key(key: &str) -> Option<(u16, u16)> {
    let rest = key.strip_prefix("hid:")?;
    let (v, p) = rest.split_once(':')?;
    Some((u16::from_str_radix(v, 16).ok()?, u16::from_str_radix(p, 16).ok()?))
}

/// A device already shown: (key, name, source, kind).
pub type Added = (String, String, String, Kind);

/// "Found on this PC": the devices already shown, then the gaming devices
/// Voltray can't read yet (from the same list as the diagnostics report).
pub fn found(added: &[Added], hid: &[HidInfo], rules: &[Rule]) -> Vec<Found> {
    let mut out: Vec<Found> = added
        .iter()
        .map(|(key, name, source, kind)| Found { key: key.clone(), name: name.clone(), sub: crate::hub_model::source_label(source), kind: *kind, added: true })
        .collect();
    let readings: Vec<Reading> = added
        .iter()
        .map(|(key, name, _, kind)| Reading { key: key.clone(), kind: *kind, name: name.clone(), status: Status::Offline, source: "", buds: None, check: None })
        .collect();
    for e in found::compat_entries(&readings, hid) {
        if e.status != "unsupported" || rules.iter().any(|r| (r.vid, r.pid) == (e.vid, e.pid)) {
            continue;
        }
        let key = scan_key(e.vid, e.pid);
        if out.iter().any(|f| f.key == key) {
            continue;
        }
        let vendor = found::vendor_name(e.vid).filter(|n| !n.contains('(')).unwrap_or(tr("USB receiver"));
        let kind = match e.kind {
            "headset" => Kind::Headset,
            "mouse" => Kind::Mouse,
            "keyboard" => Kind::Keyboard,
            "controller" => Kind::Controller,
            _ => Kind::Other,
        };
        let name = if e.product.is_empty() { trf("{} device", &[&vendor]) } else { e.product.clone() };
        out.push(Found { key, name, sub: trf("{} \u{b7} not known yet", &[&vendor]), kind, added: false });
    }
    out
}

#[cfg(windows)]
pub use win::*;

#[cfg(windows)]
mod win {
    use super::*;
    use crate::ask::{self, Pc};
    use crate::unread::{self, Unread};
    use crate::winutil::{get_text, set_text};
    use hidapi::{HidApi, HidDevice};
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

    /// Posted to the main window: the list is ready, or the scan moved on.
    pub const WM_SCAN: u32 = WM_APP + 7;

    /// "Found on this PC", what's connected without a level, and the facts for a report.
    type Looked = (Vec<Found>, Vec<Unread>, Pc);

    /// "Found on this PC", and what "My device isn't recognised" tells about it.
    static FOUND: Mutex<Option<Looked>> = Mutex::new(None);
    /// Levels heard by a scan, for devices just learned.
    static SEEDS: Mutex<Vec<(String, u8)>> = Mutex::new(Vec::new());

    /// A device was just learned at this level: show it until it says it again.
    pub fn seed(key: String, level: u8) {
        SEEDS.lock().unwrap_or_else(|e| e.into_inner()).push((key, level));
    }
    /// Bumped when the learned devices change, so the reader picks them up.
    static GENERATION: AtomicU32 = AtomicU32::new(0);

    pub fn load() -> Vec<Rule> {
        get_text(RULES).map(|t| decode(&t)).unwrap_or_default()
    }

    pub fn save(rules: &[Rule]) {
        set_text(RULES, &encode(rules));
        GENERATION.fetch_add(1, Ordering::Relaxed);
    }

    fn post(hwnd: usize) {
        unsafe { PostMessageW(hwnd as HWND, WM_SCAN, 0, 0) };
    }

    /// List "Found on this PC" on a thread; WM_SCAN says when it's ready.
    pub fn find(hwnd: usize, added: Vec<Added>) {
        std::thread::spawn(move || {
            let api = HidApi::new().ok();
            let hid = api.as_ref().map(crate::report::hid_list).unwrap_or_default();
            let rules = load();
            let list = found(&added, &hid, &rules);
            // What's connected without a level.
            let (mut bt, read) = crate::bluetooth::connected();
            for b in &mut bt {
                let Some(i) = b.ids else { continue };
                let same = api.iter().flat_map(|a| a.device_list()).filter(|d| (d.vendor_id(), d.product_id()) == (i.vid, i.pid) && crate::report::is_bluetooth(d));
                b.hid = same.map(|d| (d.usage_page(), d.usage())).collect();
            }
            let taken: Vec<(u16, u16)> = added.iter().filter_map(|a| ask::ids_for(&a.0, &hid)).collect();
            let mut unread = unread::bluetooth(&bt, &read, &added);
            unread.extend(unread::usb(&hid, &taken, &added, &rules));
            *FOUND.lock().unwrap_or_else(|e| e.into_inner()) = Some((list, unread, ask::pc(hid, bt)));
            post(hwnd);
        });
    }

    pub fn take_found() -> Option<Looked> {
        FOUND.lock().unwrap_or_else(|e| e.into_inner()).take()
    }

    /// What a scan has heard so far.
    #[derive(Default)]
    pub struct Heard {
        pub secs_left: u32,
        pub caught: u32,
        pub done: bool,
        /// How many interfaces could be opened.
        pub opened: usize,
        pub shapes: Vec<Shape>,
        /// Each interface's (usage page, usage).
        pub ifaces: Vec<(u16, u16)>,
    }

    /// A scan running on its own thread; stops when dropped.
    pub struct Listen {
        stop: Arc<AtomicBool>,
        heard: Arc<Mutex<Heard>>,
    }

    impl Listen {
        pub fn progress(&self) -> (u32, u32, bool) {
            let h = self.heard.lock().unwrap_or_else(|e| e.into_inner());
            (h.secs_left, h.caught, h.done)
        }

        /// Stop now (the thread finishes on its own).
        pub fn stop(&self) {
            self.stop.store(true, Ordering::Relaxed);
        }

        /// What was heard: the reports' shapes, each interface, how many were opened.
        pub fn take(&self) -> (Vec<Shape>, Vec<(u16, u16)>, usize) {
            let mut h = self.heard.lock().unwrap_or_else(|e| e.into_inner());
            (std::mem::take(&mut h.shapes), h.ifaces.clone(), h.opened)
        }
    }

    impl Drop for Listen {
        fn drop(&mut self) {
            self.stop();
        }
    }

    /// Listen to a device's vendor interfaces for SCAN_SECS, read-only.
    pub fn listen(hwnd: usize, vid: u16, pid: u16) -> Listen {
        let stop = Arc::new(AtomicBool::new(false));
        let heard = Arc::new(Mutex::new(Heard { secs_left: SCAN_SECS, ..Heard::default() }));
        let (s, h) = (stop.clone(), heard.clone());
        std::thread::spawn(move || {
            let lock = || h.lock().unwrap_or_else(|e| e.into_inner());
            let mut devices = Vec::new();
            let mut ifaces = Vec::new();
            if let Ok(api) = HidApi::new() {
                for info in api.device_list().filter(|d| d.vendor_id() == vid && d.product_id() == pid && d.usage_page() >= 0xff00) {
                    if let Ok(d) = info.open_device(&api) {
                        if d.set_blocking_mode(false).is_ok() {
                            devices.push(d);
                            ifaces.push((info.usage_page(), info.usage()));
                        }
                    }
                }
            }
            {
                let mut g = lock();
                g.opened = devices.len();
                g.ifaces = ifaces;
            }
            let start = Instant::now();
            let mut shapes: Vec<Shape> = Vec::new();
            let mut caught = 0u32;
            let mut shown = (SCAN_SECS, 0u32);
            let mut buf = [0u8; 65];
            while !devices.is_empty() && !s.load(Ordering::Relaxed) && start.elapsed() < Duration::from_secs(SCAN_SECS as u64) {
                let mut any = false;
                for (i, d) in devices.iter().enumerate() {
                    // A few reports per interface per pass, so a busy one can't starve the others.
                    for _ in 0..16 {
                        match d.read(&mut buf) {
                            Ok(n) if n > 0 => {
                                note(&mut shapes, i, &buf[..n]);
                                caught = caught.saturating_add(1);
                                any = true;
                            }
                            _ => break,
                        }
                    }
                }
                let left = SCAN_SECS.saturating_sub(start.elapsed().as_secs() as u32);
                if (left, caught) != shown {
                    shown = (left, caught);
                    let mut g = lock();
                    g.secs_left = left;
                    g.caught = caught;
                    drop(g);
                    post(hwnd);
                }
                if !any {
                    std::thread::sleep(Duration::from_millis(15));
                }
            }
            let mut g = lock();
            g.shapes = shapes;
            g.caught = caught;
            g.secs_left = 0;
            g.done = true;
            drop(g);
            post(hwnd);
        });
        Listen { stop, heard }
    }

    /// The last level each learned device reported, and when it last said anything.
    #[derive(Clone, Copy)]
    struct Last {
        level: Option<(u8, Instant)>,
        any: Instant,
    }

    struct Reader {
        path: String,
        stop: Arc<AtomicBool>,
        alive: Arc<AtomicBool>,
    }

    /// The learned devices' reader, kept by the polling thread.
    #[derive(Default)]
    pub struct Learned {
        generation: Option<u32>,
        rules: Vec<Rule>,
        readers: Vec<Reader>,
        last: Arc<Mutex<HashMap<String, Last>>>,
    }

    impl Drop for Learned {
        fn drop(&mut self) {
            for r in &self.readers {
                r.stop.store(true, Ordering::Relaxed);
            }
        }
    }

    /// Listen to one interface until it goes away (or the rules change).
    fn spawn_reader(rule: Rule, path: String, device: HidDevice, last: Arc<Mutex<HashMap<String, Last>>>) -> Reader {
        let stop = Arc::new(AtomicBool::new(false));
        let alive = Arc::new(AtomicBool::new(true));
        let (s, a) = (stop.clone(), alive.clone());
        std::thread::spawn(move || {
            {
                let d = device;
                let mut buf = [0u8; 65];
                let key = rule.key();
                while !s.load(Ordering::Relaxed) {
                    match d.read_timeout(&mut buf, 1000) {
                        Ok(0) => {}
                        Ok(n) => {
                            let now = Instant::now();
                            let mut m = last.lock().unwrap_or_else(|e| e.into_inner());
                            let e = m.entry(key.clone()).or_insert(Last { level: None, any: now });
                            e.any = now;
                            if let Some(l) = rule.level(&buf[..n]) {
                                e.level = Some((l, now));
                            }
                        }
                        Err(_) => break,
                    }
                }
            }
            a.store(false, Ordering::Relaxed);
        });
        Reader { path, stop, alive }
    }

    /// A reading for each learned device that's plugged in: its level while
    /// it's awake (it reported its level in the last 30 minutes, or said
    /// anything in the last 5), off otherwise.
    pub fn poll(api: &HidApi, st: &mut Learned, log: &mut Vec<String>) -> Vec<Reading> {
        let generation = GENERATION.load(Ordering::Relaxed);
        if st.generation != Some(generation) {
            st.generation = Some(generation);
            st.rules = load();
            for r in st.readers.drain(..) {
                r.stop.store(true, Ordering::Relaxed);
            }
        }
        st.readers.retain(|r| r.alive.load(Ordering::Relaxed));
        for (key, level) in SEEDS.lock().unwrap_or_else(|e| e.into_inner()).drain(..) {
            let now = Instant::now();
            st.last.lock().unwrap_or_else(|e| e.into_inner()).insert(key, Last { level: Some((level, now)), any: now });
        }
        let mut out = Vec::new();
        for rule in &st.rules {
            let infos: Vec<_> = api
                .device_list()
                .filter(|d| {
                    (d.vendor_id(), d.product_id(), d.usage_page(), d.usage()) == (rule.vid, rule.pid, rule.page, rule.usage)
                })
                .collect();
            if infos.is_empty() {
                continue;
            }
            for info in infos {
                let path = info.path().to_string_lossy().into_owned();
                if !st.readers.iter().any(|r| r.path == path) {
                    // Opened here, read on its own thread.
                    if let Ok(d) = info.open_device(api) {
                        st.readers.push(spawn_reader(rule.clone(), path, d, st.last.clone()));
                    }
                }
            }
            let last = st.last.lock().unwrap_or_else(|e| e.into_inner()).get(&rule.key()).copied();
            let awake = last.is_some_and(|l| {
                l.any.elapsed() < Duration::from_secs(300) || l.level.is_some_and(|(_, t)| t.elapsed() < Duration::from_secs(1800))
            });
            let status = match last.and_then(|l| l.level) {
                Some((level, _)) if awake => Status::Online { level, charging: false },
                _ => Status::Offline,
            };
            log.push(format!("Learned {:04x}:{:04x}: report {:02x}, byte {}", rule.vid, rule.pid, rule.id, rule.at));
            out.push(Reading { key: rule.key(), kind: rule.kind, name: rule.name.clone(), status, source: SOURCE, buds: None, check: None });
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shapes(reports: &[&[u8]]) -> Vec<Shape> {
        let mut s = Vec::new();
        for r in reports {
            note(&mut s, 0, r);
        }
        s
    }

    #[test]
    fn a_learned_device_the_table_reads_shows_once() {
        let reading = |key: &str| Reading {
            key: key.into(),
            kind: Kind::Mouse,
            name: "Mouse".into(),
            status: Status::Online { level: 60, charging: false },
            source: SOURCE,
            buds: None,
            check: None,
        };
        let table = catalog::key_for(catalog::model_for(0x36a7, 0xa880).unwrap());
        let learned = reading("learned:36a7:a880");
        assert!(still_needed(&learned, &[]), "the table's way hasn't worked");
        assert!(still_needed(&learned, &[reading("bt:a1b2c3d4e5f6")]));
        assert!(!still_needed(&learned, &[reading(&table)]));
        assert!(still_needed(&reading("learned:1234:5678"), &[reading(&table)]));
    }

    #[test]
    fn the_level_that_changed_on_waking_comes_first() {
        // Report 5: a counter at byte 1, the level at byte 3 (0x48 = 72 after
        // 70), a flag at byte 4 and a constant at byte 2.
        let s = shapes(&[&[5, 1, 19, 70, 1, 0], &[5, 2, 19, 70, 1, 0], &[5, 3, 19, 72, 1, 0], &[5, 4, 19, 72, 1, 0], &[5, 5, 19, 72, 1, 0]]);
        let picks = analyse(&s);
        assert_eq!(picks[0].at, 3);
        assert_eq!(picks[0].value, 72);
        assert_eq!(picks[0].title, "Changed when it woke up");
        assert_eq!(picks[0].sub, "Seen 5 times, between 70 and 72");
        assert_eq!(picks[1].at, 2);
        assert_eq!(picks[1].title, "Always the same");
        assert_eq!(picks[2].at, 4);
        assert_eq!(picks[2].sub, "Probably on or off");
        // The counter changed every time; the zero isn't a level.
        assert!(!picks.iter().any(|p| p.at == 1 || p.at == 5));
        assert_eq!(picks[0].candidate().value, 72);
    }

    #[test]
    fn keys_and_movement_are_left_out() {
        // A byte that takes many values (a key code, a position) is never offered.
        let reports: Vec<Vec<u8>> = (0..20u8).map(|i| vec![2, i * 3 + 1, 0]).collect();
        let refs: Vec<&[u8]> = reports.iter().map(|r| r.as_slice()).collect();
        assert!(analyse(&shapes(&refs)).is_empty());
        // Nothing caught, nothing offered.
        assert!(analyse(&[]).is_empty());
        // Over 100 isn't a level either.
        assert!(analyse(&shapes(&[&[1, 200, 150]])).is_empty());
    }

    #[test]
    fn rules_read_their_byte_and_survive_saving() {
        let r = Rule { vid: 0x258a, pid: 0x0150, page: 0xff02, usage: 1, id: 5, len: 6, at: 3, name: "Gaming KB".into(), kind: Kind::Keyboard };
        assert_eq!(r.level(&[5, 9, 19, 72, 1, 0]), Some(72));
        assert_eq!(r.level(&[6, 9, 19, 72, 1, 0]), None, "another report");
        assert_eq!(r.level(&[5, 9, 19, 72]), None, "another length");
        assert_eq!(r.level(&[5, 9, 19, 0, 1, 0]), None, "not a level");
        assert_eq!(r.key(), "learned:258a:0150");
        let mut rules = vec![r.clone()];
        upsert(&mut rules, Rule { at: 4, ..r.clone() });
        assert_eq!(rules.len(), 1);
        assert_eq!(decode(&encode(&rules)), rules);
        // Only vendor interfaces, and a byte inside the report.
        let bad = encode(&[Rule { page: 1, ..r.clone() }, Rule { at: 6, ..r }]);
        assert!(decode(&bad).is_empty());
        assert!(decode("not json").is_empty());
        assert_eq!(parse_scan_key(&scan_key(0x258a, 0x150)), Some((0x258a, 0x0150)));
        assert_eq!(parse_scan_key("ss:2232"), None);
    }

    #[test]
    fn found_lists_added_devices_then_unknown_ones() {
        let hid = |vid, pid, page, usage, product: &str| HidInfo { vid, pid, usage_page: page, usage, product: product.into() };
        let list = vec![
            hid(0x258a, 0x0150, 1, 6, "Gaming KB"),
            hid(0x258a, 0x0150, 0xff02, 1, "Gaming KB"),
            // An RGB controller: left out.
            hid(0x0b05, 0x1866, 0xff72, 1, "AURA LED Controller"),
            // Not a gaming brand: left out.
            hid(0x1234, 0x0001, 0xff00, 1, "Something"),
        ];
        let added = vec![("ss:2232".to_string(), "Arctis Nova 5".to_string(), "SteelSeries dongle".to_string(), Kind::Headset)];
        let f = found(&added, &list, &[]);
        assert_eq!(f.len(), 2);
        assert!(f[0].added);
        assert_eq!(f[1].key, "hid:258a:0150");
        assert_eq!(f[1].kind, Kind::Keyboard);
        assert_eq!(f[1].sub, "USB receiver \u{b7} not known yet");
        assert!(!f[1].added);
        // Once learned, it shows with the added devices instead.
        let r = Rule { vid: 0x258a, pid: 0x0150, page: 0xff02, usage: 1, id: 5, len: 6, at: 3, name: "Gaming KB".into(), kind: Kind::Keyboard };
        assert_eq!(found(&added, &list, &[r]).len(), 1);
    }
}
