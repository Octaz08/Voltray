//! Draws the taskbar icons. Four looks: the level as a ring around the device
//! (the default), the device above a level bar, the device above the percentage
//! in bold Segoe UI Variable, and one icon for the lowest device.
//!
//! Tray icons are square: 16 px at 100% display scale, 20 px at 125%, 24 px
//! at 150%. The devices come from pictogram.rs, drawn for the exact size with
//! their edges on whole pixels, so they stay sharp. The digits are drawn by
//! Windows with its own font, so they match the clock next to them.

use crate::look::{IconSize, TrayStyle};
use crate::model::Kind;
use crate::pictogram::{self, Bolt};

pub type Rgb = [u8; 3];

/// An 8-bit coverage mask, rows top to bottom.
#[derive(Clone, Debug, Default)]
pub struct Mask {
    pub w: usize,
    pub h: usize,
    pub a: Vec<u8>,
}

impl Mask {
    pub fn at(&self, x: usize, y: usize) -> u8 {
        self.a[y * self.w + x]
    }
}

/// Heights in pixels of the pictogram and of the digits in a `size` icon.
/// The pictogram gets the top half, then a one-pixel gap (two from 48 px),
/// then the digits: 10 + 1 + 9 at 20 px.
#[cfg(test)]
pub fn layout(size: usize) -> (usize, usize) {
    layout_for(size, IconSize::Medium)
}

/// The same with a smaller picture (bigger number) or a larger one.
pub fn layout_for(size: usize, isz: IconSize) -> (usize, usize) {
    let gap = (size / 24).max(1);
    let room = size - gap;
    let glyph_h = match isz {
        IconSize::Small => (room as f32 * 0.42).round() as usize,
        IconSize::Medium => room.div_ceil(2),
        IconSize::Large => (room as f32 * 0.58).round() as usize,
    }
    .clamp(3, room.saturating_sub(3).max(3));
    (glyph_h, room - glyph_h)
}

/// The device for the two looks with a number: as tall as its part of the icon,
/// not much wider than tall, and never wider than `room`.
fn above(room: usize, kind: Kind, glyph_h: usize) -> Mask {
    pictogram::mask(kind, pictogram::fit(kind, room.min(glyph_h * 8 / 5), glyph_h, room), room, glyph_h)
}

/// Put the pictogram (top, centred) and the digits (bottom, centred) together
/// in `color`, on a transparent background. Returns RGBA, rows top to bottom.
pub fn compose(size: usize, kind: Kind, digits: &Mask, color: Rgb, isz: IconSize) -> Vec<u8> {
    let (glyph_h, _) = layout_for(size, isz);
    let g = above(size, kind, glyph_h);
    let mut alpha = vec![0u8; size * size];
    let mut put = |m: &Mask, ox: usize, oy: usize| {
        for y in 0..m.h.min(size.saturating_sub(oy)) {
            for x in 0..m.w.min(size.saturating_sub(ox)) {
                let p = &mut alpha[(oy + y) * size + ox + x];
                *p = (*p).max(m.at(x, y));
            }
        }
    };
    put(&g, size.saturating_sub(g.w) / 2, glyph_h.saturating_sub(g.h) / 2);
    put(digits, size.saturating_sub(digits.w) / 2, size.saturating_sub(digits.h));
    let mut out = vec![0u8; size * size * 4];
    for (px, &a) in out.chunks_exact_mut(4).zip(&alpha) {
        if a > 0 {
            px.copy_from_slice(&[color[0], color[1], color[2], a]);
        }
    }
    out
}

/// Render a `size` x `size` icon: `kind` pictogram above `text`, in `color`.
#[cfg(windows)]
pub fn render(size: u32, kind: Kind, text: &str, color: Rgb, isz: IconSize) -> Vec<u8> {
    let size = size as usize;
    let (_, digit_h) = layout_for(size, isz);
    let digits = gdi::digits(text, digit_h, size);
    compose(size, kind, &digits, color, isz)
}

/// The digits, drawn by Windows: white on black in a scratch bitmap, read
/// back as coverage. Grey-scale anti-aliasing (not ClearType), so the result
/// can be any colour on any background.
#[cfg(windows)]
mod gdi {
    use super::Mask;
    use std::ptr::null_mut;
    use windows_sys::Win32::Graphics::Gdi::*;

    const FACES: [&str; 2] = ["Segoe UI Variable Display", "Segoe UI"];

    unsafe fn draw(text: &str, em: i32) -> Mask {
        let (w, h) = (em * (text.chars().count() as i32 + 2), em * 2);
        let screen = GetDC(null_mut());
        let dc = CreateCompatibleDC(screen);
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = w;
        info.bmiHeader.biHeight = -h; // top-down
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        let mut bits: *mut std::ffi::c_void = null_mut();
        let dib = CreateDIBSection(screen, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        ReleaseDC(null_mut(), screen);
        if dib.is_null() || bits.is_null() {
            DeleteDC(dc);
            return Mask::default();
        }
        let px = std::slice::from_raw_parts_mut(bits as *mut u8, (w * h * 4) as usize);
        px.fill(0);
        let old_bmp = SelectObject(dc, dib);
        let font = crate::panel::font_with(&FACES, -em, 700, ANTIALIASED_QUALITY as u32);
        let old_font = SelectObject(dc, font);
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, 0x00FF_FFFF);
        let t: Vec<u16> = text.encode_utf16().collect();
        TextOutW(dc, em / 2, em / 2, t.as_ptr(), t.len() as i32);
        GdiFlush();
        let a = px.chunks_exact(4).map(|p| p[0].max(p[1]).max(p[2])).collect();
        SelectObject(dc, old_font);
        SelectObject(dc, old_bmp);
        DeleteObject(font);
        DeleteObject(dib);
        DeleteDC(dc);
        Mask { w: w as usize, h: h as usize, a }
    }

