//! The online setup in Windows' language, English when it isn't in langs.rs.
//! Texts go through `tr` or `trf`; the English is the key, as in the app.

use crate::langs::LANGS;
#[cfg(not(test))]
use std::sync::atomic::{AtomicUsize, Ordering};

type Table = &'static [(&'static str, &'static str)];

/// The texts of each language, in the order of `LANGS`. English is in the code.
const TABLES: [Table; LANGS.len()] = [&[], FR];

#[cfg(not(test))]
static NOW: AtomicUsize = AtomicUsize::new(0);

// Tests run side by side on threads: each keeps its own language.
#[cfg(test)]
thread_local! {
    static NOW: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Speak the language at `i` in `LANGS`.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn set(i: usize) {
    #[cfg(not(test))]
    NOW.store(i, Ordering::Relaxed);
    #[cfg(test)]
    NOW.with(|n| n.set(i));
}

fn now() -> usize {
    #[cfg(not(test))]
    return NOW.load(Ordering::Relaxed);
    #[cfg(test)]
    return NOW.with(|n| n.get());
}

pub fn tr(en: &'static str) -> &'static str {
    find(TABLES[now()], en)
}

fn find(t: Table, en: &'static str) -> &'static str {
    t.iter().find(|(k, _)| *k == en).map_or(en, |(_, v)| v)
}

/// A text with one value in it, where the `{}` is.
pub fn trf(en: &'static str, value: &str) -> String {
    tr(en).replace("{}", value)
}

const FR: Table = &[
    ("Voltray setup", "Installation de Voltray"),
    ("Close", "Fermer"),
    ("Try again", "Réessayer"),
    ("Cancel", "Annuler"),
    ("Install", "Installer"),
    ("Install again", "Réinstaller"),
    ("Open Voltray", "Ouvrir Voltray"),
    ("Install Voltray", "Installer Voltray"),
    ("Battery Tray is now Voltray", "Battery Tray devient Voltray"),
    (
        "Battery levels for your wireless gear, on the taskbar. This gets the latest version from GitHub and installs it for you only, with no admin rights.",
        "La batterie de vos appareils sans fil, dans la barre des tâches. Télécharge la dernière version sur GitHub et l'installe pour vous seul, sans droits d'administrateur.",
    ),
    (
        "Same app, new name. This puts the latest version in its place, straight from GitHub, and keeps your settings and battery history.",
        "Même appli, nouveau nom. La dernière version prend sa place, directement depuis GitHub, et garde vos réglages et votre historique de batterie.",
    ),
    (
        "GitHub is only contacted when you click Install.\nNothing about you is sent.",
        "GitHub n'est contacté que si vous installez.\nRien sur vous n'est envoyé.",
    ),
    ("Installing Voltray {}", "Installation de Voltray {}"),
    ("Installing Voltray", "Installation de Voltray"),
    ("Looking for the latest version on GitHub…", "Recherche de la dernière version sur GitHub…"),
    ("Downloading from GitHub: {}", "Téléchargement depuis GitHub\u{a0}: {}"),
    ("{0} of {1} MB", "{0} sur {1} Mo"),
    (".", ","), // 0.6 and 0,6
    ("Checking the file against GitHub's fingerprint…", "Vérification du fichier avec l'empreinte de GitHub…"),
    ("Putting it in place…", "Mise en place…"),
    (
        "The file is checked against GitHub's fingerprint\nbefore it runs.",
        "Le fichier est comparé à l'empreinte de GitHub\navant d'être lancé.",
    ),
    ("Voltray {} is ready", "Voltray {} est prêt"),
    (
        "Its icons appear on the taskbar, one per device. It's in the Start menu, and you can uninstall it from Settings › Apps.",
        "Ses icônes s'affichent dans la barre des tâches, une par appareil. Il est dans le menu Démarrer, et se désinstalle dans Paramètres › Applications.",
    ),
    ("You're up to date", "Vous êtes à jour"),
    ("Voltray {}, the latest version, is already installed.", "Voltray {}, la dernière version, est déjà installé."),
    ("Can't reach GitHub", "GitHub ne répond pas"),
    (
        "Check your internet connection, then try again. Nothing was changed on your PC.",
        "Vérifiez votre connexion internet, puis réessayez. Rien n'a changé sur votre PC.",
    ),
    ("GitHub asked to wait", "GitHub demande de patienter"),
    (
        "Too many people are asking right now. Try again in a few minutes. Nothing was changed on your PC.",
        "Trop de demandes en ce moment. Réessayez dans quelques minutes. Rien n'a changé sur votre PC.",
    ),
    ("No setup to install", "Rien à installer"),
    (
        "GitHub's latest release has no setup that can be checked, so nothing was downloaded. Try again later.",
        "La dernière version sur GitHub n'a pas d'installeur vérifiable, donc rien n'a été téléchargé. Réessayez plus tard.",
    ),
    ("The download didn't match", "Le fichier ne correspond pas"),
    (
        "It wasn't the file GitHub listed, so it wasn't run. Nothing was changed on your PC.",
        "Ce n'était pas le fichier annoncé par GitHub, donc il n'a pas été lancé. Rien n'a changé sur votre PC.",
    ),
    ("Couldn't save the download", "Téléchargement non enregistré"),
    (
        "Check that your PC has some free space, then try again. Nothing was changed.",
        "Vérifiez qu'il reste de la place sur votre PC, puis réessayez. Rien n'a changé.",
    ),
    ("The install didn't finish", "Installation inachevée"),
    (
        "Voltray may still be running. Quit it from its icon's menu, then try again.",
        "Voltray est peut-être encore ouvert. Quittez-le depuis le menu de son icône, puis réessayez.",
    ),
    ("Start with Windows", "Démarrer avec Windows"),
    ("Download", "Télécharger"),
    ("Check the file", "Vérifier le fichier"),
];

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeMap, BTreeSet};

    fn read(path: &str) -> String {
        std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(path)).unwrap()
    }

    /// The first string of every `tr(…)` and `trf(…)`.
    fn used() -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        for file in ["src/screen.rs", "src/win.rs"] {
            let src = read(file);
            let src = src.split("#[cfg(test)]\nmod tests").next().unwrap();
            for (at, _) in src.match_indices("tr") {
                let rest = &src[at..];
                if at > 0 && src.as_bytes()[at - 1].is_ascii_alphanumeric() {
                    continue;
                }
                let Some(args) = ["trf(", "tr("].iter().find_map(|f| rest.strip_prefix(f)) else { continue };
                if let Some(s) = args.trim_start().strip_prefix('"') {
                    out.insert(s[..s.find('"').unwrap()].replace("\\n", "\n"));
                }
            }
        }
        out
    }

    #[test]
    fn every_language_has_every_text() {
        let used = used();
        assert!(used.len() > 30, "{}", used.len());
        for (l, t) in LANGS.iter().zip(TABLES).skip(1) {
            let there: BTreeSet<String> = t.iter().map(|(k, _)| k.to_string()).collect();
            assert_eq!(there.len(), t.len(), "{}: a text is there twice", l.code);
            assert!(used.is_subset(&there), "{} misses {:?}", l.code, used.difference(&there));
            assert!(there.is_subset(&used), "{} has texts nobody uses: {:?}", l.code, there.difference(&used));
            for (k, v) in t {
                assert_eq!(k.matches('{').count(), v.matches('{').count(), "{}: {v}", l.code);
            }
        }
    }

    /// `LangString NAME ${LANG_X} "text"` lines of installer/lang/<code>.nsh.
    fn nsh(code: &str) -> BTreeMap<String, String> {
        read(&format!("../installer/lang/{code}.nsh"))
            .lines()
            .filter_map(|l| l.strip_prefix("LangString "))
            .map(|l| {
                let mut w = l.splitn(3, ' ');
                (w.next().unwrap().to_string(), w.nth(1).unwrap().to_string())
            })
            .collect()
    }

    /// The other setup speaks the same languages, with every text.
    #[test]
    fn the_installer_speaks_them_too() {
        let script = read("../installer/voltray.nsi");
        let en = nsh("en");
        assert!(en.len() > 10);
        for l in &LANGS {
            assert!(script.contains(&format!("lang\\{}.nsh", l.code)), "voltray.nsi doesn't include {}", l.code);
            let t = nsh(l.code);
            assert!(t.keys().eq(en.keys()), "{}: not the same texts as English", l.code);
            for (k, v) in &t {
                assert!(v.starts_with('"') && v.ends_with('"') && v.len() > 2, "{}: {k}", l.code);
                assert!(script.contains(&format!("$({k})")), "{k} isn't used");
                assert_eq!(en[k].matches("${").count(), v.matches("${").count(), "{}: {k}", l.code);
            }
        }
    }
}
