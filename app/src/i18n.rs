//! The app's language. It follows Windows ("Same as Windows", the default)
//! unless the user picks one in Settings, and every screen, menu and
//! notification switches at once.
//!
//! Every text the user sees goes through `tr` (a fixed text) or `trf` (a text
//! with values in it); the English is the key and each other language has a
//! table of its own (`fr.rs`). What changes with the language besides words,
//! like the space before "%", is a text in the table too. Tests list every
//! `tr` and `trf` in the code and check that each language has them all. How
//! to add a language: CONTRIBUTING.md.
//!
//! The diagnostics report and `--list` stay in English: they're pasted in
//! GitHub issues.

use crate::langs::LANGS;
use std::collections::HashMap;
use std::fmt::Display;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;

type Table = &'static [(&'static str, &'static str)];

/// The texts of each language, in the order of `LANGS`. English is in the code.
const TABLES: [Table; LANGS.len()] =
    [&[], crate::fr::FR, crate::de::DE, crate::es::ES, crate::pt_br::PT_BR, crate::pl::PL, crate::zh_hans::ZH_HANS];

/// The user's choice (Settings › Language), saved as `look::Look::language`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Hash)]
pub enum Language {
    /// Windows' own, English when the app doesn't speak it.
    #[default]
    Windows,
    /// Its place in `LANGS`.
    Own(usize),
}

impl Language {
    /// Every choice, as the menu lists them.
    pub fn all() -> impl Iterator<Item = Language> {
        std::iter::once(Language::Windows).chain((0..LANGS.len()).map(Language::Own))
    }

    pub fn code(self) -> u32 {
        match self {
            Language::Windows => 0,
            Language::Own(i) => LANGS[i].saved,
        }
    }

    pub fn from_code(n: u32) -> Language {
        LANGS.iter().position(|l| l.saved == n).map_or(Language::Windows, Language::Own)
    }

    /// Its place in `LANGS`, given the one for Windows' display language.
    fn shown(self, windows: usize) -> usize {
        match self {
            Language::Windows => windows,
            Language::Own(i) => i,
        }
    }

    /// The name in the list: each language in its own words, so anyone can
    /// find theirs; "Same as Windows" says which one that gives.
    pub fn label(self) -> String {
        match self {
            Language::Windows => trf("Same as Windows ({})", &[&LANGS[WINDOWS.load(Ordering::Relaxed)].name]),
            Language::Own(i) => LANGS[i].name.to_string(),
        }
    }
}

/// The language for Windows' display language.
static WINDOWS: AtomicUsize = AtomicUsize::new(0);

/// Windows' display language (read once at start: `winutil::ui_lang`).
pub fn set_windows(langid: u16) {
    WINDOWS.store(crate::langs::for_windows(langid), Ordering::Relaxed);
}

/// Show the user's choice.
pub fn apply(choice: Language) {
    set(choice.shown(WINDOWS.load(Ordering::Relaxed)));
}

#[cfg(not(test))]
static NOW: AtomicUsize = AtomicUsize::new(0);