    /// Bounding box of the ink: (x0, y0, x1, y1), end exclusive.
    fn ink(m: &Mask) -> Option<(usize, usize, usize, usize)> {
        let mut b: Option<(usize, usize, usize, usize)> = None;
        for y in 0..m.h {
            for x in 0..m.w {
                if m.at(x, y) > 16 {
                    b = Some(match b {
                        None => (x, y, x + 1, y + 1),
                        Some((x0, y0, x1, y1)) => (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1)),
                    });
                }
            }
        }
        b
    }

    fn crop(m: &Mask, x0: usize, y0: usize, x1: usize, y1: usize) -> Mask {
        let mut a = Vec::with_capacity((x1 - x0) * (y1 - y0));
        for y in y0..y1 {
            a.extend_from_slice(&m.a[y * m.w + x0..y * m.w + x1]);
        }
        Mask { w: x1 - x0, h: y1 - y0, a }
    }

    /// `text` with digits `digit_h` pixels tall (smaller if the text would be
    /// wider than `max_w`), cropped to the digits' height and the ink's width.
    pub fn digits(text: &str, digit_h: usize, max_w: usize) -> Mask {
        // Size the font on digits, so "--" sits where the digits would.
        let reference: String = text.chars().map(|c| if c.is_ascii_digit() { c } else { '8' }).collect();
        let mut em = (digit_h * 3 / 2) as i32 + 2;
        unsafe {
            while em > 4 {
                let r = draw(&reference, em);
                let Some((rx0, ry0, rx1, ry1)) = ink(&r) else { return Mask::default() };
                if ry1 - ry0 <= digit_h && rx1 - rx0 <= max_w {
                    if reference == text {
                        return crop(&r, rx0, ry0, rx1, ry1);
                    }
                    let t = draw(text, em);
                    let (tx0, tx1) = ink(&t).map_or((rx0, rx1), |b| (b.0, b.2));
                    return crop(&t, tx0, ry0, tx1, ry1);
                }
                em -= 1;
            }
        }
        Mask::default()
    }
}

/// What one taskbar icon shows.
#[derive(Clone, Debug, PartialEq)]
pub struct Spec {
    pub style: TrayStyle,
    pub kind: Kind,
    /// The number ("80", "--"), for the styles that show it.
    pub text: String,
    /// The level for the ring and the bar (the last one seen while it's off).
    pub level: Option<u8>,
    /// Earbuds with a level each: left and right, in their own colours (None:
    /// away). The ring and the bar show both; the other looks, `level`.
    pub sides: Option<[Option<(u8, Rgb)>; 2]>,
    /// The ring, the bar, the bolt and the number.
    pub color: Rgb,
    /// The device in the ring and above the bar (`device_color`).
    pub device: Rgb,
    pub charging: bool,
    /// On a light taskbar.
    pub light: bool,
    /// Just one icon: how many other devices there are (the "+2").
    pub more: usize,
    /// How big the pictogram is.
    pub icon_size: IconSize,
}

/// Each device's own colour on a dark and on a light taskbar (blue, teal,
/// violet, pink, orange, grey), the same as in the main window.
pub const DEVICE_DARK: [Rgb; 6] = [[0x4c, 0xc2, 0xff], [0x4f, 0xd1, 0xc5], [0xb9, 0x9c, 0xff], [0xff, 0x9a, 0xd5], [0xf2, 0xa6, 0x5a], [0xd0, 0xd0, 0xd0]];
pub const DEVICE_LIGHT: [Rgb; 6] = [[0x00, 0x67, 0xc0], [0x00, 0x85, 0x7a], [0x7a, 0x5c, 0xc7], [0xc2, 0x39, 0x7f], [0xb4, 0x5f, 0x06], [0x6b, 0x6b, 0x6b]];

pub fn device_rgb(i: usize, light: bool) -> Rgb {
    if light {
        DEVICE_LIGHT[i.min(5)]
    } else {
        DEVICE_DARK[i.min(5)]
    }
}

/// The icon colour with the device's own colour for a normal level: amber,
/// red, green and grey still say what's going on.
pub fn color_with(level: Option<u8>, charging: bool, low: u8, light: bool, own: Option<Rgb>) -> Rgb {
    match (level, own) {
        (Some(l), Some(c)) if !charging && l > low => c,
        _ => color_for(level, charging, low, light),
    }
}

/// The device's colour in the ring and above the bar: `color`, but while it
/// charges only the ring or bar and the bolt are green. The device keeps its
/// normal colour, whatever the level, so it stays easy to recognise when small.
pub fn device_color(color: Rgb, charging: bool, light: bool, own: Option<Rgb>) -> Rgb {
    if charging {
        own.unwrap_or_else(|| color_for(Some(100), false, 0, light))
    } else {
        color
    }
}

/// Straight RGBA, 0 to 1, drawn layer over layer.
struct Layer {
    size: usize,
    px: Vec<[f32; 4]>,
}

impl Layer {
    fn new(size: usize) -> Layer {
        Layer { size, px: vec![[0.0; 4]; size * size] }
    }

    fn over(&mut self, i: usize, c: Rgb, a: f32) {
        if a <= 0.0 {
            return;
        }
        let a = a.min(1.0);
        let p = &mut self.px[i];
        let out_a = a + p[3] * (1.0 - a);
        for k in 0..3 {
            let v = c[k] as f32 / 255.0;
            p[k] = (v * a + p[k] * p[3] * (1.0 - a)) / out_a.max(1e-6);
        }
        p[3] = out_a;
    }

    /// How much of pixel (x, y) is `inside`, with 8 x 8 samples.
    fn part(x: usize, y: usize, inside: &impl Fn(f32, f32) -> bool) -> f32 {
        let at = |v: usize, s: usize| v as f32 + (s as f32 + 0.5) / 8.0;
        let n = (0..64).filter(|s| inside(at(x, s % 8), at(y, s / 8))).count();
        n as f32 / 64.0
    }

    /// Paint `c` where `inside(x, y)` holds.
    fn shape(&mut self, c: Rgb, alpha: f32, inside: impl Fn(f32, f32) -> bool) {
        for y in 0..self.size {
            for x in 0..self.size {
                self.over(y * self.size + x, c, alpha * Layer::part(x, y, &inside));
            }
        }
    }

    /// Clear what's inside (a gap around the charging bolt).
    fn erase(&mut self, inside: impl Fn(f32, f32) -> bool) {
        for y in 0..self.size {
            for x in 0..self.size {
                self.px[y * self.size + x][3] *= 1.0 - Layer::part(x, y, &inside);
            }
        }
    }

    fn mask(&mut self, m: &Mask, ox: isize, oy: isize, c: Rgb) {
        for y in 0..m.h {
            for x in 0..m.w {
                let (px, py) = (ox + x as isize, oy + y as isize);
                if px >= 0 && py >= 0 && (px as usize) < self.size && (py as usize) < self.size {
                    self.over(py as usize * self.size + px as usize, c, m.at(x, y) as f32 / 255.0);
                }
            }
        }
    }

