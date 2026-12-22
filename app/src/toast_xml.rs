//! The XML of Voltray's Windows notifications. Plain text in, escaped
//! XML out; tested on any OS. Showing them is toast.rs.

use crate::i18n::{colon, pct, tr, trf};

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&apos;")
}

/// The device's alert sound (an index in prefs::SOUNDS): none, Windows'
/// own, or another of Windows' notification sounds.
fn audio(sound: u8) -> String {
    match crate::prefs::SOUNDS.get(sound as usize).map_or(Some("Notification.Default"), |s| s.1) {
        None => "<audio silent=\"true\"/>".to_string(),
        Some("Notification.Default") => String::new(),
        Some(ev) => format!("<audio src=\"ms-winsoundevent:{ev}\"/>"),
    }
}

/// Windows' own Snooze (1 hour by default) and Dismiss buttons, which need
/// no code here (Windows words the buttons; the choices are ours).
fn snooze_actions() -> String {
    format!(
        concat!(
            "<actions>",
            "<input id=\"snooze\" type=\"selection\" defaultInput=\"60\">",
            "<selection id=\"15\" content=\"{m15}\"/>",
            "<selection id=\"60\" content=\"{h1}\"/>",
            "<selection id=\"240\" content=\"{h4}\"/>",
            "</input>",
            "<action activationType=\"system\" arguments=\"snooze\" hint-inputId=\"snooze\" content=\"\"/>",
            "<action activationType=\"system\" arguments=\"dismiss\" content=\"\"/>",
            "</actions>",
        ),
        m15 = esc(tr("In 15 minutes")),
        h1 = esc(tr("In 1 hour")),
        h4 = esc(tr("In 4 hours")),
    )
}

/// Low battery: title, one line, the level as a bar, Snooze and Dismiss.
pub fn low(device_kind: &str, name: &str, level: u8, left: Option<&str>, sound: u8) -> String {
    let title = trf("{} battery low", &[&device_kind]);
    let line = match left {
        Some(l) => format!("{name}{}{}.", colon(), l.to_lowercase()),
        None => trf("{} is at {}.", &[&name, &pct(level)]),
    };
    format!(
        concat!(
            "<toast>",
            "<visual><binding template=\"ToastGeneric\">",
            "<text>{title}</text>",
            "<text>{line}</text>",
            "<progress value=\"{value}\" valueStringOverride=\"{level}\" status=\"{status}\"/>",
            "</binding></visual>",
            "{actions}",
            "{audio}",
            "</toast>"
        ),
        title = esc(&title),
        line = esc(&line),
        value = format!("{:.2}", level.min(100) as f32 / 100.0),
        level = esc(&pct(level)),
        status = esc(if level <= crate::panel_model::CRITICAL { tr("Very low") } else { tr("Low") }),
        actions = snooze_actions(),
        audio = audio(sound),
    )
}

/// One device in a notification that can list several ("battery low",
/// "charged"): a second device joins the notification that is already there
/// instead of covering it.
#[derive(Clone, Debug, PartialEq)]
pub struct NoteLine {
    pub key: String,
    /// "Mouse".
    pub kind: &'static str,
    pub name: String,
    pub level: u8,
    /// "About 3 h left".
    pub left: Option<String>,
}

impl NoteLine {
    /// "PRO Wireless: 18%, about 3 h left".
    fn line(&self) -> String {
        match &self.left {
            Some(l) => format!("{}{}{}, {}", self.name, colon(), pct(self.level), l.to_lowercase()),
            None => format!("{}{}{}", self.name, colon(), pct(self.level)),
        }
    }
}

/// Add `line` to the devices of a notification: to the ones already listed
/// if that notification is `still` there, or alone. Lowest first; a device
/// listed again takes its new level.
pub fn merge(list: &mut Vec<NoteLine>, still: bool, line: NoteLine) {
    if !still {
        list.clear();
    }
    list.retain(|l| l.key != line.key);
    list.push(line);
    list.sort_by_key(|l| l.level);
}

/// "A", "A and B", "A, B and C".
fn and_list(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [one] => one.to_string(),
        [rest @ .., last] => trf("{} and {}", &[&rest.join(", "), last]),
    }
}

/// Low battery for every device in `list` (lowest first): the single-device
/// notification for one, and for several a title and a line per device (the
/// third and later share the last line, as a notification shows three lines).
pub fn low_list(list: &[NoteLine], sound: u8) -> String {
    match list {
        [] => String::new(),
        [one] => low(one.kind, &one.name, one.level, one.left.as_deref(), sound),
        [first, rest @ ..] => {
            let crit = list.iter().any(|l| l.level <= crate::panel_model::CRITICAL);
            let title = if crit { trf("{} devices are very low", &[&list.len()]) } else { trf("{} devices are low", &[&list.len()]) };
            let second = rest.iter().map(NoteLine::line).collect::<Vec<_>>().join(" · ");
            format!(
                concat!(
                    "<toast>",
                    "<visual><binding template=\"ToastGeneric\">",
                    "<text>{title}</text>",
                    "<text>{first}</text>",
                    "<text>{second}</text>",
                    "</binding></visual>",
                    "{actions}",
                    "{audio}",
                    "</toast>"
                ),
                title = esc(&title),
                first = esc(&first.line()),
                second = esc(&second),
                actions = snooze_actions(),
                audio = audio(sound),
            )
        }
    }
}

