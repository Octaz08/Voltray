//! "My device isn't recognised": what the page shows, and the text it puts
//! in a new GitHub issue. Plain logic with no Windows calls, so it's tested
//! on any OS. Voltray sends nothing: the browser opens GitHub's "New
//! issue" page already filled in, and the person presses Submit.
//!
//! Only facts about the device go in: never the user or PC name, a folder, a
//! Bluetooth name (its owner may have picked it) or the name given to it in
//! Voltray. The page shows the same lines the link holds.

use crate::found::{self, HidInfo};
use crate::hub_model::{Device, Found};
use crate::i18n::{pct, tr, trf};
use crate::model::Kind;
use crate::unread::{BtInfo, Unread, Why};
use crate::{catalog, logitech, playstation, razer, scan, scrub, steelseries};

/// "It's not in this list".
pub const NOT_LISTED: &str = "?";
const NEW_ISSUE: &str = "https://github.com/Octaz08/voltray/issues/new";
/// The issue template that gives the "new device" label (.github/ISSUE_TEMPLATE):
/// a `labels` parameter only works for people who can label issues.
const TEMPLATE: &str = "new-device.md";
/// "It works on mine", with its own label.
const WORKS_TEMPLATE: &str = "works.md";
/// Windows opens links up to 2083 characters.
pub const LINK_MAX: usize = 2000;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Problem {
    #[default]
    NotShown,
    Level,
    Charging,
    Other,
}

impl Problem {
    pub const ALL: [Problem; 4] = [Problem::NotShown, Problem::Level, Problem::Charging, Problem::Other];

    pub fn label(self) -> &'static str {
        match self {
            Problem::NotShown => tr("Not shown"),
            Problem::Level => tr("Wrong level"),
            Problem::Charging => tr("Charging not shown"),
            Problem::Other => tr("Something else"),
        }
    }

    /// In English, for the report: the line, and how the title starts.
    fn en(self) -> (&'static str, &'static str) {
        match self {
            Problem::NotShown => ("not shown", "Device not recognised"),
            Problem::Level => ("wrong level", "Wrong level"),
            Problem::Charging => ("charging not shown", "Charging not shown"),
            Problem::Other => ("something else", "Device problem"),
        }
    }
}

/// What the report needs to know about this PC, collected when the page opens.
#[derive(Clone, Debug, Default)]
pub struct Pc {
    pub hid: Vec<HidInfo>,
    /// The connected Bluetooth devices without a level.
    pub bt: Vec<BtInfo>,
    /// The brands' own apps that are running (names from `VENDOR_APPS`).
    pub apps: Vec<&'static str>,
    /// "Windows 11 24H2".
    pub windows: String,
    /// Removed from every line.
    pub user: String,
    pub pc: String,
}

/// The brands' own apps: vendor ids, name, how their programs' names start.
/// No other program is ever looked at.
pub const VENDOR_APPS: &[(&[u16], &str, &[&str])] = &[
    (&[steelseries::VID], "SteelSeries GG", &["steelseriesgg", "steelseriesengine"]),
    (&[logitech::VID], "Logitech G HUB", &["lghub"]),
    (&[razer::VID], "Razer Synapse", &["razer synapse", "razerappengine"]),
    (&[catalog::CORSAIR], "Corsair iCUE", &["icue"]),
    (&[catalog::HYPERX_HP, catalog::HYPERX_KINGSTON], "HyperX NGENUITY", &["ngenuity", "hyperx ngenuity"]),
    (&[catalog::ASUS], "ASUS Armoury Crate", &["armourycrate", "armoury crate"]),
];

/// The vendor app a running program belongs to.
pub fn vendor_app(exe: &str) -> Option<&'static str> {
    let exe = exe.to_lowercase();
    VENDOR_APPS.iter().find(|a| a.2.iter().any(|p| exe.starts_with(p))).map(|a| a.1)
}

/// This PC now. The running programs are only compared with `VENDOR_APPS`.
#[cfg(windows)]
pub fn pc(hid: Vec<HidInfo>, bt: Vec<BtInfo>) -> Pc {
    let mut apps: Vec<&'static str> = crate::winutil::running().iter().filter_map(|exe| vendor_app(exe)).collect();
    apps.sort_unstable();
    apps.dedup();
    let (user, pc) = crate::help::names();
    Pc { hid, bt, apps, windows: crate::winutil::windows_version(), user, pc }
}

/// What the person picked, and what a scan heard.
#[derive(Clone, Debug, PartialEq)]
pub struct State {
    pub target: Option<String>,
    pub problem: Problem,
    pub with_scan: bool,
    /// The device scanned (its key here) and what was heard, in a few lines.
    pub scan: Option<(String, Vec<String>)>,
    /// While a scan runs: seconds left, messages caught.
    pub listening: Option<(u32, u32)>,
    pub copied: bool,
}

impl Default for State {
    fn default() -> State {
        State { target: None, problem: Problem::NotShown, with_scan: true, scan: None, listening: None, copied: false }
    }
}

impl State {
    /// Pick a device; the likely problem goes with it.
    pub fn pick(&mut self, key: &str, devices: &[Device]) {
        if self.target.as_deref() != Some(key) {
            self.problem = if devices.iter().any(|d| d.key == key) { Problem::Level } else { Problem::NotShown };
            self.target = Some(key.to_string());
            self.copied = false;
        }
    }
}

/// A row of "Which device?".
#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    pub key: String,
    pub name: String,
    pub sub: String,
    pub kind: Kind,
    /// The level shown now, and whether it's charging.
    pub level: Option<(u8, bool)>,
}

