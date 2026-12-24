//! What the user chose for each device on its page in the hub: a name, an
//! icon, a colour, whether it has a taskbar icon, and its alerts. Saved in
//! HKCU\Software\Voltray (value "Devices", JSON). On this PC only: the
//! diagnostics report keeps the names the devices report, never these.

use crate::model::Kind;
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

pub const NAME_MAX: usize = 40;
pub const WARN_MIN: u8 = 5;
pub const WARN_MAX: u8 = 50;
pub const COLORS: usize = 6;

/// The sounds an alert can play: (label, Windows sound event). 0 is none,
/// 1 Windows' notification sound (the default).
pub const SOUNDS: [(&str, Option<&str>); 5] = [
    ("None", None),
    ("Windows default", Some("Notification.Default")),
    ("Reminder", Some("Notification.Reminder")),
    ("Message", Some("Notification.IM")),
    ("Mail", Some("Notification.Mail")),
];
pub const SOUND_DEFAULT: u8 = 1;

/// A sound's name in the app's language.
pub fn sound_label(i: u8) -> &'static str {
    match i {
        0 => crate::i18n::tr("None"),
        2 => crate::i18n::tr("Reminder"),
        3 => crate::i18n::tr("Message"),
        4 => crate::i18n::tr("Mail"),
        _ => crate::i18n::tr("Windows default"),
    }
}

/// What the person said to "Is this level right?".
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Answer {
    Yes,
    No,
    /// Closed without an answer.
    Closed,
}

impl Answer {
    fn code(self) -> &'static str {
        match self {
            Answer::Yes => "yes",
            Answer::No => "no",
            Answer::Closed => "closed",
        }
    }

    fn from_code(s: &str) -> Option<Answer> {
        [Answer::Yes, Answer::No, Answer::Closed].into_iter().find(|a| a.code() == s)
    }
}

/// One device's choices; None means "as the app does by default".
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pref {
    pub name: Option<String>,
    pub icon: Option<Kind>,
    pub color: Option<u8>,
    /// Its own icon on the taskbar (on unless turned off).
    pub tray: Option<bool>,
    /// Amber, and the low-battery alert, at or below this level.
    pub warn: Option<u8>,
    pub low_alert: Option<bool>,
    pub charged_alert: Option<bool>,
    /// The alert's sound, an index in SOUNDS.
    pub sound: Option<u8>,
    /// Left out everywhere (taskbar, panel, alerts) until shown again.
    pub hidden: Option<bool>,
    /// "Is this level right?", asked once per device.
    pub right: Option<Answer>,
}

/// What applies to one device, the app-wide settings filled in.
#[derive(Clone, Debug, PartialEq)]
pub struct Effective {
    pub name: String,
    pub kind: Kind,
    pub color: usize,
    pub tray: bool,
    pub warn: u8,
    pub low_alert: bool,
    pub charged_alert: bool,
    pub sound: u8,
    pub hidden: bool,
    pub right: Option<Answer>,
}

impl Effective {
    /// Its alerts are the app-wide ones.
    pub fn follows(&self, d: Defaults) -> bool {
        (self.low_alert, self.charged_alert, self.warn) == (d.low_alerts, d.charged_alerts, d.warn)
    }
}

/// The app-wide settings a device follows until it has its own.
#[derive(Clone, Copy, Debug)]
pub struct Defaults {
    pub warn: u8,
    pub low_alerts: bool,
    pub charged_alerts: bool,
}

pub fn default_color(kind: Kind) -> usize {
    match kind {
        Kind::Headset => 0,
        Kind::Keyboard | Kind::Speaker => 1,
        Kind::Mouse => 2,
        Kind::Earbuds => 3,
        Kind::Controller => 4,
        Kind::Other => 5,
    }
}

pub fn kind_code(k: Kind) -> &'static str {
    match k {
        Kind::Headset => "headset",
        Kind::Earbuds => "earbuds",
        Kind::Mouse => "mouse",
        Kind::Keyboard => "keyboard",
        Kind::Controller => "controller",
        Kind::Speaker => "speaker",
        Kind::Other => "other",
    }
}

pub fn kind_from(s: &str) -> Option<Kind> {
    Kind::ALL.into_iter().find(|&k| kind_code(k) == s)
}

/// A name as typed: one line, trimmed, at most 40 characters. None when empty.
pub fn clean_name(s: &str) -> Option<String> {
    let one_line: String = s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let t: String = one_line.trim().chars().take(NAME_MAX).collect();
    let t = t.trim_end().to_string();
    (!t.is_empty()).then_some(t)
}

impl Pref {
    pub fn effective(&self, name: &str, kind: Kind, d: Defaults) -> Effective {
        let kind = self.icon.unwrap_or(kind);
        Effective {
            name: self.name.clone().unwrap_or_else(|| name.to_string()),
            kind,
            color: self.color.map_or(default_color(kind), |c| (c as usize).min(COLORS - 1)),
            tray: self.tray.unwrap_or(true),
            warn: self.warn.unwrap_or(d.warn),
            low_alert: self.low_alert.unwrap_or(d.low_alerts),
            charged_alert: self.charged_alert.unwrap_or(d.charged_alerts),
            sound: self.sound.unwrap_or(SOUND_DEFAULT),
            hidden: self.hidden.unwrap_or(false),
            right: self.right,
        }
    }

