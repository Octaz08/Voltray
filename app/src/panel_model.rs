//! The click panel's plain logic, tested on any OS: the state a device is
//! drawn in and where the panel goes. It's drawn by hub_draw.rs; the window
//! is in panel.rs.

/// The state a row is drawn in. Colour only ever means state.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tone {
    Normal,
    Low,
    Critical,
    Charging,
    Off,
}

pub const CRITICAL: u8 = 10;

pub fn source_label(source: &str) -> &str {
    if source.starts_with("Bluetooth") {
        "Bluetooth"
    } else {
        source
    }
}

/// Where the panel goes on screen: next to the taskbar the icon is on,
/// inside the work area, `margin` away from its edges. All in screen pixels.
pub fn place(anchor: (i32, i32), work: (i32, i32, i32, i32), size: (i32, i32), margin: i32) -> (i32, i32) {
    let (ax, ay) = anchor;
    let (l, t, r, b) = work;
    let (w, h) = size;
    let clamp = |v: i32, lo: i32, hi: i32| v.max(lo).min(hi.max(lo));
    let y = if ay >= b {
        b - h - margin
    } else if ay < t {
        t + margin
    } else {
        clamp(ay - h / 2, t + margin, b - h - margin)
    };
    let x = if ax >= r {
        r - w - margin
    } else if ax < l {
        l + margin
    } else {
        clamp(ax - w / 2, l + margin, r - w - margin)
    };
    (x, y)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placement() {
        let work = (0, 0, 1920, 1032); // taskbar at the bottom, 48 px
        // Icon near the right of a bottom taskbar: above it, kept on screen.
        assert_eq!(place((1800, 1050), work, (380, 400), 12), (1920 - 380 - 12, 1032 - 400 - 12));
        // Icon in the middle: centred on it.
        assert_eq!(place((960, 1050), work, (380, 400), 12), (770, 620));
        // Taskbar on top.
        assert_eq!(place((1800, -10), (0, 48, 1920, 1080), (380, 400), 12).1, 60);
        // Taskbar on the right.
        assert_eq!(place((1900, 500), (0, 0, 1872, 1080), (380, 400), 12), (1872 - 392, 300));
    }
}