    fn rgba(&self) -> Vec<u8> {
        let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        self.px.iter().flat_map(|p| if p[3] < 0.5 / 255.0 { [0; 4] } else { [b(p[0]), b(p[1]), b(p[2]), b(p[3])] }).collect()
    }
}

fn track(light: bool) -> (Rgb, f32) {
    if light {
        ([0, 0, 0], 0.2)
    } else {
        ([255, 255, 255], 0.28)
    }
}

/// The charging bolt in the bottom-right corner, `h` pixels tall, with a clear
/// gap around it so it stands out from the device and the ring or bar.
fn bolt(l: &mut Layer, c: Rgb, h: f64, gap: f64) {
    let n = l.size as f64;
    let b = Bolt::new(n - h * 0.6, n - h, h);
    l.erase(|x, y| b.near(x as f64, y as f64, gap));
    l.mask(&b.mask(l.size, l.size), 0, 0, c);
}

/// How thick the ring is: 1.5 px at 100% display scale, 2 px at 125% and 150%,
/// then a twelfth of the icon, to the nearest half pixel. Half a pixel less
/// around a large device.
fn ring_width(size: usize, isz: IconSize) -> f64 {
    let w = match size {
        0..=19 => 1.5,
        20..=29 => 2.0,
        _ => (size as f64 / 6.0).round() / 2.0,
    };
    w - if isz == IconSize::Large { 0.5 } else { 0.0 }
}

/// How big each device is inside the ring, for headset, mouse, controller,
/// keyboard, earbuds, speaker and other: the biggest that keeps an even gap to
/// the ring, chosen by eye at the sizes Windows uses.
const IN_RING: [(usize, [f64; 7]); 7] = [
    (16, [9.3, 10.9, 10.5, 10.5, 9.1, 10.3, 10.5]),
    (20, [11.3, 12.9, 12.3, 12.3, 11.1, 12.9, 12.3]),
    (24, [13.5, 16.8, 14.2, 16.2, 14.8, 15.8, 16.2]),
    (28, [17.5, 20.3, 17.9, 19.9, 16.7, 18.7, 19.9]),
    (32, [19.3, 22.9, 19.7, 21.7, 18.7, 20.9, 21.7]),
    (40, [23.5, 28.9, 25.5, 25.5, 23.5, 26.9, 27.3]),
    (48, [28.0, 35.0, 31.0, 31.0, 28.2, 31.0, 32.8]),
];
/// The same at any other size, as a part of the room inside the ring.
const IN_RING_PART: [f64; 7] = [0.7, 0.875, 0.775, 0.775, 0.705, 0.775, 0.82];

/// The size to draw the device at inside a ring. Small: under 20 px it can't get any smaller and
/// still be recognised. Large: as much bigger as the thinner ring allows.
fn in_ring(kind: Kind, size: usize, isz: IconSize) -> f64 {
    let k = match kind {
        Kind::Headset => 0,
        Kind::Mouse => 1,
        Kind::Controller => 2,
        Kind::Keyboard => 3,
        Kind::Earbuds => 4,
        Kind::Speaker => 5,
        Kind::Other => 6,
    };
    let room = size as f64 - 2.0 * ring_width(size, IconSize::Medium);
    let medium = IN_RING.iter().find(|(n, _)| *n == size).map_or((room * IN_RING_PART[k]).max(6.0), |(_, b)| b[k]);
    let at = |b: f64| pictogram::mask(kind, b, size, size);
    match isz {
        IconSize::Small if size >= 20 => medium * 0.82,
        IconSize::Small | IconSize::Medium => medium,
        IconSize::Large => {
            let c = size as f64 / 2.0;
            // From the middle to the far corner of the outermost pixel that shows.
            let far = |g: &Mask| {
                let (ox, oy) = (c - g.w as f64 / 2.0, c - g.h as f64 / 2.0);
                let to = |v: f64| (v - c).abs().max((v + 1.0 - c).abs());
                (0..g.a.len()).filter(|&i| g.a[i] > 64).map(|i| to(ox + (i % g.w) as f64).hypot(to(oy + (i / g.w) as f64))).fold(0.0, f64::max)
            };
            // Half a pixel to the ring is enough at this size, or what medium
            // leaves when its rounded corners come closer.
            let clear = (ring_width(size, IconSize::Medium) + far(&at(medium))).max(c - 0.5) - ring_width(size, isz);
            (1..=24).rev().map(|i| medium + i as f64 * 0.25).find(|&b| far(&at(b)) <= clear).unwrap_or(medium)
        }
    }
}

/// Where a device `w` x `h` goes to sit in the middle of `room` (wide, tall).
fn middle(room: (usize, usize), g: &Mask) -> (isize, isize) {
    ((room.0.saturating_sub(g.w) / 2) as isize, (room.1.saturating_sub(g.h) / 2) as isize)
}

/// The two earbuds in the middle of `room`, each in its side's colour, a faint
/// grey for one that's away.
fn earbuds(l: &mut Layer, sides: [Option<(u8, Rgb)>; 2], light: bool, size: f64, room: (usize, usize)) {
    for (mut g, side) in pictogram::earbuds(size, room.0, room.1).into_iter().zip(sides) {
        if side.is_none() {
            g.a.iter_mut().for_each(|a| *a = (*a as f32 * 0.55).round() as u8);
        }
        let (x, y) = middle(room, &g);
        l.mask(&g, x, y, side.map_or(color_for(None, false, 0, light), |s| s.1));
    }
}

/// The ring for earbuds with a level each: the left half is the left one, the
/// right half the right one, both filling from the bottom up.
fn split_ring(size: usize, s: &Spec, sides: [Option<(u8, Rgb)>; 2]) -> Vec<u8> {
    let c = size as f32 / 2.0;
    let sw = ring_width(size, s.icon_size) as f32;
    let mut l = Layer::new(size);
    // Half the gap between the halves, as an angle from the bottom.
    let start = ((size as f32 / 24.0).round().max(1.0) / (c - sw / 2.0)).asin();
    let span = std::f32::consts::PI - 2.0 * start;
    let (tc, ta) = track(s.light);
    for (side, dir) in sides.into_iter().zip([-1.0f32, 1.0]) {
        let half = |part: f32| {
            move |x: f32, y: f32| {
                let d = (x - c).hypot(y - c);
                let a = (dir * (x - c)).atan2(y - c);
                d <= c && d >= c - sw && a >= start && a <= start + span * part
            }
        };
        l.shape(tc, ta, half(1.0));
        if let Some((level, color)) = side.filter(|s| s.0 > 0) {
            l.shape(color, 1.0, half(level.min(100) as f32 / 100.0));
        }
    }
    earbuds(&mut l, sides, s.light, in_ring(Kind::Earbuds, size, s.icon_size), (size, size));
    l.rgba()
}