    fn to_value(&self) -> Value {
        let mut m = Map::new();
        if let Some(n) = &self.name {
            m.insert("name".into(), json!(n));
        }
        if let Some(k) = self.icon {
            m.insert("icon".into(), json!(kind_code(k)));
        }
        if let Some(c) = self.color {
            m.insert("color".into(), json!(c));
        }
        if let Some(w) = self.warn {
            m.insert("warn".into(), json!(w));
        }
        if let Some(v) = self.sound {
            m.insert("sound".into(), json!(v));
        }
        if let Some(a) = self.right {
            m.insert("right".into(), json!(a.code()));
        }
        for (k, v) in [("tray", self.tray), ("low", self.low_alert), ("charged", self.charged_alert), ("hidden", self.hidden)] {
            if let Some(v) = v {
                m.insert(k.into(), json!(v));
            }
        }
        Value::Object(m)
    }

    fn from_value(v: &Value) -> Pref {
        let b = |k: &str| v.get(k).and_then(Value::as_bool);
        Pref {
            name: v.get("name").and_then(Value::as_str).and_then(clean_name),
            icon: v.get("icon").and_then(Value::as_str).and_then(kind_from),
            color: v.get("color").and_then(Value::as_u64).filter(|&c| c < COLORS as u64).map(|c| c as u8),
            tray: b("tray"),
            warn: v.get("warn").and_then(Value::as_u64).map(|w| (w.clamp(WARN_MIN as u64, WARN_MAX as u64)) as u8),
            low_alert: b("low"),
            charged_alert: b("charged"),
            // 0.15 saved a switch: off = no sound.
            sound: match v.get("sound") {
                Some(Value::Bool(false)) => Some(0),
                Some(n) => n.as_u64().filter(|&n| (n as usize) < SOUNDS.len()).map(|n| n as u8),
                None => None,
            },
            hidden: b("hidden"),
            right: v.get("right").and_then(Value::as_str).and_then(Answer::from_code),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Prefs {
    map: BTreeMap<String, Pref>,
}

impl Prefs {
    pub fn get(&self, key: &str) -> Pref {
        self.map.get(key).cloned().unwrap_or_default()
    }

    pub fn set(&mut self, key: &str, p: Pref) {
        if p == Pref::default() {
            self.map.remove(key);
        } else {
            self.map.insert(key.to_string(), p);
        }
    }

    pub fn parse(text: &str) -> Prefs {
        let mut out = Prefs::default();
        if let Ok(Value::Object(m)) = serde_json::from_str::<Value>(text) {
            for (k, v) in &m {
                out.set(k, Pref::from_value(v));
            }
        }
        out
    }

    pub fn to_json(&self) -> String {
        let m: Map<String, Value> = self.map.iter().map(|(k, p)| (k.clone(), p.to_value())).collect();
        Value::Object(m).to_string()
    }
}

#[cfg(windows)]
pub fn load() -> Prefs {
    crate::winutil::get_text("Devices").map(|t| Prefs::parse(&t)).unwrap_or_default()
}

#[cfg(windows)]
pub fn save(p: &Prefs) {
    crate::winutil::set_text("Devices", &p.to_json());
}

#[cfg(test)]
mod tests {
    use super::*;

    const D: Defaults = Defaults { warn: 20, low_alerts: false, charged_alerts: true };

    #[test]
    fn round_trip_and_defaults() {
        let mut p = Prefs::default();
        let pref = Pref {
            name: clean_name("  Camille's \"mouse\"\n "),
            icon: Some(Kind::Controller),
            color: Some(3),
            tray: Some(false),
            warn: Some(35),
            low_alert: Some(true),
            charged_alert: None,
            sound: Some(0),
            hidden: Some(true),
            right: Some(Answer::Closed),
        };
        p.set("lg:pro", pref.clone());
        p.set("ss:nova", Pref::default());
        let back = Prefs::parse(&p.to_json());
        assert_eq!(back, p);
        assert_eq!(back.get("lg:pro").name.as_deref(), Some("Camille's \"mouse\""));
        assert_eq!(back.get("ss:nova"), Pref::default(), "defaults aren't stored");

        let e = back.get("lg:pro").effective("PRO Wireless", Kind::Mouse, D);
        assert_eq!((e.name.as_str(), e.kind, e.color, e.tray, e.warn), ("Camille's \"mouse\"", Kind::Controller, 3, false, 35));
        assert!(e.low_alert && e.charged_alert && e.sound == 0 && e.hidden && e.right == Some(Answer::Closed));
        let e = back.get("other").effective("Arctis Nova 5", Kind::Headset, D);
        assert_eq!((e.name.as_str(), e.color, e.tray, e.warn, e.low_alert, e.sound), ("Arctis Nova 5", 0, true, 20, false, SOUND_DEFAULT));
        // What 0.15 saved still reads.
        let old = Prefs::parse(r#"{"a":{"sound":false},"b":{"sound":true},"c":{"sound":3},"d":{"sound":40}}"#);
        assert_eq!((old.get("a").sound, old.get("b").sound, old.get("c").sound, old.get("d").sound), (Some(0), None, Some(3), None));
    }

    #[test]
    fn bad_values_are_ignored() {
        let p = Prefs::parse(r#"{"a":{"name":"   ","icon":"toaster","color":9,"warn":90,"tray":"no","right":"maybe"},"b":3}"#);
        let a = p.get("a");
        assert_eq!(a, Pref { warn: Some(WARN_MAX), ..Pref::default() });
        assert_eq!(Prefs::parse("not json"), Prefs::default());
        assert_eq!(clean_name(&"x".repeat(60)).unwrap().len(), NAME_MAX);
    }
}