/// Charging done for every device in `list`.
pub fn charged_list(list: &[NoteLine], sound: u8) -> String {
    match list {
        [] => String::new(),
        [one] => charged(one.kind, &one.name, sound),
        _ => {
            let names: Vec<&str> = list.iter().map(|l| l.name.as_str()).collect();
            format!(
                "<toast><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text></binding></visual>{}</toast>",
                esc(&trf("{} devices charged", &[&list.len()])),
                esc(&trf("{} are at {}. You can unplug them.", &[&and_list(&names), &pct(100)])),
                audio(sound),
            )
        }
    }
}

/// Charging done.
pub fn charged(device_kind: &str, name: &str, sound: u8) -> String {
    format!(
        "<toast><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text></binding></visual>{}</toast>",
        esc(&trf("{} charged", &[&device_kind])),
        esc(&trf("{} is at {}. You can unplug it.", &[&name, &pct(100)])),
        audio(sound),
    )
}

/// The evening check: one line per device that won't last tomorrow.
pub fn evening(lines: &[String]) -> String {
    let text: String = lines.iter().take(4).map(|l| format!("<text>{}</text>", esc(l))).collect::<Vec<_>>().join("");
    format!(
        "<toast><visual><binding template=\"ToastGeneric\"><text>{}</text>{text}</binding></visual></toast>",
        esc(tr("Charge tonight"))
    )
}

/// "Remind me at 22:00" from the tip in the main window. `your` is "your mouse".
pub fn reminder(your: &str, name: &str, level: u8, left: Option<&str>) -> String {
    let line = match left {
        Some(l) => trf("{} is at {}: {}.", &[&name, &pct(level), &l.to_lowercase()]),
        None => trf("{} is at {}.", &[&name, &pct(level)]),
    };
    format!(
        "<toast><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text></binding></visual></toast>",
        esc(&trf("Time to charge {}", &[&your])),
        esc(&line),
    )
}

/// Where new versions are published.
pub const UPDATES_PAGE: &str = "https://github.com/Octaz08/voltray/releases/latest";

/// The link of the "Update now" button: Voltray, started with
/// `--link voltray:update`, hands it to the running copy.
pub const UPDATE_LINK: &str = "voltray:update";

/// A newer version is out (updates on "Ask me"): Update now, or Later.
pub fn update_ready(version: &str) -> String {
    format!(
        concat!(
            "<toast><visual><binding template=\"ToastGeneric\">",
            "<text>{title}</text><text>{body}</text>",
            "</binding></visual>",
            "<actions>",
            "<action content=\"{now}\" activationType=\"protocol\" arguments=\"{link}\"/>",
            "<action content=\"{later}\" activationType=\"system\" arguments=\"dismiss\"/>",
            "</actions>",
            "</toast>"
        ),
        title = esc(&trf("Voltray {} is ready", &[&version])),
        body = esc(tr("Takes about 10 seconds; your settings and history stay.")),
        now = esc(tr("Update now")),
        later = esc(tr("Later")),
        link = UPDATE_LINK,
    )
}

/// The first start after an update.
pub fn updated(version: &str, page: &str) -> String {
    format!(
        concat!(
            "<toast><visual><binding template=\"ToastGeneric\">",
            "<text>{title}</text><text>{body}</text>",
            "</binding></visual>",
            "<actions><action content=\"{new}\" activationType=\"protocol\" arguments=\"{page}\"/></actions>",
            "</toast>"
        ),
        title = esc(&trf("You're on Voltray {}", &[&version])),
        body = esc(tr("Settings and history kept.")),
        new = esc(tr("See what's new")),
        page = esc(page),
    )
}

