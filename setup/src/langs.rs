//! The languages Voltray speaks, for the app and the online setup. The other
//! setup (installer/voltray.nsi) has its own list, installer/lang/; a test in
//! i18n.rs next to this file checks that they agree. How to add one:
//! CONTRIBUTING.md.

#[derive(Debug, PartialEq, Eq, Hash)]
pub struct Lang {
    /// What the user's choice is saved as (0 is "Same as Windows"). Never
    /// change or reuse one.
    pub saved: u32,
    /// Its short name, which is also its file's name in installer/lang/ and,
    /// with "_" for "-", in app/src/.
    pub code: &'static str,
    /// Its name in its own words.
    pub name: &'static str,
    /// The Windows display languages (LANGID) it's for: a primary language
    /// (0x0c, every French) or an exact one (0x0416, Portuguese of Brazil),
    /// which wins.
    pub windows: &'static [u16],
}

/// English first: it's shown when Windows is in a language that isn't here.
pub const LANGS: [Lang; 7] = [
    Lang { saved: 1, code: "en", name: "English", windows: &[0x09] },
    Lang { saved: 2, code: "fr", name: "Français", windows: &[0x0c] },
    Lang { saved: 3, code: "de", name: "Deutsch", windows: &[0x07] },
    Lang { saved: 4, code: "es", name: "Español", windows: &[0x0a] },
    // Portugal's too, until it has its own (0x0816): nearer than English.
    Lang { saved: 5, code: "pt-br", name: "Português (Brasil)", windows: &[0x16] },
    Lang { saved: 6, code: "pl", name: "Polski", windows: &[0x15] },
    // Every Chinese, until there's a traditional one (0x0404, 0x0c04, 0x1404).
    Lang { saved: 7, code: "zh-hans", name: "简体中文", windows: &[0x04] },
];

/// The language (its place in `LANGS`) for a Windows display language.
pub fn for_windows(langid: u16) -> usize {
    pick(&LANGS, langid)
}

fn pick(langs: &[Lang], langid: u16) -> usize {
    let has = |id: u16| langs.iter().position(|l| l.windows.contains(&id));
    has(langid).or_else(|| has(langid & 0x3ff)).unwrap_or(0)
}

/// The parts of a text a line may break between, each with whether a space
/// goes before it: at spaces, and between the characters of Chinese or
/// Japanese, which has none (but never before a comma, or after "（").
pub fn pieces(s: &str) -> Vec<(bool, String)> {
    let wide = |c: char| matches!(c, '\u{2e80}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{ff00}'..='\u{ffef}');
    let closes = |c: char| "，。、：；！？）》」』】”’…·%,.:;!?)".contains(c);
    let opens = |c: char| "（《「『【“‘(".contains(c);
    let mut out: Vec<(bool, String)> = Vec::new();
    for word in s.split(' ').filter(|w| !w.is_empty()) {
        out.push((!out.is_empty(), String::new()));
        let mut last: Option<char> = None;
        for c in word.chars() {
            if last.is_some_and(|l| (wide(l) || wide(c)) && !closes(c) && !opens(l) && l != '\u{a0}' && c != '\u{a0}') {
                out.push((false, String::new()));
            }
            out.last_mut().unwrap().1.push(c);
            last = Some(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_windows() {
        assert_eq!(LANGS[0].code, "en");
        let code = |id| LANGS[for_windows(id)].code;
        assert_eq!(code(0x040c), "fr");
        assert_eq!(code(0x0c0c), "fr", "French of Canada");
        assert_eq!(code(0x0409), "en");
        assert_eq!(code(0x041f), "en", "a language that isn't here");
        assert_eq!((code(0x0c07), code(0x080a), code(0x0415)), ("de", "es", "pl"), "Austria, Mexico, Poland");
        assert_eq!((code(0x0416), code(0x0816)), ("pt-br", "pt-br"), "Brazil, Portugal");
        assert_eq!((code(0x0804), code(0x0404)), ("zh-hans", "zh-hans"), "China, Taiwan");
        // One language for a country, another for the rest.
        let two = [
            Lang { saved: 1, code: "en", name: "", windows: &[0x09] },
            Lang { saved: 3, code: "pt", name: "", windows: &[0x16] },
            Lang { saved: 4, code: "pt-br", name: "", windows: &[0x0416] },
        ];
        assert_eq!((pick(&two, 0x0816), pick(&two, 0x0416)), (1, 2));
    }

    #[test]
    fn lines_break_where_they_may() {
        let show = |s: &str| pieces(s).iter().map(|(sp, p)| format!("{}{p}", if *sp { " " } else { "|" })).collect::<String>();
        assert_eq!(show("one two, three"), "|one two, three");
        assert_eq!(show("texte\u{a0}: oui"), "|texte\u{a0}: oui");
        assert_eq!(show("打开 Voltray，再试。"), "|打|开 Voltray，|再|试。");
        assert_eq!(show("约\u{a0}3\u{a0}小时"), "|约\u{a0}3\u{a0}小|时");
        assert_eq!(show("“（好）”"), "|“（好）”");
    }

    #[test]
    fn saved_numbers_are_unique() {
        for (i, a) in LANGS.iter().enumerate() {
            assert!(a.saved != 0 && LANGS[i + 1..].iter().all(|b| a.saved != b.saved && a.code != b.code));
        }
    }
}