/// Ring: the level as a ring that fills clockwise from the top, flat ends, the
/// device inside. Charging: the ring is green, with a green bolt in the corner. RGBA.
pub fn ring(size: usize, s: &Spec) -> Vec<u8> {
    if let Some(sides) = s.sides {
        return split_ring(size, s, sides);
    }
    let c = size as f32 / 2.0;
    let sw = ring_width(size, s.icon_size) as f32;
    let band = move |x: f32, y: f32| {
        let d = (x - c).hypot(y - c);
        d <= c && d >= c - sw
    };
    let mut l = Layer::new(size);
    let (tc, ta) = track(s.light);
    l.shape(tc, ta, band);
    if let Some(level) = s.level.filter(|&v| v > 0) {
        let sweep = level.min(100) as f32 / 100.0 * std::f32::consts::TAU;
        l.shape(s.color, 1.0, |x, y| {
            if !band(x, y) {
                return false;
            }
            let mut theta = (x - c).atan2(c - y);
            if theta < 0.0 {
                theta += std::f32::consts::TAU;
            }
            level >= 100 || theta <= sweep
        });
    }
    let g = pictogram::mask(s.kind, in_ring(s.kind, size, s.icon_size), size, size);
    let (x, y) = middle((size, size), &g);
    l.mask(&g, x, y, s.device);
    if s.charging {
        let n = size as f64;
        let h = match size {
            0..=19 => 9.0,
            20..=23 => 10.0,
            24..=27 => 12.0,
            28..=31 => 13.0,
            _ => (n * 0.44).round(),
        };
        bolt(&mut l, s.color, h, if size < 24 { 1.1 } else { n * 0.05 });
    }
    l.rgba()
}

/// Icon and bar: the device above a level bar as wide as the icon; earbuds with
/// a level each get a short bar each. RGBA.
pub fn bar(size: usize, s: &Spec) -> Vec<u8> {
    let n = size as f64;
    let (bh, gap) = match s.icon_size {
        // A thinner bar, closer: one or two more pixels for the device.
        IconSize::Large => ((n / 12.0).round().max(2.0) as usize, (size / 32).max(1)),
        _ => ((n / 9.0).round().max(2.0) as usize, (n / 12.0).round().max(1.0) as usize),
    };
    let room = size - bh - gap;
    let part = match s.kind {
        Kind::Controller | Kind::Keyboard => 1.06,
        Kind::Headset | Kind::Other => 1.04,
        Kind::Earbuds => 1.02,
        Kind::Mouse | Kind::Speaker => 1.0,
    };
    let big = match s.icon_size {
        IconSize::Small => room as f64 * part * 0.82,
        IconSize::Medium => room as f64 * part,
        IconSize::Large => pictogram::fit(s.kind, size, room, size),
    };
    let mut l = Layer::new(size);
    let (y0, h) = ((size - bh) as f32, bh as f32);
    let (tc, ta) = track(s.light);
    // A bar from `x0`, `w` pixels wide, filled up to the level.
    let level_bar = |l: &mut Layer, x0: usize, w: usize, level: Option<(u8, Rgb)>| {
        let pill = move |w: f32| move |x: f32, y: f32| crate::overlay_draw::rrect(x, y, x0 as f32, y0, w, h, h / 2.0) <= 0.0;
        l.shape(tc, ta, pill(w as f32));
        if let Some((level, color)) = level.filter(|v| v.0 > 0) {
            l.shape(color, 1.0, pill((w as f64 * level.min(100) as f64 / 100.0).round().max(bh as f64) as f32));
        }
    };
    if let Some(sides) = s.sides {
        earbuds(&mut l, sides, s.light, big, (size, room));
        let gap = 2 * (n / 20.0).round().max(1.0) as usize;
        let w = (size - gap) / 2;
        level_bar(&mut l, 0, w, sides[0]);
        level_bar(&mut l, size - w, w, sides[1]);
        return l.rgba();
    }
    let g = pictogram::mask(s.kind, big, size, room);
    let (x, y) = middle((size, room), &g);
    l.mask(&g, x, y, s.device);
    level_bar(&mut l, 0, size, s.level.map(|v| (v, s.color)));
    if s.charging {
        let h = match size {
            0..=19 => 8.0,
            20..=23 => 9.0,
            24..=27 => 10.0,
            28..=31 => 12.0,
            _ => (n * 0.4).round(),
        };
        bolt(&mut l, s.color, h, if size < 24 { 1.0 } else { n * 0.045 });
    }
    l.rgba()
}

/// Just one icon: the pictogram (moved left to make room) with "+2" at the
/// top right, the number below. RGBA.
pub fn compose_one(size: usize, kind: Kind, digits: &Mask, plus: &Mask, color: Rgb, isz: IconSize) -> Vec<u8> {
    let (glyph_h, _) = layout_for(size, isz);
    // The "+2" and a pixel before it keep their place: a wide device gets smaller.
    let beside = if plus.w > 0 { plus.w + 1 } else { 0 };
    let g = above(size.saturating_sub(beside), kind, glyph_h);
    let mut l = Layer::new(size);
    let gx = size.saturating_sub(g.w + beside) / 2;
    l.mask(&g, gx as isize, middle((g.w, glyph_h), &g).1, color);
    l.mask(plus, (gx + g.w + 1) as isize, 0, color);
    l.mask(digits, (size.saturating_sub(digits.w) / 2) as isize, size.saturating_sub(digits.h) as isize, color);
    l.rgba()
}

/// Any style; the number styles get their digits from Windows.
#[cfg(windows)]
pub fn render_spec(size: u32, s: &Spec) -> Vec<u8> {
    let n = size as usize;
    match s.style {
        TrayStyle::Number => render(size, s.kind, &s.text, s.color, s.icon_size),
        TrayStyle::Ring => ring(n, s),
        TrayStyle::Bar => bar(n, s),
        TrayStyle::One => {
            let (glyph_h, digit_h) = layout_for(n, s.icon_size);
            let digits = gdi::digits(&s.text, digit_h, n);
            let plus = if s.more > 0 { gdi::digits(&format!("+{}", s.more.min(9)), (glyph_h * 3 / 5).max(4), n / 2) } else { Mask::default() };
            compose_one(n, s.kind, &digits, &plus, s.color, s.icon_size)
        }
    }
}