// Tests run side by side on threads: each keeps its own language.
#[cfg(test)]
thread_local! {
    static NOW: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Switch the whole app to the language at `i` in `LANGS` (the next drawing,
/// menu or notification uses it).
fn set(i: usize) {
    #[cfg(not(test))]
    NOW.store(i, Ordering::Relaxed);
    #[cfg(test)]
    NOW.with(|n| n.set(i));
}

/// Speak the language with this short name (`--snapshot`, tests); English if
/// there's none.
pub fn speak(code: &str) {
    set(LANGS.iter().position(|l| l.code == code).unwrap_or(0));
}

fn now() -> usize {
    #[cfg(not(test))]
    return NOW.load(Ordering::Relaxed);
    #[cfg(test)]
    return NOW.with(|n| n.get());
}

fn table(i: usize) -> &'static HashMap<&'static str, &'static str> {
    static T: [OnceLock<HashMap<&'static str, &'static str>>; LANGS.len()] = [const { OnceLock::new() }; LANGS.len()];
    T[i].get_or_init(|| TABLES[i].iter().copied().collect())
}

/// A fixed text in the app's language.
pub fn tr(en: &'static str) -> &'static str {
    match now() {
        0 => en,
        i => table(i).get(en).copied().unwrap_or(en),
    }
}

/// A text with values: `{}` take the values in order. A translation may use
/// `{0}`, `{1}`… to put them in another order, or leave one out. `[a|b]` after
/// a count is `a` for 2 to 4, 22 to 24… and `b` for the rest: Polish has two
/// plurals ("3 urządzenia", "5 urządzeń").
pub fn trf(en: &'static str, args: &[&dyn Display]) -> String {
    fill(tr(en), args)
}

fn fill(template: &str, args: &[&dyn Display]) -> String {
    let mut out = String::with_capacity(template.len() + 16);
    let mut next = 0;
    let mut count = 0;
    let mut rest = template;
    while let Some(i) = rest.find(['{', '[']) {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        if rest[i..].starts_with('[') {
            match after.split_once(']').and_then(|(ab, end)| Some((ab.split_once('|')?, end))) {
                Some(((few, many), end)) => {
                    out.push_str(if is_few(count) { few } else { many });
                    rest = end;
                }
                None => {
                    out.push('[');
                    rest = after;
                }
            }
            continue;
        }
        match after.find('}') {
            Some(j) if after[..j].chars().all(|c| c.is_ascii_digit()) => {
                let n = if j == 0 {
                    next += 1;
                    next - 1
                } else {
                    after[..j].parse().unwrap_or(usize::MAX)
                };
                if let Some(a) = args.get(n) {
                    let a = a.to_string();
                    count = a.parse().unwrap_or(count);
                    out.push_str(&a);
                }
                rest = &after[j + 1..];
            }
            _ => {
                out.push('{');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// 2 to 4, 22 to 24… but not 12 to 14.
fn is_few(n: u64) -> bool {
    matches!(n % 10, 2..=4) && !matches!(n % 100, 12..=14)
}

/// "About 3 h left" → "about 3 h left", to go on in a sentence. Only the first
/// letter: the others may be German nouns. "G HUB" stays.
pub fn lower_first(s: &str) -> String {
    let mut c = s.chars();
    match (c.next(), c.next()) {
        (Some(f), Some(n)) if f.is_uppercase() && n.is_lowercase() => f.to_lowercase().collect::<String>() + &s[f.len_utf8()..],
        _ => s.to_string(),
    }
}

/// "18%", or "18 %" with a space that never breaks, as in French.
pub fn pct(level: impl Display) -> String {
    trf("{}%", &[&level])
}

/// What goes between a name and its value ("Headset: Arctis Nova 5").
pub fn colon() -> &'static str {
    tr(": ")
}

/// The `i`th word of a text that lists twelve months.
pub fn month(list: &'static str, i: usize) -> &'static str {
    list.split(' ').nth(i).unwrap_or("")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fills_values() {
        assert_eq!(fill("{} of {}", &[&1, &"two"]), "1 of two");
        assert_eq!(fill("{1} avant {0}", &[&"a", &"b"]), "b avant a");
        assert_eq!(fill("sans valeur", &[&"x"]), "sans valeur");
        assert_eq!(fill("{name} stays", &[&"x"]), "{name} stays");
        assert_eq!(fill("[x] stays, {}", &[&"[a|b]"]), "[x] stays, [a|b]");
    }

    #[test]
    fn switches() {
        assert_eq!(tr("Settings"), "Settings");
        speak("fr");
        assert_eq!(tr("Settings"), "Paramètres");
        assert_eq!(trf("{} devices", &[&3]), "3 appareils");
        assert_eq!(pct(18), "18\u{a0}%");
        assert_eq!(tr("A text nobody translated"), "A text nobody translated");
        speak("en");
        assert_eq!(pct(18), "18%");
    }

    #[test]
    fn polish_has_two_plurals() {
        speak("pl");
        for (n, text) in [(2, "2 urządzenia"), (5, "5 urządzeń"), (12, "12 urządzeń"), (21, "21 urządzeń"), (23, "23 urządzenia")] {
            assert_eq!(trf("{} devices", &[&n]), text);
        }
    }

    #[test]
    fn german_nouns_keep_their_capital() {
        speak("de");
        assert_eq!(lower_first(&crate::estimate::left_text(70.0)), "noch etwa 3 Tage");
        assert_eq!(lower_first("G HUB"), "G HUB");
    }

    #[test]
    fn follows_windows() {
        assert_eq!(Language::Windows.shown(1), 1);
        assert_eq!(Language::Own(0).shown(1), 0);
        assert_eq!(Language::from_code(2).label(), "Français");
        // Saved choices keep their meaning; an unknown one follows Windows.
        assert_eq!((Language::from_code(0), Language::from_code(1)), (Language::Windows, Language::Own(0)));
        assert_eq!(Language::from_code(999), Language::Windows);
        for l in Language::all() {
            assert_eq!(Language::from_code(l.code()), l);
        }
    }

    /// Unescape a Rust string literal's text (the escapes the code uses).
    fn unescape(s: &str) -> String {
        let mut out = String::new();
        let mut c = s.chars().peekable();
        while let Some(ch) = c.next() {
            if ch != '\\' {
                out.push(ch);
                continue;
            }
            match c.next() {
                Some('\n') => {
                    while c.peek().is_some_and(|w| w.is_whitespace()) {
                        c.next();
                    }
                }
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('u') => {
                    let hex: String = c.by_ref().skip(1).take_while(|&h| h != '}').collect();
                    out.push(char::from_u32(u32::from_str_radix(&hex, 16).unwrap()).unwrap());
                }
                Some(o) => out.push(o),
                None => {}
            }
        }
        out
    }

    /// Every `tr("…")` and `trf("…", …)` in the code, outside tests.
    fn used() -> Vec<(String, String)> {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut out = Vec::new();
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().to_string();
            if !name.ends_with(".rs") || LANGS.iter().any(|l| name == format!("{}.rs", l.code.replace('-', "_"))) {
                continue;
            }
            let src = std::fs::read_to_string(&path).unwrap();
            let src = match src.find("#[cfg(test)]\nmod tests") {
                Some(i) => &src[..i],
                None => &src[..],
            };
            let b = src.as_bytes();
            let mut i = 0;
            while let Some(p) = src[i..].find("tr") {
                let at = i + p;
                i = at + 2;
                if at > 0 && (b[at - 1].is_ascii_alphanumeric() || b[at - 1] == b'_') {
                    continue;
                }
                let mut j = at + 2;
                if b.get(j) == Some(&b'f') {
                    j += 1;
                }
                if b.get(j) != Some(&b'(') {
                    continue;
                }
                j += 1;
                while b.get(j).is_some_and(|c| c.is_ascii_whitespace()) {
                    j += 1;
                }
                if b.get(j) != Some(&b'"') {
                    continue;
                }
                let start = j + 1;
                let mut k = start;
                while b[k] != b'"' {
                    k += if b[k] == b'\\' { 2 } else { 1 };
                }
                out.push((name.clone(), unescape(&src[start..k])));
            }
        }
        out
    }

    #[test]
    fn every_language_has_every_text() {
        let used = used();
        for (i, l) in LANGS.iter().enumerate().skip(1) {
            let missing: Vec<String> =
                used.iter().filter(|(_, en)| !table(i).contains_key(en.as_str())).map(|(f, en)| format!("{f}: {en:?}")).collect();
            assert!(missing.is_empty(), "{} misses:\n{}", l.name, missing.join("\n"));
        }
    }

    #[test]
    fn months() {
        for l in &LANGS {
            speak(l.code);
            for m in 0..12 {
                assert!(!crate::health::month_label(m).is_empty() && !crate::health::month_name(m).is_empty(), "{}", l.name);
            }
        }
    }

    fn slots(s: &str) -> (usize, usize) {
        // (plain `{}`, highest `{n}` + 1)
        let (mut plain, mut top) = (0, 0);
        let mut rest = s;
        while let Some(i) = rest.find('{') {
            let after = &rest[i + 1..];
            match after.find('}') {
                Some(0) => plain += 1,
                Some(j) if after[..j].chars().all(|c| c.is_ascii_digit()) => top = top.max(after[..j].parse::<usize>().unwrap() + 1),
                _ => {}
            }
            rest = after;
        }
        (plain, top)
    }

    #[test]
    fn the_tables_are_sound() {
        let used: std::collections::HashSet<String> = used().into_iter().map(|(_, en)| en).collect();
        for (l, t) in LANGS.iter().zip(TABLES).skip(1) {
            let mut seen = std::collections::HashSet::new();
            for (en, own) in t {
                assert!(seen.insert(en), "twice in {}: {en:?}", l.name);
                let (n, _) = slots(en);
                let (plain, top) = slots(own);
                assert!(plain == 0 || top == 0, "mixes {{}} and {{n}}: {own:?}");
                // A translation may pick by number a value the code passes for it alone.
                assert!(plain <= n, "more values than the English has: {own:?}");
                assert!(top <= n + 1, "a value the English doesn't have: {own:?}");
                assert_eq!(own.matches('[').count(), own.matches('|').count(), "a plural is [few|many]: {own:?}");
                assert!(!own.contains('~') && (!own.contains('#') || en.contains('#')) && own.trim() == *own || en.trim() != *en, "stray characters: {own:?}");
                assert!(!own.contains("  ") || en.contains("  "), "two spaces: {own:?}");
            }
            let unused: Vec<&&str> = t.iter().map(|(en, _)| en).filter(|en| !used.contains(**en)).collect();
            assert!(unused.is_empty(), "in {} but not in the code: {unused:?}", l.name);
        }
    }
}