/// The page, ready to draw.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct View {
    pub choices: Vec<Choice>,
    pub state: State,
    /// It has an interface Voltray may listen to.
    pub can_scan: bool,
    pub scanned: bool,
    /// "What GitHub will get": (what, value), in English like the issue.
    pub rows: Vec<(&'static str, String)>,
    pub title: String,
}

/// The page for what's on this PC now. `unread` is "Found on this PC".
pub fn view(state: &State, unread: &[Found], devices: &[Device], pc: &Pc) -> View {
    let mut choices: Vec<Choice> = unread
        .iter()
        .filter(|f| !f.added)
        .map(|f| Choice { key: f.key.clone(), name: f.name.clone(), sub: f.sub.clone(), kind: f.kind, level: None })
        .collect();
    choices.extend(devices.iter().map(|d| {
        let level = d.level.filter(|_| d.online).map(|l| (l, d.charging));
        let sub = match level {
            Some((l, _)) => trf("Read \u{b7} {} \u{b7} pick it if the level looks wrong", &[&pct(l)]),
            None => tr("Off or asleep \u{b7} pick it if something looks wrong").to_string(),
        };
        Choice { key: d.key.clone(), name: d.e.name.clone(), sub, kind: d.e.kind, level }
    }));
    let mut state = state.clone();
    if state.target.as_ref().is_some_and(|t| t != NOT_LISTED && !choices.iter().any(|c| &c.key == t)) {
        // Unplugged since.
        state.target = None;
    }
    let ids = state.target.as_deref().and_then(|k| ids_for(k, &pc.hid));
    let can_scan = ids.is_some_and(|(v, p)| pc.hid.iter().any(|h| (h.vid, h.pid) == (v, p) && h.usage_page >= 0xff00));
    let scanned = state.scan.as_ref().is_some_and(|(k, _)| Some(k) == state.target.as_ref());
    let (title, rows) = report(&state, unread, devices, pc);
    View { choices, state, can_scan, scanned, rows, title }
}

/// The USB ids of a device in the list, when it has some (Bluetooth ones don't).
pub fn ids_for(key: &str, hid: &[HidInfo]) -> Option<(u16, u16)> {
    let plugged = |ok: &dyn Fn(&HidInfo) -> bool| hid.iter().find(|h| ok(h)).map(|h| (h.vid, h.pid));
    let (what, rest) = key.split_once(':')?;
    match what {
        "hid" => scan::parse_scan_key(key),
        "learned" => scan::parse_scan_key(&format!("hid:{rest}")),
        "ss" => u16::from_str_radix(rest, 16).ok().map(|p| (steelseries::VID, p)),
        "rz" => plugged(&|h| h.vid == razer::VID && razer::model_for(h.pid).is_some_and(|m| razer::key_for(m) == key)),
        "cat" => plugged(&|h| catalog::models_for(h.vid, h.pid).any(|m| catalog::key_for(m) == key)),
        "ps" => plugged(&|h| h.vid == playstation::VID && playstation::model_for(h.pid).is_some()),
        // Behind a receiver, or a headset's own dongle.
        "lg" => {
            let lg = |h: &HidInfo| h.vid == logitech::VID && h.usage_page >= 0xff00;
            plugged(&|h| lg(h) && logitech::receiver_slots(h.pid).is_some()).or_else(|| plugged(&lg))
        }
        _ => None,
    }
}

/// Whose name may have been picked by its owner: Bluetooth and Xbox wireless.
/// A Bluetooth pad on its cable has the cable as its source, but keeps its name.
fn named_by_owner(key: &str, source: &str) -> bool {
    key.starts_with("bt:") || source.starts_with("Bluetooth") || source == crate::xbox::SOURCE_WIRELESS
}

/// Text for a public page: no names or paths, and nothing GitHub would turn
/// into a mention, a link, a tag or code.
fn clean(s: &str, pc: &Pc) -> String {
    let s = scrub::scrub(s, &[(&pc.pc, "<pc>"), (&pc.user, "<user>")]);
    let s: String = s
        .chars()
        .filter_map(|c| match c {
            '<' | '[' => Some('('),
            '>' | ']' => Some(')'),
            '@' | '#' | '`' | '*' | '|' | '\\' | '!' => None,
            c if c.is_control() => None,
            c => Some(c),
        })
        .collect();
    s.trim().chars().take(64).collect()
}