/// --snapshot: the tray icons as Windows draws them, in each style, at 100%
/// to 200% scale, on a dark and a light taskbar (tray-*.bmp, 1:1 pixels).
#[cfg(windows)]
pub fn snapshot(dir: &std::path::Path) -> String {
    let samples = [
        (Kind::Headset, "73", Some(73u8), false),
        (Kind::Mouse, "80", Some(80), false),
        (Kind::Controller, "61", Some(61), false),
        (Kind::Keyboard, "42", Some(42), false),
        (Kind::Mouse, "15", Some(15), false),
        (Kind::Headset, "7", Some(7), false),
        (Kind::Controller, "55", Some(55), true),
        (Kind::Earbuds, "100", Some(100), false),
        // With a level each: 70% and 15%.
        (Kind::Earbuds, "15", Some(15), false),
        (Kind::Speaker, "--", None, false),
        (Kind::Other, "--", None, false),
    ];
    let sizes = [16usize, 20, 24, 32];
    let slot = 40usize;
    let (w, h) = (slot * samples.len(), slot * sizes.len() * 2);
    let mut out = String::new();
    for (name, style) in [
        ("tray-icons.bmp", TrayStyle::Number),
        ("tray-ring.bmp", TrayStyle::Ring),
        ("tray-bar.bmp", TrayStyle::Bar),
        ("tray-one.bmp", TrayStyle::One),
    ] {
        let mut bgra = vec![0u8; w * h * 4];
        for (band, light) in [false, true].into_iter().enumerate() {
            let bg: [u8; 3] = if light { [238, 238, 238] } else { [32, 32, 32] };
            for (row, &size) in sizes.iter().enumerate() {
                let oy = (band * sizes.len() + row) * slot;
                for (col, &(kind, text, level, charging)) in samples.iter().enumerate() {
                    let sides = (kind == Kind::Earbuds && level == Some(15)).then(|| [70u8, 15].map(|l| Some((l, color_for(Some(l), false, 20, light)))));
                    let color = color_for(level, charging, 20, light);
                    let spec = Spec {
                        style,
                        kind,
                        text: text.to_string(),
                        level,
                        sides,
                        color,
                        device: device_color(color, charging, light, None),
                        charging,
                        light,
                        more: if col % 3 == 0 { 2 } else { 0 },
                        icon_size: IconSize::Medium,
                    };
                    let rgba = render_spec(size as u32, &spec);
                    let ox = col * slot;
                    for y in 0..slot {
                        for x in 0..slot {
                            let (ix, iy) = (x as isize - ((slot - size) / 2) as isize, y as isize - ((slot - size) / 2) as isize);
                            let mut c = bg.map(|v| v as u32);
                            if ix >= 0 && iy >= 0 && (ix as usize) < size && (iy as usize) < size {
                                let p = &rgba[(iy as usize * size + ix as usize) * 4..][..4];
                                let a = p[3] as u32;
                                for k in 0..3 {
                                    c[k] = (p[k] as u32 * a + c[k] * (255 - a)) / 255;
                                }
                            }
                            let o = ((oy + y) * w + ox + x) * 4;
                            bgra[o..o + 4].copy_from_slice(&[c[2] as u8, c[1] as u8, c[0] as u8, 255]);
                        }
                    }
                }
            }
        }
        match std::fs::write(dir.join(name), crate::panel::bmp(w as i32, h as i32, &bgra)) {
            Ok(()) => out.push_str(&format!("{name}: {w}x{h}\n")),
            Err(e) => out.push_str(&format!("{name}: {e}\n")),
        }
    }
    out
}

