//! The languages Voltray speaks, for the app and the online setup. The other
//! setup (installer/voltray.nsi) has its own list, installer/lang/; a test in
//! i18n.rs next to this file checks that they agree. How to add one:
//! CONTRIBUTING.md.

#[derive(Debug, PartialEq, Eq, Hash)]
pub struct Lang {
    /// What the user's choice is saved as (0 is "Same as Windows"). Never
    /// change or reuse one.
    pub saved: u32,
    /// Its short name, which is also its file's name in installer/lang/.
    pub code: &'static str,
    /// Its name in its own words.
    pub name: &'static str,
    /// The Windows display languages (LANGID) it's for: a primary language
    /// (0x0c, every French) or an exact one (0x0416, Portuguese of Brazil),
    /// which wins.
    pub windows: &'static [u16],
}

/// English first: it's shown when Windows is in a language that isn't here.
pub const LANGS: [Lang; 2] = [
    Lang { saved: 1, code: "en", name: "English", windows: &[0x09] },
    Lang { saved: 2, code: "fr", name: "Français", windows: &[0x0c] },
];

/// The language (its place in `LANGS`) for a Windows display language.
pub fn for_windows(langid: u16) -> usize {
    pick(&LANGS, langid)
}

fn pick(langs: &[Lang], langid: u16) -> usize {
    let has = |id: u16| langs.iter().position(|l| l.windows.contains(&id));
    has(langid).or_else(|| has(langid & 0x3ff)).unwrap_or(0)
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
        // One language for a country, another for the rest.
        let two = [
            Lang { saved: 1, code: "en", name: "", windows: &[0x09] },
            Lang { saved: 3, code: "pt", name: "", windows: &[0x16] },
            Lang { saved: 4, code: "pt-br", name: "", windows: &[0x0416] },
        ];
        assert_eq!((pick(&two, 0x0816), pick(&two, 0x0416)), (1, 2));
    }

    #[test]
    fn saved_numbers_are_unique() {
        for (i, a) in LANGS.iter().enumerate() {
            assert!(a.saved != 0 && LANGS[i + 1..].iter().all(|b| a.saved != b.saved && a.code != b.code));
        }
    }
}
