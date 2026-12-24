//! The devices someone has really tried with Voltray: only these get the green
//! tick, "Confirmed on this model", on their page. The others are read the way
//! their protocol is documented and say "Not confirmed on this model yet".
//!
//! When someone says it works on theirs (their own device, or an issue with
//! its report), add a line. Never add a model because it should work.

use crate::panel_model::source_label;

/// How it was read (as on the device's page), and its key when that holds the
/// USB product, or else the name the device gives itself.
const TRIED: [(&str, &str); 7] = [
    // Arctis Nova 5 (not the 5X), level and charging.
    ("SteelSeries dongle", "ss:2232"),
    ("SteelSeries GG", "ss:2232"),
    // G PRO Wireless mouse.
    ("Logitech G HUB", "pro wireless"),
    ("Logitech receiver", "pro wireless"),
    ("Bluetooth", "xbox wireless controller"),
    // The G-LAB KEYZ ELITE 300.
    ("Bluetooth", "elite-300"),
    // DualSense, with "Show its level" on (not over USB).
    ("Bluetooth", "ps:dualsense"),
];

/// Has this model been tried, read this way? `model` is the name the device
/// gives itself, not the user's.
pub fn tried(source: &str, key: &str, model: &str) -> bool {
    let name = short(model);
    let is = |what: &str| if what.contains(':') { what == key } else { what == name };
    TRIED.iter().any(|(s, what)| *s == source_label(source) && is(what))
}

/// "Logitech G PRO Wireless Gaming Mouse", "PRO WIRELESS": the same mouse, named
/// by the receiver and by G HUB.
pub fn short(model: &str) -> String {
    let mut s = model.trim().to_lowercase();
    for start in ["logitech ", "g "] {
        s = s.strip_prefix(start).unwrap_or(&s).to_string();
    }
    for end in [" mouse", " gaming"] {
        s = s.strip_suffix(end).unwrap_or(&s).to_string();
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_was_tried() {
        assert!(tried("SteelSeries dongle", "ss:2232", "SteelSeries Arctis Nova 5"));
        assert!(!tried("SteelSeries dongle", "ss:2253", "SteelSeries Arctis Nova 5X"));
        assert!(!tried("SteelSeries dongle", "ss:12ad", "SteelSeries Arctis 7"));
        for name in ["PRO WIRELESS", "Logitech PRO Wireless", "Logitech G Pro Wireless Gaming Mouse"] {
            assert!(tried("Logitech G HUB", "lg:x", name) && tried("Logitech receiver", "lg:x", name), "{name}");
        }
        for name in ["PRO X Wireless", "Logitech G502 LIGHTSPEED Wireless Gaming Mouse", "G915"] {
            assert!(!tried("Logitech G HUB", "lg:x", name), "{name}");
        }
        assert!(tried("Bluetooth (Windows, Xbox)", "bt:a1b2c3d4e5f6", "Xbox Wireless Controller"));
        assert!(!tried("USB cable", "xb:1", "Xbox Wireless Controller"), "only over Bluetooth so far");
        assert!(!tried("USB cable", "ps:dualsense", "DualSense"));
        assert!(tried("Bluetooth (PlayStation)", "ps:dualsense", "DualSense"));
        assert!(!tried("Bluetooth (PlayStation)", "ps:dualshock 4", "DualShock 4"));
        assert!(!tried("Razer (dongle)", "rz:00c1", "Razer Viper V3 Pro"));
        assert!(!tried("", "ss:2232", "SteelSeries Arctis Nova 5"), "how it's read isn't known yet");
    }
}