/// The issue's title and its lines.
fn report(state: &State, unread: &[Found], devices: &[Device], pc: &Pc) -> (String, Vec<(&'static str, String)>) {
    let Some(key) = state.target.as_deref() else { return (String::new(), Vec::new()) };
    let ids = ids_for(key, &pc.hid);
    let (problem, starts) = state.problem.en();
    let mut rows: Vec<(&'static str, String)> = Vec::new();
    let mut name = String::new();
    if key == NOT_LISTED {
        let mut listed: Vec<(u16, u16)> = devices.iter().filter_map(|d| ids_for(&d.key, &pc.hid)).collect();
        listed.extend(unread.iter().filter_map(|f| ids_for(&f.key, &pc.hid)));
        rows.push(("Device", "(not in Voltray's list: write its name here)".into()));
        rows.push(("Problem", problem.into()));
        let others = others(&listed, pc);
        rows.push(("USB devices", if others.is_empty() { "no other one that could have a battery".into() } else { others.join(", ") }));
    } else {
        let device = devices.iter().find(|d| d.key == key);
        let found = unread.iter().find(|f| f.key == key);
        let kind = device.map(|d| d.kind).or(found.map(|f| f.kind)).unwrap_or(Kind::Other).en().to_lowercase();
        name = match (device, found) {
            (Some(d), _) if named_by_owner(&d.key, &d.source) => format!("Bluetooth {kind}"),
            (Some(d), _) => clean(&d.model, pc),
            // The device's own name, not the page's "SteelSeries device" (it may be in French).
            (_, Some(_)) => {
                let own = ids.and_then(|(v, p)| {
                    let known = catalog::model_for(v, p).map(|m| m.name).or(razer::model_for(p).filter(|_| v == razer::VID).map(|m| m.name));
                    known.map(str::to_string).or_else(|| pc.hid.iter().find(|h| (h.vid, h.pid) == (v, p) && !h.product.trim().is_empty()).map(|h| h.product.clone()))
                });
                own.map(|n| clean(&n, pc)).filter(|n| !n.is_empty()).unwrap_or_else(|| format!("Unnamed {kind}"))
            }
            _ => String::new(),
        };
        rows.push(("Device", name.clone()));
        rows.push(("Kind", kind));
        rows.push(("Problem", problem.into()));
        if let Some((v, p)) = ids {
            // "Sinowealth-based (G-LAB, Glorious and others)": the first part says it.
            let brand = found::vendor_name(v).map(|b| format!(" ({})", b.split(" (").next().unwrap_or(b))).unwrap_or_default();
            rows.push(("IDs", format!("{v:04x}:{p:04x}{brand}")));
            let mut ifaces: Vec<(u16, u16)> = pc.hid.iter().filter(|h| (h.vid, h.pid) == (v, p)).map(|h| (h.usage_page, h.usage)).collect();
            ifaces.sort_unstable();
            ifaces.dedup();
            if !ifaces.is_empty() {
                rows.push(("Interfaces", ifaces.iter().take(12).map(|(a, b)| format!("{a:04x}:{b:04x}")).collect::<Vec<_>>().join(", ")));
            }
        }
        if let Some(d) = device {
            let shown = match d.level.filter(|_| d.online) {
                Some(l) if d.charging => format!("{l}%, charging"),
                Some(l) => format!("{l}%"),
                None => "off or asleep".into(),
            };
            rows.push(("Shown now", format!("{shown}, read through {}", clean(&d.source, pc))));
        }
        if let Some(app) = ids.and_then(|(v, _)| VENDOR_APPS.iter().find(|a| a.0.contains(&v))) {
            rows.push(("Vendor app", format!("{} {}", app.1, if pc.apps.contains(&app.1) { "running" } else { "not running" })));
        }
        if let Some((_, lines)) = state.scan.as_ref().filter(|(k, _)| state.with_scan && k == key) {
            rows.push(("Scan", lines.join("; ")));
        }
    }
    rows.push(("App", app(pc)));
    let title = match (name.is_empty(), ids) {
        (true, _) => format!("{starts}: (its name)"),
        (false, Some((v, p))) => format!("{starts}: {name} ({v:04x}:{p:04x})"),
        (false, None) => format!("{starts}: {name}"),
    };
    shorten(&title, &mut rows);
    (title, rows)
}

/// Too long for a link: the longest line gives way, on the page too.
fn shorten(title: &str, rows: &mut [(&'static str, String)]) {
    while link(title, rows).len() > LINK_MAX {
        let Some(r) = rows.iter_mut().max_by_key(|r| r.1.len()).filter(|r| r.1.chars().count() > 24) else { break };
        let keep = r.1.trim_end_matches('\u{2026}').chars().count() - 16;
        r.1 = r.1.chars().take(keep).collect::<String>() + "\u{2026}";
    }
}

/// "Help add this device": a connected device without a level, ready to draw.
#[derive(Clone, Debug, PartialEq)]
pub struct Help {
    pub device: Unread,
    /// Brand and model, as typed.
    pub typed: String,
    /// It has an interface Voltray may listen to.
    pub can_scan: bool,
    pub scanned: bool,
    pub with_scan: bool,
    pub listening: Option<(u32, u32)>,
    pub copied: bool,
    /// What gets posted, in English: (what, value).
    pub rows: Vec<(&'static str, String)>,
    pub title: String,
}

impl Help {
    /// GitHub's "New issue" page, filled in.
    pub fn link(&self) -> String {
        issue(TEMPLATE, &self.title, &body(&self.rows, "Help add it"))
    }

    /// The same lines, for Discord.
    pub fn plain(&self) -> String {
        lines(&self.title, &self.rows)
    }
}

/// The page and the text for one of them; None once it's gone. A Bluetooth
/// name and address are never in it: the owner types what the device is.
pub fn help(key: &str, typed: &str, state: &State, unread: &[Unread], pc: &Pc) -> Option<Help> {
    let device = unread.iter().find(|u| u.key == key)?.clone();
    let kind = device.kind.en().to_lowercase();
    let own = clean(typed, pc);
    let mut rows = vec![
        (
            "Device",
            match own.as_str() {
                "" => "(write its brand and model here)".into(),
                // The name filled in from USB, left as it was.
                o if !device.bluetooth() && o == clean(&device.name, pc) => format!("{own} (its USB name)"),
                _ => format!("{own} (typed by its owner)"),
            },
        ),
        ("Kind", kind.clone()),
    ];
    let mut number = String::new();
    let mut ids = ids_for(key, &pc.hid);
    let interfaces = |mut all: Vec<(u16, u16)>| {
        all.sort_unstable();
        all.dedup();
        all.iter().take(12).map(|(a, b)| format!("{a:04x}:{b:04x}")).collect::<Vec<_>>().join(", ")
    };
    let brand = |v: u16| found::vendor_name(v).map(|b| format!(" ({})", b.split(" (").next().unwrap_or(b))).unwrap_or_default();
    if let Some(b) = pc.bt.iter().find(|b| key == format!("bt:{}", b.addr)) {
        let radio = match (b.classic, b.low_energy) {
            (true, true) => "Classic and Low Energy",
            (false, true) => "Low Energy",
            _ => "Classic",
        };
        rows.push(("Connection", format!("Bluetooth {radio}, connected")));
        rows.push(("IDs", match b.ids {
            Some(i) if i.usb => {
                ids = Some((i.vid, i.pid));
                format!("{:04x}:{:04x}{}", i.vid, i.pid, brand(i.vid))
            }
            Some(i) => format!("{:04x}:{:04x} (Bluetooth's list of makers)", i.vid, i.pid),
            None => "none given".into(),
        }));
        number = b.ids.map(|i| format!(" ({:04x}:{:04x})", i.vid, i.pid)).unwrap_or_default();
        rows.push(("Windows' level", "none".into()));
        rows.push(("Battery service", if b.has_battery_service() { "yes" } else { "no" }.into()));
        rows.push(("Services", b.services_line()));
        if !b.hid.is_empty() {
            rows.push(("Interfaces", interfaces(b.hid.clone())));
        }
    } else if let Some((v, p)) = ids {
        rows.push(("Connection", "USB".into()));
        rows.push(("IDs", format!("{v:04x}:{p:04x}{}", brand(v))));
        number = format!(" ({v:04x}:{p:04x})");
        let same = || pc.hid.iter().filter(|h| (h.vid, h.pid) == (v, p));
        let name = same().map(|h| clean(&h.product, pc)).find(|n| !n.is_empty());
        rows.push(("USB name", name.unwrap_or_else(|| "none".into())));
        rows.push(("Interfaces", interfaces(same().map(|h| (h.usage_page, h.usage)).collect())));
        if device.why == Why::Silent {
            rows.push(("In Voltray", "known, but it doesn't answer".into()));
        }
    }
    if let Some(app) = ids.and_then(|(v, _)| VENDOR_APPS.iter().find(|a| a.0.contains(&v))) {
        rows.push(("Vendor app", format!("{} {}", app.1, if pc.apps.contains(&app.1) { "running" } else { "not running" })));
    }
    let scan = state.scan.as_ref().filter(|(k, _)| k == key);
    if let Some((_, heard)) = scan.filter(|_| state.with_scan) {
        rows.push(("Scan", heard.join("; ")));
    }
    rows.push(("App", app(pc)));
    let title = format!("New device: {}{number}", if own.is_empty() { format!("(brand and model of the {kind})") } else { own });
    shorten(&title, &mut rows);
    let can_scan = !device.bluetooth() && ids.is_some_and(|(v, p)| pc.hid.iter().any(|h| (h.vid, h.pid) == (v, p) && h.usage_page >= 0xff00));
    Some(Help { device, typed: typed.into(), can_scan, scanned: scan.is_some(), with_scan: state.with_scan, listening: state.listening, copied: state.copied, rows, title })
}

/// The USB devices that could be the one missing: they talk to an app of
/// their own and aren't in the list. No lights, no Bluetooth (`hid` has none).
fn others(listed: &[(u16, u16)], pc: &Pc) -> Vec<String> {
    let mut out: Vec<(u16, u16, String)> = Vec::new();
    for h in &pc.hid {
        let id = (h.vid, h.pid);
        let same = || pc.hid.iter().filter(|o| (o.vid, o.pid) == id);
        let talks = same().any(|o| o.usage_page >= 0xff00);
        let input = same().any(|o| found::input_or_audio(o.usage_page, o.usage));
        if listed.contains(&id) || out.iter().any(|o| (o.0, o.1) == id) || !talks || !input || found::is_lighting(&h.product) {
            continue;
        }
        let name = same().map(|o| clean(&o.product, pc)).find(|n| !n.is_empty()).unwrap_or_default();
        out.push((h.vid, h.pid, name));
    }
    out.iter().take(6).map(|(v, p, n)| format!("{v:04x}:{p:04x} {n}").trim_end().to_string()).collect()
}

/// Where a "Yes, this level is right" was taken.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shared {
    GitHub,
    /// Copied, to paste there.
    Discord,
}

/// After Yes to "Is this level right?": what's shared if they choose to, the
/// lines on the page and nothing else.
#[derive(Clone, Debug, PartialEq)]
pub struct Works {
    /// The device it's about.
    pub key: String,
    pub title: String,
    pub rows: Vec<(&'static str, String)>,
    pub shared: Option<Shared>,
}

impl Works {
    /// GitHub's "New issue" page, filled in.
    pub fn link(&self) -> String {
        issue(WORKS_TEMPLATE, &self.title, &body(&self.rows, "Is this level right?"))
    }

    /// The same lines, for Discord.
    pub fn plain(&self) -> String {
        lines(&self.title, &self.rows)
    }
}

/// The report for a level that's right.
pub fn works(d: &Device, pc: &Pc) -> Works {
    let model = if d.key.starts_with("ps:") || !named_by_owner(&d.key, &d.source) {
        clean(&d.model, pc)
    } else if d.buds.is_some() {
        "AirPods or Beats (write which ones here)".into()
    } else {
        format!("{} {}", if d.kind == Kind::Controller { "Xbox" } else { "Bluetooth" }, d.kind.en().to_lowercase())
    };
    let mut rows = vec![("Device", model.clone())];
    let ids = ids_for(&d.key, &pc.hid);
    if let Some((v, p)) = ids {
        let brand = found::vendor_name(v).map(|b| format!(" ({})", b.split(" (").next().unwrap_or(b))).unwrap_or_default();
        rows.push(("IDs", format!("{v:04x}:{p:04x}{brand}")));
    }
    let say = |level: u8, charging: bool| format!("{level}%{}", if charging { ", charging" } else { "" });
    let level = match d.buds {
        Some(b) => [("left", b.left), ("right", b.right), ("case", b.case)]
            .iter()
            .filter_map(|(side, s)| s.map(|s| format!("{side} {}", say(s.level, s.charging))))
            .collect::<Vec<_>>()
            .join("; "),
        None => d.level.map(|l| say(l, d.charging)).unwrap_or_default(),
    };
    rows.push(("Level", format!("{level}, looks right")));
    rows.push(("Read through", clean(&d.source, pc)));
    rows.push(("App", app(pc)));
    let id = ids.map(|(v, p)| format!(" ({v:04x}:{p:04x})")).unwrap_or_default();
    Works { key: d.key.clone(), title: format!("Works: {model}{id}"), rows, shared: None }
}

/// "Voltray 0.19.0, Windows 11 24H2".
fn app(pc: &Pc) -> String {
    let windows = if pc.windows.is_empty() { String::new() } else { format!(", {}", pc.windows) };
    format!("Voltray {}{windows}", env!("CARGO_PKG_VERSION"))
}

/// The text of the issue. `from` is what made it, as Voltray names it.
fn body(rows: &[(&'static str, String)], from: &str) -> String {
    let mut s = String::new();
    for (what, value) in rows {
        s += &format!("**{what}:** {value}\n");
    }
    s + &format!("\nMade by \"{from}\" in Voltray. Anything to add? Write it here.")
}

/// What "Copy" copies: the title and the lines, plain.
pub fn plain(v: &View) -> String {
    lines(&v.title, &v.rows)
}

fn lines(title: &str, rows: &[(&'static str, String)]) -> String {
    let mut s = format!("{title}\n\n");
    for (what, value) in rows {
        s += &format!("{what}: {value}\n");
    }
    s
}

/// GitHub's "New issue" page, filled in.
pub fn link(title: &str, rows: &[(&'static str, String)]) -> String {
    issue(TEMPLATE, title, &body(rows, "My device isn't recognised"))
}

fn issue(template: &str, title: &str, body: &str) -> String {
    format!("{NEW_ISSUE}?template={template}&title={}&body={}", encode(title), encode(body))
}

fn encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out += &format!("%{b:02X}"),
        }
    }
    out
}

/// What a scan heard, for the report: where the likely levels are and how
/// they moved. A few numbers, never the messages themselves.
pub fn scan_lines(shapes: &[scan::Shape], picks: &[scan::Pick], ifaces: &[(u16, u16)], opened: usize) -> Vec<String> {
    if opened == 0 {
        return vec!["Windows kept the device to its own app".into()];
    }
    let heard: u32 = shapes.iter().map(|s| s.count).sum();
    if heard == 0 {
        return vec!["the device said nothing while Voltray listened".into()];
    }
    let mut out = Vec::new();
    for p in picks.iter().take(3) {
        let Some(s) = shapes.iter().find(|s| (s.iface, s.id, s.len) == (p.iface, p.id, p.len)) else { continue };
        let Some(pos) = s.pos.get(p.at) else { continue };
        let at = ifaces.get(p.iface).map(|(a, b)| format!(" on {a:04x}:{b:04x}")).unwrap_or_default();
        let moved = match pos.seen.first() {
            Some(first) if pos.changes > 0 => format!("went from {first} to {}", pos.last),
            _ => format!("stayed at {}", pos.last),
        };
        out.push(format!("report {:02x}{at} ({} bytes): byte {} {moved}", s.id, s.len, p.at));
    }
    if out.is_empty() {
        out.push(format!("{heard} messages heard, no number looked like a level"));
    }
    out
}

/// A headset that isn't read yet, for previews: what a scan heard included.
#[cfg(any(windows, test))]
pub fn sample(devices: &[Device]) -> View {
    let hid = [(0x000c, 1), (0xffc5, 1), (0xff42, 1)]
        .map(|(usage_page, usage)| HidInfo { vid: catalog::CORSAIR, pid: 0x0aff, usage_page, usage, product: "Corsair HS75 XB Wireless".into() });
    let pc = Pc { hid: hid.to_vec(), windows: "Windows 11 24H2".into(), ..Pc::default() };
    let key = scan::scan_key(catalog::CORSAIR, 0x0aff);
    let found = Found { key: key.clone(), name: "Corsair HS75 XB Wireless".into(), sub: trf("{} \u{b7} not known yet", &[&"Corsair"]), kind: Kind::Headset, added: false };
    let heard = "report 01 on ffc5:0001 (64 bytes): byte 5 went from 70 to 72; report 02 on ffc5:0001 (64 bytes): byte 2 stayed at 3";
    let state = State { target: Some(key.clone()), scan: Some((key, vec![heard.into()])), ..State::default() };
    view(&state, &[found], devices, &pc)
}

/// Four connected devices without a level, one of each sort, for previews;
/// and "Help add this device" on the first.
#[cfg(any(windows, test))]
pub fn sample_unread() -> (Vec<Unread>, Help) {
    let bt = BtInfo {
        addr: "A1B2C3D4E5F6".into(),
        name: "Soundwave Air 2".into(),
        classic: true,
        ids: Some(crate::unread::Ids { vid: 0x1234, pid: 0x5678, usb: true }),
        services: ["110b", "111e", "1101", "9b26d8c0-a8ed-440b-95b0-c4714a518bcc"].map(String::from).to_vec(),
        ..BtInfo::default()
    };
    let unread: Vec<Unread> = [
        ("bt:A1B2C3D4E5F6", "Soundwave Air 2", Kind::Earbuds, Why::Unknown),
        ("hid:258a:0150", "Gaming KB", Kind::Keyboard, Why::Unsure),
        ("bt:A1B2C3D4E5F7", "Kitchen speaker", Kind::Speaker, Why::NoLevel),
        ("hid:1532:00c1", "Razer Viper V3 Pro", Kind::Mouse, Why::Silent),
    ]
    .map(|(key, name, kind, why)| Unread { key: key.into(), name: name.into(), kind, why, hidden: false })
    .to_vec();
    let hid = [(1, 6), (0xff00, 1)].map(|(usage_page, usage)| HidInfo { vid: 0x258a, pid: 0x0150, usage_page, usage, product: "Gaming KB".into() });
    let pc = Pc { hid: hid.to_vec(), bt: vec![bt], windows: "Windows 11 24H2".into(), ..Pc::default() };
    let help = help(&unread[0].key, "Soundwave Air 2", &State::default(), &unread, &pc).unwrap();
    (unread, help)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hub_model::tests::device;

    fn hid(vid: u16, pid: u16, page: u16, usage: u16, product: &str) -> HidInfo {
        HidInfo { vid, pid, usage_page: page, usage, product: product.into() }
    }

    fn pc() -> Pc {
        Pc {
            hid: vec![
                hid(0x1b1c, 0x0aff, 0xffc5, 1, "CORSAIR HS75 XB Wireless"),
                hid(0x1b1c, 0x0aff, 0x000c, 1, "CORSAIR HS75 XB Wireless"),
                hid(0x1b1c, 0x0aff, 0xff42, 1, "CORSAIR HS75 XB Wireless"),
                hid(0x1038, 0x2232, 0xff00, 1, "Arctis Nova 5"),
                hid(0x3554, 0xfa09, 0x0001, 2, "Camille's mouse 2.4G"),
                hid(0x3554, 0xfa09, 0xff02, 1, "Camille's mouse 2.4G"),
                hid(0x0b05, 0x19af, 0xff72, 0xa1, "AURA LED Controller"),
                hid(0x1234, 0x0001, 0x0001, 6, "Office keyboard"),
            ],
            bt: vec![crate::unread::tests::earbuds()],
            apps: vec!["SteelSeries GG"],
            windows: "Windows 11 24H2".into(),
            user: "Camille".into(),
            pc: "PC-CAMILLE".into(),
        }
    }

    fn unread() -> Vec<Found> {
        vec![Found { key: "hid:1b1c:0aff".into(), name: "CORSAIR HS75 XB Wireless".into(), sub: "Corsair".into(), kind: Kind::Headset, added: false }]
    }

    fn read() -> Vec<Device> {
        let mut h = device("ss:2232", Kind::Headset, "SteelSeries Arctis Nova 5", Some(61), true, true);
        h.source = "SteelSeries dongle".into();
        h.e.name = "Camille's headset".into();
        let mut c = device("bt:a1b2c3d4e5f6", Kind::Controller, "Manette de Camille", Some(40), true, false);
        c.source = "Bluetooth (Windows)".into();
        vec![h, c]
    }

    fn picked(key: &str) -> View {
        let mut s = State::default();
        s.pick(key, &read());
        view(&s, &unread(), &read(), &pc())
    }

    fn row<'a>(v: &'a View, what: &str) -> Option<&'a str> {
        v.rows.iter().find(|r| r.0 == what).map(|r| r.1.as_str())
    }

    #[test]
    fn a_device_that_isnt_read() {
        let v = picked("hid:1b1c:0aff");
        assert_eq!(v.choices.len(), 3);
        assert_eq!(v.title, "Device not recognised: CORSAIR HS75 XB Wireless (1b1c:0aff)");
        assert_eq!(row(&v, "IDs"), Some("1b1c:0aff (Corsair)"));
        assert_eq!(row(&v, "Interfaces"), Some("000c:0001, ff42:0001, ffc5:0001"));
        assert_eq!(row(&v, "Problem"), Some("not shown"));
        assert_eq!(row(&v, "Vendor app"), Some("Corsair iCUE not running"));
        assert_eq!(row(&v, "App"), Some(concat!("Voltray ", env!("CARGO_PKG_VERSION"), ", Windows 11 24H2")));
        assert!(v.can_scan && !v.scanned && row(&v, "Scan").is_none());
    }

    #[test]
    fn a_device_read_wrong() {
        let v = picked("ss:2232");
        assert_eq!(v.state.problem, Problem::Level);
        assert_eq!(v.title, "Wrong level: SteelSeries Arctis Nova 5 (1038:2232)");
        assert_eq!(row(&v, "Shown now"), Some("61%, charging, read through SteelSeries dongle"));
        assert_eq!(row(&v, "Vendor app"), Some("SteelSeries GG running"));
        // Nothing picked, or unplugged since: nothing to send.
        assert!(picked("ss:9999").rows.is_empty());
        assert!(view(&State::default(), &unread(), &read(), &pc()).rows.is_empty());
    }

    #[test]
    fn nothing_personal_goes_out() {
        for key in ["hid:1b1c:0aff", "ss:2232", "bt:a1b2c3d4e5f6", NOT_LISTED] {
            let v = picked(key);
            let all = format!("{} {} {}", v.title, body(&v.rows, ""), plain(&v)).to_lowercase();
            assert!(!v.rows.is_empty() && !all.contains("camille") && !all.contains("a1b2c3"), "{all}");
        }
        // A Bluetooth name is its owner's: only the kind of device is told.
        assert_eq!(row(&picked("bt:a1b2c3d4e5f6"), "Device"), Some("Bluetooth controller"));
        assert!(!picked("bt:a1b2c3d4e5f6").can_scan);
        // The same pad plugged in: its source is the cable, its name still its owner's.
        let mut on_cable = read();
        on_cable[1].source = crate::xbox::SOURCE_CABLE.into();
        on_cable[1].model = "Salon de Zoe".into();
        let mut s = State::default();
        s.pick("bt:a1b2c3d4e5f6", &on_cable);
        let v = view(&s, &[], &on_cable, &pc());
        assert!(!plain(&v).contains("Zoe"), "{}", plain(&v));
        // No mention, tag or code on GitHub, no path.
        let p = pc();
        assert_eq!(clean("@someone's `mouse` <b> #12 *x*", &p), "someone's mouse (b) 12 x");
        assert_eq!(clean(r"C:\Users\Camille\x.txt on PC-Camille", &p), "(path) on (pc)");
    }

    #[test]
    fn not_in_the_list() {
        let v = picked(NOT_LISTED);
        // The unknown mouse, not the lights, the plain keyboard or devices in the list.
        assert_eq!(row(&v, "USB devices"), Some("3554:fa09 (user)'s mouse 2.4G"));
        assert_eq!(v.title, "Device not recognised: (its name)");
        let none = view(&v.state, &[], &[], &Pc::default());
        assert_eq!(row(&none, "USB devices"), Some("no other one that could have a battery"));
        // A dongle's chip maker, without its list of brands.
        let kb = Found { key: "hid:258a:0150".into(), name: "Gaming KB".into(), sub: String::new(), kind: Kind::Keyboard, added: false };
        let mut s = State::default();
        s.pick(&kb.key, &[]);
        assert_eq!(row(&view(&s, &[kb], &[], &Pc::default()), "IDs"), Some("258a:0150 (Sinowealth-based)"));
    }

    #[test]
    fn the_link_holds_what_the_page_shows() {
        let v = picked("hid:1b1c:0aff");
        let url = link(&v.title, &v.rows);
        assert!(url.starts_with("https://github.com/Octaz08/voltray/issues/new?template=new-device.md&title=Device%20not%20recognised%3A%20CORSAIR"), "{url}");
        assert!(url.contains("**Interfaces:**".replace('*', "%2A").replace(':', "%3A").as_str()));
        assert!(url.is_ascii() && !url.contains(' ') && !url.contains('"'));
        // Very long lines are cut until Windows can open the link, on the page too.
        let mut s = v.state.clone();
        s.scan = Some(("hid:1b1c:0aff".into(), vec!["\u{e9}".repeat(3000)]));
        let v = view(&s, &unread(), &read(), &pc());
        assert!(link(&v.title, &v.rows).len() <= LINK_MAX);
        assert!(row(&v, "Scan").unwrap().ends_with('\u{2026}'));
    }

    #[test]
    fn the_scan_goes_in_only_when_ticked_and_for_its_device() {
        let mut shapes = Vec::new();
        for r in [&[5u8, 1, 19, 70, 1, 0], &[5, 2, 19, 70, 1, 0], &[5, 3, 19, 72, 1, 0]] {
            scan::note(&mut shapes, 0, r);
        }
        let lines = scan_lines(&shapes, &scan::analyse(&shapes), &[(0xffc5, 1)], 1);
        assert!(lines.iter().any(|l| l == "report 05 on ffc5:0001 (6 bytes): byte 3 went from 70 to 72"), "{lines:?}");
        assert!(lines.iter().any(|l| l.ends_with("byte 2 stayed at 19")));
        assert_eq!(scan_lines(&[], &[], &[], 0), ["Windows kept the device to its own app"]);
        assert_eq!(scan_lines(&[], &[], &[(0xffc5, 1)], 1), ["the device said nothing while Voltray listened"]);
        let mut s = picked("hid:1b1c:0aff").state;
        s.scan = Some(("hid:1b1c:0aff".into(), lines));
        let v = view(&s, &unread(), &read(), &pc());
        assert!(v.scanned && row(&v, "Scan").unwrap().contains("byte 3 went from 70 to 72"));
        s.with_scan = false;
        assert!(row(&view(&s, &unread(), &read(), &pc()), "Scan").is_none());
        s.with_scan = true;
        s.pick("ss:2232", &read());
        assert!(row(&view(&s, &unread(), &read(), &pc()), "Scan").is_none());
    }

    #[test]
    fn ids_and_vendor_apps() {
        let h = [
            hid(0x046d, 0xc232, 1, 6, "Virtual keyboard"),
            hid(0x046d, 0xc539, 0xff00, 1, "USB Receiver"),
            hid(0x1532, 0x00c1, 1, 2, "Razer Viper V3 Pro"),
        ];
        assert_eq!(ids_for("lg:pro wireless", &h), Some((0x046d, 0xc539)));
        assert_eq!(ids_for("rz:razer viper v3 pro", &h), Some((0x1532, 0x00c1)));
        assert_eq!(ids_for("learned:258a:0150", &h), Some((0x258a, 0x0150)));
        assert_eq!(ids_for("xb:12345678", &h), None);
        assert_eq!(vendor_app("SteelSeriesGGClient.exe"), Some("SteelSeries GG"));
        assert_eq!(vendor_app("lghub_agent.exe"), Some("Logitech G HUB"));
        assert_eq!(vendor_app("firefox.exe"), None);
    }

    /// What's shared after Yes: the model and the level, never a name.
    #[test]
    fn a_level_thats_right() {
        let mut pc = pc();
        pc.hid.push(hid(razer::VID, 0x00c1, 1, 2, "Razer Viper V3 Pro"));
        let mut d = device("rz:razer viper v3 pro", Kind::Mouse, "Razer Viper V3 Pro", Some(62), true, false);
        d.source = "Razer (dongle)".into();
        d.e.name = "Camille's mouse".into();
        let w = works(&d, &pc);
        assert_eq!(w.title, "Works: Razer Viper V3 Pro (1532:00c1)");
        let app = format!("Voltray {}, Windows 11 24H2", env!("CARGO_PKG_VERSION"));
        let want = [("Device", "Razer Viper V3 Pro"), ("IDs", "1532:00c1 (Razer)"), ("Level", "62%, looks right"), ("Read through", "Razer (dongle)"), ("App", app.as_str())];
        assert_eq!(w.rows.iter().map(|(a, b)| (*a, b.as_str())).collect::<Vec<_>>(), want);
        let link = w.link();
        assert!(link.starts_with("https://github.com/Octaz08/voltray/issues/new?template=works.md&title=Works%3A%20Razer") && link.len() < LINK_MAX, "{link}");
        assert!(w.plain().starts_with("Works: Razer Viper V3 Pro (1532:00c1)\n\nDevice: Razer Viper V3 Pro\n"));

        // Names their owner may have picked stay out.
        let mut air = device("bt:a1b2c3d4e5f6", Kind::Earbuds, "Camille's AirPods Pro", Some(65), true, false);
        air.source = "Bluetooth".into();
        let side = |level, charging| Some(crate::model::Side { level, charging });
        air.buds = Some(crate::model::Buds { left: side(70, false), right: side(65, true), case: None });
        let w = works(&air, &pc);
        assert_eq!(w.title, "Works: AirPods or Beats (write which ones here)");
        assert_eq!(w.rows[1], ("Level", "left 70%; right 65%, charging, looks right".to_string()));
        let mut pad = device("xb:1", Kind::Controller, "Camille's pad", Some(50), true, false);
        pad.source = crate::xbox::SOURCE_WIRELESS.into();
        for w in [w, works(&pad, &pc)] {
            let all = format!("{} {}", w.plain(), w.link());
            assert!(!all.contains("Camille") && !all.contains("CAMILLE") && !all.contains("a1b2c3"), "{all}");
        }
        assert_eq!(works(&pad, &pc).title, "Works: Xbox controller");
        let mut ds4 = device("ps:dualshock 4", Kind::Controller, "DualShock 4", Some(50), true, true);
        ds4.source = "Bluetooth".into();
        assert_eq!(works(&ds4, &pc).rows[0].1, "DualShock 4");
    }

    /// The text alone has to be enough to work on the device, and hold nobody's name.
    #[test]
    fn help_with_a_bluetooth_device() {
        let pc = pc();
        let unread = crate::unread::bluetooth(&pc.bt, &[], &[]);
        let key = unread[0].key.clone();
        let h = help(&key, "", &State::default(), &unread, &pc).unwrap();
        assert_eq!(h.title, "New device: (brand and model of the headset) (1234:5678)");
        let all = format!("{} {} {}", h.title, h.plain(), body(&h.rows, "")).to_lowercase();
        assert!(!all.contains("camille") && !all.contains("a1b2c3"), "{all}");
        let h = help(&key, "Soundwave Air 2 (Camille)", &State::default(), &unread, &pc).unwrap();
        assert_eq!(h.title, "New device: Soundwave Air 2 ((user)) (1234:5678)");
        let row = |what: &str| h.rows.iter().find(|r| r.0 == what).map(|r| r.1.as_str());
        assert_eq!(row("Connection"), Some("Bluetooth Classic, connected"));
        assert_eq!(row("Windows' level"), Some("none"));
        assert_eq!(row("Battery service"), Some("no"));
        assert_eq!(row("Services"), Some("serial (1101), sound (110b), calls (111e), its maker's own 9b26d8c0-a8ed-440b-95b0-c4714a518bcc"));
        assert!(!h.can_scan);
        assert!(h.link().len() <= LINK_MAX && h.link().contains("template=new-device.md"));
        // Disconnected since.
        assert!(help(&key, "", &State::default(), &[], &pc).is_none());
        // A USB name nobody changed isn't said to be typed.
        let (all, _) = sample_unread();
        let usb = all.iter().find(|u| !u.bluetooth()).unwrap();
        let said = |typed: &str| help(&usb.key, typed, &State::default(), &all, &pc).unwrap().rows[0].1.clone();
        assert_eq!(said(&usb.name), format!("{} (its USB name)", usb.name));
        assert_eq!(said("Keyz Elite"), "Keyz Elite (typed by its owner)");
    }

    #[test]
    fn help_with_a_usb_device() {
        let pc = pc();
        let unread = crate::unread::usb(&pc.hid, &[(0x1038, 0x2232)], &[], &[]);
        let key = "hid:1b1c:0aff";
        let state = State { scan: Some((key.into(), vec!["report 01".into()])), ..State::default() };
        let h = help(key, "Corsair HS75 XB Wireless", &state, &unread, &pc).unwrap();
        let row = |what: &str| h.rows.iter().find(|r| r.0 == what).map(|r| r.1.as_str());
        assert_eq!(row("IDs"), Some("1b1c:0aff (Corsair)"));
        assert_eq!(row("USB name"), Some("CORSAIR HS75 XB Wireless"));
        assert_eq!(row("Interfaces"), Some("000c:0001, ff42:0001, ffc5:0001"));
        assert_eq!(row("Vendor app"), Some("Corsair iCUE not running"));
        assert!(h.can_scan && h.scanned && row("Scan") == Some("report 01"));
    }
}
