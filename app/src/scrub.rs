//! Removes personal details from free text: folder paths, user and PC names,
//! Bluetooth addresses. Used for the diagnostics report, so it can be posted
//! (by the user, if they want) without them.

/// Replace the name after `\Users\`, `/Users/` or `/home/` (any case) with `<user>`.
/// Catches paths that `scrub_paths` doesn't see as paths (no drive letter).
pub fn scrub_user_folders(text: &str) -> String {
    let lower = text.to_ascii_lowercase();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    let bytes = text.as_bytes();
    while i < text.len() {
        let rest = &lower[i..];
        let marker = ["\\users\\", "/users/", "/home/"].iter().find(|m| rest.starts_with(**m));
        if let Some(m) = marker {
            out.push_str(&text[i..i + m.len()]);
            i += m.len();
            // Skip the user name: up to the next separator, quote or whitespace.
            let start = i;
            while i < text.len() {
                let c = bytes[i];
                if c == b'\\' || c == b'/' || c == b'"' || c == b'\'' || c.is_ascii_whitespace() {
                    break;
                }
                i += 1;
            }
            if i > start {
                out.push_str("<user>");
            }
            continue;
        }
        let ch = text[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// Characters that can't be part of a path (besides line breaks).
fn ends_path(c: char) -> bool {
    matches!(c, '"' | '\'' | '<' | '>' | '|' | '*' | '?' | ';' | '\t' | '\r' | '\n') || c.is_control()
}

/// Where a drive (`X:\`, `X:/`) or network (`\\server`) path starts at byte `i`, if one does.
fn path_starts(text: &str, i: usize) -> bool {
    let b = text.as_bytes();
    let prev_ok = text[..i].chars().next_back().is_none_or(|c| !c.is_alphanumeric());
    if !prev_ok {
        return false;
    }
    if b[i].is_ascii_alphabetic() && b.get(i + 1) == Some(&b':') && matches!(b.get(i + 2), Some(b'\\') | Some(b'/')) {
        return true;
    }
    // `\\server\share`, but not `\\?\` or `\\.\` device paths (HID ids, no personal data).
    b[i] == b'\\' && b.get(i + 1) == Some(&b'\\') && b.get(i + 2).is_some_and(|c| c.is_ascii_alphanumeric())
}

/// After a space at byte `at` inside a path: does the path go on? Yes if one
/// of the next two words has a separator in it (`Program Files (x86)\Steam`),
/// unless that word starts a path of its own.
fn goes_on(text: &str, at: usize) -> bool {
    let mut pos = at;
    for _ in 0..2 {
        let rest = &text[pos..];
        let len = rest.find(|c: char| c == ' ' || ends_path(c)).unwrap_or(rest.len());
        let word = &rest[..len];
        if word.is_empty() || word.char_indices().any(|(k, _)| path_starts(text, pos + k)) {
            return false;
        }
        if word.contains(['\\', '/']) {
            return true;
        }
        if !rest[len..].starts_with(' ') {
            return false;
        }
        pos += len + 1;
    }
    false
}

/// Replace every drive or network path with `<path>`. A final `.exe` or `.dll`
/// file name is kept (`<path>\voltray.exe`): program names help and say
/// nothing about the person. Paths with spaces are followed as long as the
/// next word still has a separator in it.
pub fn scrub_paths(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < text.len() {
        if !path_starts(text, i) {
            let ch = text[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
            continue;
        }
        let start = i;
        let mut end = i;
        for (off, c) in text[i..].char_indices() {
            if ends_path(c) {
                break;
            }
            if c == ' ' {
                if goes_on(text, i + off + 1) {
                    continue;
                }
                break;
            }
            end = i + off + c.len_utf8();
        }
        // Give back punctuation that ends a sentence or closes a bracket the path didn't open.
        let mut path = &text[start..end];
        while let Some(last) = path.chars().next_back() {
            let unopened = match last {
                ')' => path.matches('(').count() < path.matches(')').count(),
                ']' => path.matches('[').count() < path.matches(']').count(),
                '.' | ',' | ':' => true,
                _ => false,
            };
            if !unopened || path.len() <= 3 {
                break;
            }
            path = &path[..path.len() - last.len_utf8()];
        }
        let end = start + path.len();
        out.push_str("<path>");
        if let Some(cut) = path.rfind(['\\', '/']) {
            let file = &path[cut + 1..];
            let lower = file.to_ascii_lowercase();
            if (lower.ends_with(".exe") || lower.ends_with(".dll")) && file.len() <= 64 && !file.contains(' ') {
                out.push_str(&path[cut..]);
            }
        }
        i = end.max(start + 1);
    }
    out
}

/// One character, compared without case: lowercase, Turkish dotless i as i,
/// and the combining dot left over from lowercasing `İ` dropped.
fn fold(c: char, into: &mut Vec<char>) {
    for l in c.to_lowercase() {
        match l {
            '\u{0307}' => {}
            '\u{0131}' => into.push('i'),
            l => into.push(l),
        }
    }
}

/// Scripts written without spaces between words (Chinese, Japanese, Thai…):
/// a name there can touch the next word.
fn no_spaces(c: char) -> bool {
    matches!(c, '\u{0e00}'..='\u{0eff}' | '\u{1000}'..='\u{109f}' | '\u{1780}'..='\u{17ff}' | '\u{2e80}'..='\u{d7ff}' | '\u{f900}'..='\u{faff}' | '\u{20000}'..='\u{3ffff}')
}

/// Replace whole-word occurrences of `name` (2+ characters, any case, any
/// script) with `with`.
pub fn scrub_word(text: &str, name: &str, with: &str) -> String {
    let name = name.trim();
    if name.chars().count() < 2 {
        return text.to_string();
    }
    let mut needle = Vec::new();
    for c in name.chars() {
        fold(c, &mut needle);
    }
    if needle.is_empty() {
        return text.to_string();
    }
    // Folded text, each folded character with the byte where its source
    // character starts and whether it is the first one from that character.
    let mut folded: Vec<(char, usize, bool)> = Vec::with_capacity(text.len());
    let mut buf = Vec::new();
    for (at, c) in text.char_indices() {
        buf.clear();
        fold(c, &mut buf);
        for (k, &f) in buf.iter().enumerate() {
            folded.push((f, at, k == 0));
        }
    }
    let src_at = |p: usize| folded.get(p).map_or(text.len(), |f| f.1);
    let boundary = |p: usize| folded.get(p).is_none_or(|f| f.2);

    let mut out = String::with_capacity(text.len());
    let mut copied = 0;
    let mut p = 0;
    while p + needle.len() <= folded.len() {
        let q = p + needle.len();
        let hit = boundary(p) && boundary(q) && folded[p..q].iter().map(|f| f.0).eq(needle.iter().copied());
        if hit {
            let (a, b) = (src_at(p), src_at(q));
            let before_ok = text[..a].chars().next_back().is_none_or(|c| !c.is_alphanumeric() || no_spaces(c));
            let after_ok = text[b..].chars().next().is_none_or(|c| !c.is_alphanumeric() || no_spaces(c));
            if before_ok && after_ok {
                out.push_str(&text[copied..a]);
                out.push_str(with);
                copied = b;
                p = q;
                continue;
            }
        }
        p += 1;
    }
    out.push_str(&text[copied..]);
    out
}

/// Replace addresses written in pairs: `A1:B2:C3:D4:E5:F6`, or with dashes.
fn scrub_paired_addresses(text: &str) -> String {
    let b = text.as_bytes();
    let address = |i: usize| {
        let Some(a) = b.get(i..i + 17) else { return false };
        let sep = a[2];
        let alone = |c: Option<&u8>| c.is_none_or(|c| !c.is_ascii_alphanumeric());
        matches!(sep, b':' | b'-')
            && a.iter().enumerate().all(|(k, c)| if k % 3 == 2 { *c == sep } else { c.is_ascii_hexdigit() })
            && alone(i.checked_sub(1).and_then(|p| b.get(p)))
            && alone(b.get(i + 17))
    };
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while let Some(c) = text[i..].chars().next() {
        if address(i) {
            out.push_str("<bt-address>");
            i += 17;
        } else {
            out.push(c);
            i += c.len_utf8();
        }
    }
    out
}

/// Replace Bluetooth addresses: in pairs, or the 12 hex digits inside device ids.
pub fn scrub_bt_addresses(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut token = String::new();
    let flush = |token: &mut String, out: &mut String| {
        if token.len() == 12 && token.chars().all(|c| c.is_ascii_hexdigit()) && token.chars().any(|c| c.is_ascii_digit()) {
            out.push_str("<bt-address>");
        } else {
            out.push_str(token);
        }
        token.clear();
    };
    for c in scrub_paired_addresses(text).chars() {
        if c.is_ascii_alphanumeric() {
            token.push(c);
        } else {
            flush(&mut token, &mut out);
            out.push(c);
        }
    }
    flush(&mut token, &mut out);
    out
}

/// Everything at once. `names` = user name, PC name… (may be empty).
pub fn scrub(text: &str, names: &[(&str, &str)]) -> String {
    let mut s = scrub_user_folders(&scrub_paths(text));
    for (name, with) in names {
        s = scrub_word(&s, name, with);
    }
    scrub_bt_addresses(&s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_folders() {
        assert_eq!(scrub_user_folders(r"\Users\Camille\Downloads"), r"\Users\<user>\Downloads");
        assert_eq!(scrub_user_folders("d:/USERS/jean.dupont/x"), "d:/USERS/<user>/x");
        assert_eq!(scrub_user_folders("/home/camille/.cargo/registry"), "/home/<user>/.cargo/registry");
        assert_eq!(scrub_user_folders("no path here"), "no path here");
    }

    #[test]
    fn paths() {
        assert_eq!(
            scrub(r"Running from: C:\Users\Camille\Downloads\Voltray\voltray.exe", &[]),
            r"Running from: <path>\voltray.exe"
        );
        // Other drives and folders, not only \Users\.
        assert_eq!(scrub_paths(r"log at D:\Games\Camille\notes.txt end"), "log at <path> end");
        assert_eq!(scrub_paths(r"E:/Steam/steamapps/x"), "<path>");
        // Network shares.
        assert_eq!(scrub_paths(r"copied to \\NAS-CAMILLE\home\x."), "copied to <path>.");
        // Spaces inside the path.
        assert_eq!(scrub_paths(r"C:\Users\Jean Dupont\Downloads\x.txt done"), "<path> done");
        assert_eq!(scrub_paths(r"C:\Program Files\LGHUB\lghub_agent.exe started"), r"<path>\lghub_agent.exe started");
        // Brackets and sentence ends stay.
        assert_eq!(scrub_paths(r"(C:\foo\bar) and [D:\x]."), "(<path>) and [<path>].");
        assert_eq!(scrub_paths(r"C:\Program Files (x86)\Steam\x"), "<path>");
        // Doubled backslashes (JSON text) too.
        assert_eq!(scrub_paths(r#""C:\\Users\\Camille\\x""#), r#""<path>""#);
    }

    #[test]
    fn not_paths() {
        for s in [
            "https://api.github.com/repos/x",
            r"\\?\HID#VID_1038&PID_2202&MI_03#8&2a3b",
            "src\\tray.rs:12:5",
            "ratio: 3/4, see:/x",
            "%LOCALAPPDATA%\\Voltray\\history.tsv",
        ] {
            assert_eq!(scrub_paths(s), s);
        }
    }

    #[test]
    fn names_and_addresses() {
        let s = scrub(
            r"Camille's AirPods on PC-CAMILLE [BTHLE\Dev_14cb65977109\7&2904df3&0&14cb65977109] CamilleX",
            &[("pc-camille", "<pc>"), ("Camille", "<user>")],
        );
        assert_eq!(s, r"<user>'s AirPods on <pc> [BTHLE\Dev_<bt-address>\7&2904df3&0&<bt-address>] CamilleX");
    }

    #[test]
    fn names_in_any_script() {
        // A character elsewhere whose lowercase has another length (Kelvin sign) used to stop all masking.
        assert_eq!(scrub_word("300\u{212A} on Camille's PC", "Camille", "<user>"), "300\u{212A} on <user>'s PC");
        // Turkish names: İ, I and ı all match.
        assert_eq!(
            scrub_word("İlker, ILKER, ilker and ılker but not İlkerX", "İlker", "<user>"),
            "<user>, <user>, <user> and <user> but not İlkerX"
        );
        assert_eq!(scrub_word("PC-İLKER is on", "pc-ilker", "<pc>"), "<pc> is on");
        assert_eq!(scrub_word("Élodie et ÉLODIE", "élodie", "<user>"), "<user> et <user>");
        // Short names count too, as whole words.
        assert_eq!(scrub_word("Al's mouse, AL, also", "Al", "<user>"), "<user>'s mouse, <user>, also");
        assert_eq!(scrub_word("a b", "a", "<user>"), "a b");
        // No spaces between words there.
        assert_eq!(scrub_word("王伟的鼠标", "王伟", "<user>"), "<user>的鼠标");
    }

    #[test]
    fn leaves_ids_alone() {
        // VID:PID pairs and short hex are not addresses.
        assert_eq!(scrub_bt_addresses("é A1:B2:C3:D4:E5:F6, a1-b2-c3-d4-e5-f6."), "é <bt-address>, <bt-address>.");
        assert_eq!(scrub_bt_addresses("01:02:03:04:05:06:07"), "<bt-address>:07");
        assert_eq!(scrub_bt_addresses("258A:0150 FF00:0001 deadbeefcafe"), "258A:0150 FF00:0001 deadbeefcafe");
    }
}