/// Icon colour for a reading. `light` = light taskbar theme.
pub fn color_for(level: Option<u8>, charging: bool, low: u8, light: bool) -> Rgb {
    match level {
        None => {
            if light { [125, 125, 125] } else { [150, 150, 150] }
        }
        Some(_) if charging => {
            if light { [16, 124, 16] } else { [108, 228, 138] }
        }
        Some(l) if l <= low.min(10) => {
            if light { [196, 43, 28] } else { [255, 99, 99] }
        }
        Some(l) if l <= low => {
            if light { [176, 104, 0] } else { [255, 185, 0] }
        }
        Some(_) => {
            if light { [26, 26, 26] } else { [255, 255, 255] }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The box a mask's ink covers, `(x0, y0, x1, y1)` with the ends excluded.
    fn ink(m: &Mask) -> (usize, usize, usize, usize) {
        let on = |x: usize, y: usize| m.at(x, y) > 24;
        let rows: Vec<usize> = (0..m.h).filter(|&y| (0..m.w).any(|x| on(x, y))).collect();
        let cols: Vec<usize> = (0..m.w).filter(|&x| (0..m.h).any(|y| on(x, y))).collect();
        match (rows.first(), rows.last(), cols.first(), cols.last()) {
            (Some(&y0), Some(&y1), Some(&x0), Some(&x1)) => (x0, y0, x1 + 1, y1 + 1),
            _ => (0, 0, m.w, m.h),
        }
    }

    /// Digits as `gdi::digits` draws them, from a font file instead of Windows.
    fn font_digits(font: &ab_glyph::FontVec, text: &str, digit_h: usize, max_w: usize) -> Mask {
        use ab_glyph::{Font, PxScale, ScaleFont};
        let draw = |s: &str, px: f32| -> Mask {
            let sf = font.as_scaled(PxScale::from(px));
            let (w, h) = ((px as usize) * (s.chars().count() + 2), (px as usize) * 2);
            let mut m = Mask { w, h, a: vec![0; w * h] };
            let mut pen = px / 2.0;
            for ch in s.chars() {
                let id = sf.glyph_id(ch);
                let g = id.with_scale_and_position(PxScale::from(px), ab_glyph::point(pen, px / 2.0 + sf.ascent()));
                pen += sf.h_advance(id);
                if let Some(o) = font.outline_glyph(g) {
                    let b = o.px_bounds();
                    o.draw(|x, y, c| {
                        let (x, y) = (b.min.x as i32 + x as i32, b.min.y as i32 + y as i32);
                        if x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h {
                            let v = &mut m.a[y as usize * w + x as usize];
                            *v = (*v).max((c * 255.0).round() as u8);
                        }
                    });
                }
            }
            m
        };
        let crop = |m: &Mask, x0: usize, y0: usize, x1: usize, y1: usize| {
            let mut a = Vec::new();
            for y in y0..y1 {
                a.extend_from_slice(&m.a[y * m.w + x0..y * m.w + x1]);
            }
            Mask { w: x1 - x0, h: y1 - y0, a }
        };
        let reference: String = text.chars().map(|c| if c.is_ascii_digit() { c } else { '8' }).collect();
        let mut px = (digit_h * 3) as f32;
        while px > 4.0 {
            let r = draw(&reference, px);
            let (rx0, ry0, rx1, ry1) = ink(&r);
            if ry1 - ry0 <= digit_h && rx1 - rx0 <= max_w {
                if reference == text {
                    return crop(&r, rx0, ry0, rx1, ry1);
                }
                let t = draw(text, px);
                let (tx0, _, tx1, _) = ink(&t);
                return crop(&t, tx0, ry0, tx1, ry1);
            }
            px -= 0.5;
        }
        Mask::default()
    }

    /// `BT_DIGIT_FONT=<bold .ttf> cargo test page_icons_png -- --ignored`: the
    /// four taskbar looks drawn large (BT_ICON_SIZE, 96 px) for the download
    /// page, in target/page-icons/. Digits from the given font (Selawik Bold
    /// stands in for Segoe UI on Linux).
    #[test]
    #[ignore]
    fn page_icons_png() {
        let Ok(path) = std::env::var("BT_DIGIT_FONT") else { return };
        let font = ab_glyph::FontVec::try_from_vec(std::fs::read(path).unwrap()).unwrap();
        let n: usize = std::env::var("BT_ICON_SIZE").ok().and_then(|v| v.parse().ok()).unwrap_or(96);
        let samples = [(0, Kind::Headset, 73u8, false), (3, Kind::Keyboard, 64, false), (4, Kind::Mouse, 15, false), (6, Kind::Controller, 55, true), (8, Kind::Earbuds, 15, false)];
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/page-icons");
        std::fs::create_dir_all(&dir).unwrap();
        for (name, style) in [("icons", TrayStyle::Number), ("ring", TrayStyle::Ring), ("bar", TrayStyle::Bar), ("one", TrayStyle::One)] {
            for &(col, kind, level, charging) in &samples {
                let color = color_for(Some(level), charging, 20, false);
                let spec = Spec {
                    style,
                    kind,
                    text: level.to_string(),
                    level: Some(level),
                    // The left earbud at 70%, the right one low.
                    sides: (kind == Kind::Earbuds).then(|| [70u8, level].map(|l| Some((l, color_for(Some(l), false, 20, false))))),
                    color,
                    device: device_color(color, charging, false, None),
                    charging,
                    light: false,
                    more: 2,
                    icon_size: IconSize::Medium,
                };
                let (glyph_h, digit_h) = layout_for(n, spec.icon_size);
                let rgba = match style {
                    TrayStyle::Number => compose(n, kind, &font_digits(&font, &spec.text, digit_h, n), spec.color, spec.icon_size),
                    TrayStyle::Ring => ring(n, &spec),
                    TrayStyle::Bar => bar(n, &spec),
                    TrayStyle::One => {
                        let plus = font_digits(&font, "+2", (glyph_h * 3 / 5).max(4), n / 2);
                        compose_one(n, kind, &font_digits(&font, &spec.text, digit_h, n), &plus, spec.color, spec.icon_size)
                    }
                };
                let file = std::fs::File::create(dir.join(format!("{name}-{col}.png"))).unwrap();
                let mut enc = png::Encoder::new(std::io::BufWriter::new(file), n as u32, n as u32);
                enc.set_color(png::ColorType::Rgba);
                enc.set_depth(png::BitDepth::Eight);
                enc.write_header().unwrap().write_image_data(&rgba).unwrap();
            }
        }
    }

    #[test]
    fn layout_fits() {
        for size in [16usize, 20, 24, 28, 32, 40, 48] {
            let (g, d) = layout(size);
            assert!(g + d < size, "{size}: {g} + {d} leaves a gap");
            assert!(g.abs_diff(d) <= 2, "pictogram and number about the same height at {size}");
        }
        assert_eq!(layout(20), (10, 9));
        assert_eq!(layout(16), (8, 7));
        assert_eq!(layout(24), (12, 11));
        assert_eq!(layout(48), (23, 23));
    }

    #[test]
    fn compose_puts_the_device_on_top_and_digits_at_the_bottom() {
        let digits = Mask { w: 6, h: 4, a: vec![255; 24] };
        let px = compose(20, Kind::Headset, &digits, [255, 185, 0], IconSize::Medium);
        let alpha = |x: usize, y: usize| px[(y * 20 + x) * 4 + 3];
        assert!((0..20).any(|x| alpha(x, 3) > 0), "glyph in the top rows");
        assert_eq!(alpha(7, 19), 255);
        assert_eq!(alpha(12, 16), 255);
        assert_eq!(alpha(6, 19), 0, "digits centred");
        assert_eq!(&px[(19 * 20 + 7) * 4..][..3], &[255, 185, 0]);
        assert!(px.chunks(4).all(|p| p[3] > 0 || p == [0, 0, 0, 0]));
    }

    fn spec(style: TrayStyle, kind: Kind, level: u8, charging: bool, light: bool) -> Spec {
        let color = color_for(Some(level), charging, 20, light);
        Spec {
            style,
            kind,
            text: level.to_string(),
            level: Some(level),
            sides: None,
            color,
            device: device_color(color, charging, light, None),
            charging,
            light,
            more: 0,
            icon_size: IconSize::Medium,
        }
    }

    const SIZES: [usize; 7] = [16, 20, 24, 28, 32, 40, 48];

    #[test]
    fn devices_sit_in_the_middle_clear_of_the_ring() {
        for size in SIZES {
            for isz in crate::look::ICON_SIZES {
                for kind in Kind::ALL {
                    let g = pictogram::mask(kind, in_ring(kind, size, isz), size, size);
                    assert_eq!((size - g.w) % 2, 0, "{kind:?} {isz:?} at {size}: exactly in the middle");
                    let inner = size as f64 / 2.0 - ring_width(size, isz);
                    let half = (g.w as f64 / 2.0).max(g.h as f64 / 2.0);
                    assert!(half < inner - 0.5, "{kind:?} {isz:?} at {size}: {}x{} inside {inner}", g.w, g.h);
                }
            }
        }
    }

    #[test]
    fn bigger_icon_size_means_a_bigger_device() {
        for kind in Kind::ALL {
            let area = |isz| {
                let g = pictogram::mask(kind, in_ring(kind, 32, isz), 32, 32);
                g.w * g.h
            };
            let (a, b, c) = (area(IconSize::Small), area(IconSize::Medium), area(IconSize::Large));
            assert!(a < b && b < c, "{kind:?}: {a} {b} {c}");
        }
        let (s, m, l) = (layout_for(20, IconSize::Small), layout_for(20, IconSize::Medium), layout_for(20, IconSize::Large));
        assert!(s.0 < m.0 && m.0 < l.0 && s.1 > l.1, "{s:?} {m:?} {l:?}");
    }

    #[test]
    fn ring_goes_round_and_leaves_room_for_the_bolt() {
        let at = |px: &[u8], x: usize, y: usize| -> [u8; 4] { px[(y * 20 + x) * 4..][..4].try_into().unwrap() };
        let px = ring(20, &spec(TrayStyle::Ring, Kind::Mouse, 50, false, false));
        assert_eq!(at(&px, 19, 10), [255, 255, 255, 255], "right side: reached, right to the edge");
        assert!(at(&px, 0, 10)[3] < 100, "left side: only the track");
        // Charging: a green bolt, with nothing touching it.
        let px = ring(20, &spec(TrayStyle::Ring, Kind::Mouse, 100, true, false));
        assert_eq!(at(&px, 16, 14), [108, 228, 138, 255], "on the bolt");
        assert!(at(&px, 15, 17)[3] < 60, "the ring stops before it: {}", at(&px, 15, 17)[3]);
        assert_eq!(at(&ring(20, &spec(TrayStyle::Ring, Kind::Mouse, 100, false, false)), 15, 17)[3], 255, "and is there otherwise");
    }

    #[test]
    fn a_charging_device_keeps_its_own_colour() {
        let (white, black, green, amber) = ([255, 255, 255], [26, 26, 26], [108, 228, 138], [255, 185, 0]);
        let at = |px: &[u8], x: usize, y: usize| -> [u8; 3] { px[(y * 32 + x) * 4..][..3].try_into().unwrap() };
        // The device in the ring, the ring, the device above the bar, the bar.
        let look = |s: &Spec| [at(&ring(32, s), 16, 18), at(&ring(32, s), 18, 1), at(&bar(32, s), 16, 18), at(&bar(32, s), 2, 30)];
        // 8% is red on battery: while it charges, white with a green ring and bar.
        let mut s = spec(TrayStyle::Ring, Kind::Mouse, 8, true, false);
        assert_eq!(look(&s), [white, green, white, green]);
        assert_eq!(spec(TrayStyle::Ring, Kind::Mouse, 8, true, true).device, black);
        // On battery the device says it's low too.
        assert_eq!(look(&spec(TrayStyle::Ring, Kind::Mouse, 18, false, false)), [amber; 4]);
        // Each device's own colour: it keeps that one.
        s.device = device_color(s.color, true, false, Some(DEVICE_DARK[2]));
        assert_eq!(look(&s), [DEVICE_DARK[2], green, DEVICE_DARK[2], green]);
    }

    #[test]
    fn bar_is_as_wide_as_the_icon() {
        let wide = |level: u8| {
            let px = bar(20, &spec(TrayStyle::Bar, Kind::Headset, level, false, false));
            (0..20).filter(|x| px[(19 * 20 + x) * 4 + 3] > 200).count()
        };
        assert_eq!((wide(100), wide(50), wide(0)), (20, 10, 0));
    }

    #[test]
    fn just_one_icon_keeps_the_plus_clear_of_the_device() {
        for (size, wide) in [(16usize, 6usize), (20, 8), (24, 9), (32, 13)] {
            for kind in Kind::ALL {
                let plus = Mask { w: wide, h: 5, a: vec![255; wide * 5] };
                let px = compose_one(size, kind, &Mask::default(), &plus, [255; 3], IconSize::Large);
                let empty = |x: usize| (0..size).all(|y| px[(y * size + x) * 4 + 3] == 0);
                let first = (0..size).find(|&x| (0..5).all(|y| px[(y * size + x) * 4 + 3] == 255) && (x..x + wide).all(|x| x < size && (0..5).all(|y| px[(y * size + x) * 4 + 3] == 255)));
                let x = first.unwrap_or_else(|| panic!("{kind:?} at {size}: the +2 is whole"));
                assert!(x > 0 && empty(x - 1), "{kind:?} at {size}: a clear pixel before the +2");
            }
        }
    }

    #[test]
    fn earbuds_with_a_level_each() {
        let (white, amber) = ([255, 255, 255], [255, 185, 0]);
        let at = |px: &[u8], x: usize, y: usize| -> [u8; 4] { px[(y * 32 + x) * 4..][..4].try_into().unwrap() };
        let mut s = spec(TrayStyle::Ring, Kind::Earbuds, 15, false, false);
        s.sides = Some([Some((80, white)), Some((15, amber))]);
        let px = ring(32, &s);
        assert_eq!(at(&px, 1, 16), [255, 255, 255, 255], "left half: past the middle");
        assert!(at(&px, 30, 16)[3] < 100, "right half: only the track there");
        assert_eq!(at(&px, 19, 30)[..3], amber, "right half: filled at the bottom");
        assert!(at(&px, 15, 0)[3] < 40 && at(&px, 16, 31)[3] < 40, "a gap at the top and the bottom");
        // Bars: one under each earbud, with a gap between them.
        s.style = TrayStyle::Bar;
        let px = bar(32, &s);
        assert_eq!((at(&px, 3, 30), at(&px, 15, 30)[3], at(&px, 16, 30)[3]), ([255, 255, 255, 255], 0, 0));
        assert_eq!(at(&px, 19, 30)[..3], amber);
        // One that's away: faint and grey, its half empty.
        s.sides = Some([None, Some((50, white))]);
        let px = bar(32, &s);
        assert!((0..15).all(|x| (0..32).all(|y| at(&px, x, y)[3] < 160)), "nothing bright on the left");
        assert_eq!(at(&px, 19, 30), [255, 255, 255, 255]);
    }

    /// `BT_ICON_REF=<folder> cargo test matches_the_design -- --ignored
    /// --nocapture`: the ring and the bar against the design's own pictures
    /// ({ring,bar}-{dark,light}-<size>-<kind>.png), pixel by pixel.
    #[test]
    #[ignore]
    fn matches_the_design() {
        let Ok(dir) = std::env::var("BT_ICON_REF") else { return };
        let one = |name, kind, level, charging| (name, kind, level, charging, None);
        // Earbuds with a level each: (level, charging) for left and right.
        let two = |name, l: Option<(u8, bool)>, r: Option<(u8, bool)>| (name, Kind::Earbuds, 0, false, Some([l, r]));
        let samples = [
            one("headset", Kind::Headset, 80, false),
            one("mouse", Kind::Mouse, 18, false),
            one("controller", Kind::Controller, 61, true),
            one("keyboard", Kind::Keyboard, 42, false),
            one("earbuds", Kind::Earbuds, 100, false),
            one("speaker", Kind::Speaker, 55, false),
            one("other", Kind::Other, 7, false),
            two("earbuds-split-both", Some((80, false)), Some((65, false))),
            two("earbuds-split-right-low", Some((70, false)), Some((15, false))),
            two("earbuds-split-left-charging", Some((90, true)), Some((50, false))),
            two("earbuds-split-left-away", None, Some((50, false))),
            two("earbuds-split-full", Some((100, false)), Some((100, false))),
        ];
        let mut seen = 0;
        for (fmt, style) in [("ring", TrayStyle::Ring), ("bar", TrayStyle::Bar)] {
            for (theme, light, bg) in [("dark", false, 0x20u32), ("light", true, 0xec)] {
                for n in SIZES {
                    for &(name, kind, level, charging, sides) in &samples {
                        let path = std::path::Path::new(&dir).join(format!("{fmt}-{theme}-{n}-{name}.png"));
                        let Ok(file) = std::fs::File::open(&path) else { continue };
                        let mut r = png::Decoder::new(std::io::BufReader::new(file)).read_info().unwrap();
                        let mut want = vec![0; r.output_buffer_size().unwrap()];
                        let info = r.next_frame(&mut want).unwrap();
                        let ch = info.color_type.samples();
                        assert_eq!((info.width as usize, info.height as usize), (n, n), "{path:?}");
                        let mut s = spec(style, kind, level, charging, light);
                        s.sides = sides.map(|two| two.map(|v| v.map(|(l, c)| (l, color_for(Some(l), c, 20, light)))));
                        let got = if style == TrayStyle::Ring { ring(n, &s) } else { bar(n, &s) };
                        let on = |p: &[u8], k: usize| {
                            let a = if p.len() == 4 { p[3] as u32 } else { 255 };
                            (p[k] as u32 * a + bg * (255 - a) + 127) / 255
                        };
                        let diff = |i: usize| (0..3).map(|k| on(&got[i * 4..][..4], k).abs_diff(on(&want[i * ch..][..ch], k))).max().unwrap();
                        let d: Vec<u32> = (0..n * n).map(diff).collect();
                        let (max, off) = (d.iter().max().unwrap(), d.iter().filter(|&&v| v > 24).count());
                        println!("{fmt} {theme} {n} {name}: at most {max}, {off} pixels off by more than 24");
                        seen += 1;
                    }
                }
            }
        }
        println!("{seen} pictures compared");
        assert!(seen > 0);
    }

    /// target/tray-preview.png: the ring and bar icons at 100% to 200%, each
    /// icon size, magnified, on a dark and a light taskbar (for checking by eye).
    #[test]
    #[ignore]
    fn tray_preview_png() {
        let sizes = [16usize, 20, 24, 32];
        let kinds = [(Kind::Headset, 80u8, false), (Kind::Mouse, 18, false), (Kind::Controller, 61, true), (Kind::Keyboard, 42, false), (Kind::Earbuds, 100, false), (Kind::Speaker, 55, false), (Kind::Other, 7, false)];
        let zoom = 5usize;
        let cell = 36 * zoom;
        let rows: Vec<(TrayStyle, IconSize, usize)> = [TrayStyle::Ring, TrayStyle::Bar]
            .into_iter()
            .flat_map(|st| crate::look::ICON_SIZES.into_iter().flat_map(move |z| sizes.into_iter().map(move |n| (st, z, n))))
            .collect();
        let half = cell * kinds.len();
        let (w, h) = (half * 2, cell * rows.len());
        let bg = |x: usize| if x < half { 32u32 } else { 236 };
        let mut img: Vec<u8> = (0..w * h).flat_map(|i| [bg(i % w) as u8; 3]).collect();
        for (ri, &(style, isz, size)) in rows.iter().enumerate() {
            for (ci, &(kind, level, charging)) in kinds.iter().chain(&kinds).enumerate() {
                let s = Spec { icon_size: isz, ..spec(style, kind, level, charging, ci >= kinds.len()) };
                let px = if style == TrayStyle::Ring { ring(size, &s) } else { bar(size, &s) };
                let (ox, oy) = (ci * cell + (cell - size * zoom) / 2, ri * cell + (cell - size * zoom) / 2);
                for y in 0..size * zoom {
                    for x in 0..size * zoom {
                        let p = &px[((y / zoom) * size + x / zoom) * 4..][..4];
                        let a = p[3] as u32;
                        for k in 0..3 {
                            img[((oy + y) * w + ox + x) * 3 + k] = ((p[k] as u32 * a + bg(ox) * (255 - a)) / 255) as u8;
                        }
                    }
                }
            }
        }
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target");
        std::fs::create_dir_all(&dir).unwrap();
        let file = std::fs::File::create(dir.join("tray-preview.png")).unwrap();
        let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w as u32, h as u32);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().unwrap().write_image_data(&img).unwrap();
    }

    #[test]
    fn colours() {
        assert_eq!(color_for(Some(80), false, 20, false), [255, 255, 255]);
        assert_eq!(color_for(Some(15), false, 20, false), [255, 185, 0]);
        assert_eq!(color_for(Some(8), false, 20, false), [255, 99, 99]);
        assert_eq!(color_for(Some(8), true, 20, false), [108, 228, 138]);
        assert_eq!(color_for(None, false, 20, true), [125, 125, 125]);
    }
}