/// The update didn't happen: why, in one sentence.
pub fn update_failed(version: &str, why: &str) -> String {
    format!(
        "<toast><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text></binding></visual></toast>",
        esc(&trf("Voltray {} wasn't installed", &[&version])),
        esc(why),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn low_toast() {
        let x = low("Mouse", "PRO <Wireless> & co", 15, Some("About 3 h left"), 1);
        assert!(!x.contains("<audio"));
        assert!(x.contains("<text>Mouse battery low</text>"));
        assert!(x.contains("<text>PRO &lt;Wireless&gt; &amp; co: about 3 h left.</text>"));
        assert!(x.contains("value=\"0.15\" valueStringOverride=\"15%\" status=\"Low\""));
        assert!(x.contains("arguments=\"snooze\" hint-inputId=\"snooze\""));
        assert!(x.contains("defaultInput=\"60\""));
        let x = low("Headset", "Arctis", 8, None, 0);
        assert!(x.contains("<audio silent=\"true\"/></toast>"));
        assert!(x.contains("<text>Arctis is at 8%.</text>") && x.contains("status=\"Very low\""));
    }

    #[test]
    fn charged_toast() {
        let x = charged("Headset", "Arctis Nova 5", 1);
        assert!(charged("Headset", "x", 0).contains("<audio silent=\"true\"/></toast>"));
        assert!(x.contains("<text>Headset charged</text>") && x.contains("Arctis Nova 5 is at 100%"));
    }

    #[test]
    fn other_toasts() {
        assert!(charged("Mouse", "x", 2).contains("<audio src=\"ms-winsoundevent:Notification.Reminder\"/>"));
        let e = evening(&["PRO Wireless: 18%, about 3 h left".into(), "Xbox controller: 25%".into()]);
        assert!(e.contains("<text>Charge tonight</text>") && e.contains("PRO Wireless: 18%, about 3 h left") && e.contains("Xbox controller: 25%"));
        let u = update_ready("0.18.1");
        assert!(u.contains("<text>Voltray 0.18.1 is ready</text>"));
        assert!(u.contains("content=\"Update now\" activationType=\"protocol\" arguments=\"voltray:update\""));
        assert!(u.contains("content=\"Later\" activationType=\"system\" arguments=\"dismiss\""));
        assert!(crate::model::is_update_link(UPDATE_LINK));
        let u = updated("0.18.1", UPDATES_PAGE);
        assert!(u.contains("You&apos;re on Voltray 0.18.1") && u.contains(UPDATES_PAGE));
        assert!(update_failed("0.18.1", "x").contains("<text>Voltray 0.18.1 wasn&apos;t installed</text>"));
        assert!(reminder("Mouse", "PRO Wireless", 18, None).contains("PRO Wireless is at 18%."));
    }

    fn line(key: &str, name: &str, level: u8, left: Option<&str>) -> NoteLine {
        NoteLine { key: key.into(), kind: "Mouse", name: name.into(), level, left: left.map(String::from) }
    }

    #[test]
    fn a_second_device_joins_the_notification() {
        let mut list = Vec::new();
        merge(&mut list, false, line("m", "PRO Wireless", 18, Some("About 3 h left")));
        assert_eq!(low_list(&list, 1), low("Mouse", "PRO Wireless", 18, Some("About 3 h left"), 1));
        // Still on screen (or in the notification centre): the headset joins it, lowest first.
        merge(&mut list, true, line("h", "Arctis Nova 5", 12, None));
        let x = low_list(&list, 1);
        assert!(x.contains("<text>2 devices are low</text><text>Arctis Nova 5: 12%</text><text>PRO Wireless: 18%, about 3 h left</text>"), "{x}");
        assert!(x.contains("arguments=\"snooze\"") && !x.contains("<progress"));
        // The mouse gets very low: its line changes, nothing is listed twice.
        merge(&mut list, true, line("m", "PRO Wireless", 9, None));
        assert_eq!(list.iter().map(|l| l.key.as_str()).collect::<Vec<_>>(), ["m", "h"]);
        assert!(low_list(&list, 0).contains("<text>2 devices are very low</text><text>PRO Wireless: 9%</text>"));
        // A third shares the last line.
        merge(&mut list, true, line("c", "Xbox controller", 15, None));
        assert!(low_list(&list, 0).contains("<text>Arctis Nova 5: 12% · Xbox controller: 15%</text>"));
        // Dismissed in the meantime: a new notification, alone.
        merge(&mut list, false, line("k", "Keyboard", 19, None));
        assert_eq!(list.len(), 1);
        assert_eq!(low_list(&[], 0), "");

        let mut full = Vec::new();
        merge(&mut full, false, line("h", "Arctis Nova 5", 100, None));
        assert_eq!(charged_list(&full, 1), charged("Mouse", "Arctis Nova 5", 1));
        merge(&mut full, true, line("m", "PRO Wireless", 100, None));
        merge(&mut full, true, line("c", "Xbox controller", 100, None));
        let x = charged_list(&full, 1);
        assert!(x.contains("<text>3 devices charged</text>"));
        assert!(x.contains("Arctis Nova 5, PRO Wireless and Xbox controller are at 100%. You can unplug them."), "{x}");
    }

    #[test]
    fn well_formed() {
        // Tags open and close in order (a light check, no XML parser here).
        let two = [line("m", "A&B", 18, Some("About 3 h left")), line("h", "<C>", 12, None)];
        for x in [low_list(&two, 1), charged_list(&two, 0), low("Mouse", "a\"b'c", 50, None, 0), charged("Mouse", "x", 2), evening(&["PRO Wireless: 18%, about 3 h left".into()]), reminder("Mouse", "PRO Wireless", 18, Some("About 3 h left")), update_ready("0.18.1"), updated("0.18.1", UPDATES_PAGE), update_failed("1", "x")] {
            let mut stack: Vec<String> = Vec::new();
            for part in x.split('<').skip(1) {
                let tag = part.split(['>', ' ']).next().unwrap();
                let self_closing = part.split('>').next().unwrap().ends_with('/');
                if let Some(name) = tag.strip_prefix('/') {
                    assert_eq!(stack.pop().as_deref(), Some(name), "{x}");
                } else if !self_closing {
                    stack.push(tag.to_string());
                }
            }
            assert!(stack.is_empty(), "{x}");
        }
    }
}
