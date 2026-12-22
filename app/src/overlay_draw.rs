//! Draws the in-game overlay as in the design: dark see-through cards with a
//! soft shadow, and a ring around the device's pictogram that shows its level.
//! Pixels are premultiplied, ready for a layered window. Plain Rust: the
//! text comes from the platform through `Text`, so this is tested on any OS.
//!
//! An alert is on screen for 10 seconds and moves the whole time (it slides,
//! pulses, and a line counts down), so `Painter` draws each card once and
//! then, frame by frame, only puts it in place and draws what moves.

use crate::icon::Mask;
use crate::pictogram::Bolt;
use crate::model::Kind;
use crate::overlay_model::{tone_rgb, Corner, Item, Row, Style, When};

/// Text, drawn by the platform's font engine.
pub trait Text {
    /// One line of `s`, `px` pixels font size, `weight` 400 to 700: coverage
    /// as tall as the line (the font's height), as wide as the text.
    fn text(&mut self, s: &str, px: f32, weight: u16) -> Mask;

    /// The same line for `fg` text on an opaque `bg`: coverage per colour
    /// channel (ClearType), or the same for all three if the user turned
    /// ClearType off. `None` where the platform can't; `text` is used then.
    fn lcd(&mut self, _s: &str, _px: f32, _weight: u16, _fg: Rgb, _bg: Rgb) -> Option<Lcd> {
        None
    }
}

/// Coverage per channel (red, green, blue), rows top to bottom: ClearType text.
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Lcd {
    pub w: usize,
    pub h: usize,
    pub a: Vec<[u8; 3]>,
}

impl Lcd {
    /// Channel coverage from text drawn as `fg` on `bg` (both 0 to 255) that
    /// came out as `out`. A channel where `fg` and `bg` are too close to tell
    /// takes the mean of the others.
    pub fn from_drawn(w: usize, h: usize, out: impl Iterator<Item = [u8; 3]>, fg: [u8; 3], bg: [u8; 3]) -> Lcd {
        let a = out
            .map(|o| {
                let mut v = [None; 3];
                for c in 0..3 {
                    let d = fg[c] as f32 - bg[c] as f32;
                    if d.abs() >= 24.0 {
                        v[c] = Some(((o[c] as f32 - bg[c] as f32) / d).clamp(0.0, 1.0));
                    }
                }
                let known: Vec<f32> = v.iter().flatten().copied().collect();
                let mean = if known.is_empty() { 0.0 } else { known.iter().sum::<f32>() / known.len() as f32 };
                v.map(|x| (x.unwrap_or(mean) * 255.0 + 0.5) as u8)
            })
            .collect();
        Lcd { w, h, a }
    }
}

/// Premultiplied RGBA, 0 to 1, rows top to bottom.
pub struct Canvas {
    pub w: usize,
    pub h: usize,
    px: Vec<[f32; 4]>,
}

pub(crate) type Rgb = [f32; 3];

fn rgb(c: [u8; 3]) -> Rgb {
    c.map(|v| v as f32 / 255.0)
}

const WHITE: Rgb = [1.0, 1.0, 1.0];
const BLACK: Rgb = [0.0, 0.0, 0.0];
const CARD: [u8; 3] = [18, 20, 26];
const BAR_BG: [u8; 3] = [10, 12, 16];
const SUB: [u8; 3] = [0xd5, 0xd9, 0xde];
const SUB_LIST: [u8; 3] = [0xc9, 0xce, 0xd4];
const BADGE_RING: [u8; 3] = [0x14, 0x16, 0x1b];
const BOLT_INK: [u8; 3] = [0x0b, 0x1a, 0x26];

/// Something to paint on: the float canvas a card is drawn on once, or the
/// 8-bit picture each frame is put together in.
pub(crate) trait Target {
    fn dims(&self) -> (usize, usize);
    /// `c` over the pixel with alpha `a`.
    fn blend(&mut self, x: usize, y: usize, c: Rgb, a: f32);
}

/// Paint `c` with the alpha `alpha(x, y)` gives at each pixel centre inside the box.
pub(crate) fn fill_with<T: Target>(t: &mut T, x0: f32, y0: f32, x1: f32, y1: f32, c: Rgb, alpha: impl Fn(f32, f32) -> f32) {
    let (w, h) = t.dims();
    let (xa, ya) = (x0.floor().max(0.0) as usize, y0.floor().max(0.0) as usize);
    let (xb, yb) = ((x1.ceil().max(0.0) as usize).min(w), (y1.ceil().max(0.0) as usize).min(h));
    for y in ya..yb {
        for x in xa..xb {
            let a = alpha(x as f32 + 0.5, y as f32 + 0.5);
            if a > 0.0 {
                t.blend(x, y, c, a.min(1.0));
            }
        }
    }
}

impl Target for Canvas {
    fn dims(&self) -> (usize, usize) {
        (self.w, self.h)
    }

    fn blend(&mut self, x: usize, y: usize, c: Rgb, a: f32) {
        if a <= 0.0 {
            return;
        }
        let a = a.min(1.0);
        let p = &mut self.px[y * self.w + x];
        let k = 1.0 - a;
        p[0] = c[0] * a + p[0] * k;
        p[1] = c[1] * a + p[1] * k;
        p[2] = c[2] * a + p[2] * k;
        p[3] = a + p[3] * k;
    }
}

impl Canvas {
    pub fn new(w: usize, h: usize) -> Canvas {
        Canvas { w, h, px: vec![[0.0; 4]; w * h] }
    }

    fn paint(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, c: Rgb, alpha: impl Fn(f32, f32) -> f32) {
        fill_with(self, x0, y0, x1, y1, c, alpha);
    }

    /// A coverage mask in `c`, its top-left at (x, y), at most `max_w` wide.
    fn mask(&mut self, m: &Mask, x: i32, y: i32, c: Rgb, alpha: f32, max_w: usize) {
        for my in 0..m.h {
            let py = y + my as i32;
            if py < 0 || py as usize >= self.h {
                continue;
            }
            for mx in 0..m.w.min(max_w) {
                let px = x + mx as i32;
                if px < 0 || px as usize >= self.w {
                    continue;
                }
                let a = m.at(mx, my) as f32 / 255.0 * alpha;
                self.blend(px as usize, py as usize, c, a);
            }
        }
    }

    /// The finished drawing as premultiplied BGRA bytes.
    fn picture(&self) -> Picture {
        let mut bgra = Vec::with_capacity(self.px.len() * 4);
        for p in &self.px {
            let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
            bgra.extend_from_slice(&[b(p[2]), b(p[1]), b(p[0]), b(p[3])]);
        }
        Picture { w: self.w, h: self.h, bgra }
    }
}

/// Premultiplied BGRA bytes, rows top to bottom, as UpdateLayeredWindow wants them.
pub struct Picture {
    pub w: usize,
    pub h: usize,
    pub bgra: Vec<u8>,
}

impl Target for Picture {
    fn dims(&self) -> (usize, usize) {
        (self.w, self.h)
    }

    fn blend(&mut self, x: usize, y: usize, c: Rgb, a: f32) {
        let p = &mut self.bgra[(y * self.w + x) * 4..][..4];
        let k = 1.0 - a;
        for (i, ch) in [2usize, 1, 0].into_iter().enumerate() {
            p[i] = (c[ch] * a * 255.0 + p[i] as f32 * k + 0.5).min(255.0) as u8;
        }
        p[3] = (a * 255.0 + p[3] as f32 * k + 0.5).min(255.0) as u8;
    }
}

impl Picture {
    pub(crate) fn new(w: usize, h: usize) -> Picture {
        Picture { w, h, bgra: vec![0; w * h * 4] }
    }

    /// The colour at (x, y) of an opaque picture, red green blue.
    pub(crate) fn rgb_at(&self, x: usize, y: usize) -> [u8; 3] {
        let p = &self.bgra[(y.min(self.h.saturating_sub(1)) * self.w + x.min(self.w.saturating_sub(1))) * 4..][..4];
        [p[2], p[1], p[0]]
    }

    /// ClearType text `l` in colour `c` with its top-left at (x, y): each
    /// channel blends by its own coverage.
    pub(crate) fn lcd(&mut self, l: &Lcd, x: i32, y: i32, c: Rgb) {
        for ly in 0..l.h {
            let py = y + ly as i32;
            if py < 0 || py as usize >= self.h {
                continue;
            }
            for lx in 0..l.w {
                let px = x + lx as i32;
                if px < 0 || px as usize >= self.w {
                    continue;
                }
                let a = l.a[ly * l.w + lx];
                if a == [0, 0, 0] {
                    continue;
                }
                let p = &mut self.bgra[(py as usize * self.w + px as usize) * 4..][..4];
                for (i, ch) in [2usize, 1, 0].into_iter().enumerate() {
                    let k = a[ch] as f32 / 255.0;
                    p[i] = (c[ch] * k * 255.0 + p[i] as f32 * (1.0 - k) + 0.5).min(255.0) as u8;
                }
                let k = a.iter().copied().max().unwrap_or(0) as f32 / 255.0;
                p[3] = (k * 255.0 + p[3] as f32 * (1.0 - k) + 0.5).min(255.0) as u8;
            }
        }
    }

    /// `src` over this picture with its top-left at (x, y), faded to `op` as a whole.
    fn blit(&mut self, src: &Picture, x: i32, y: i32, op: f32) {
        let k = (op.clamp(0.0, 1.0) * 256.0) as u32;
        if k == 0 {
            return;
        }
        let (x0, x1) = (x.max(0), (x + src.w as i32).min(self.w as i32));
        if x0 >= x1 {
            return;
        }
        for sy in 0..src.h as i32 {
            let dy = y + sy;
            if dy < 0 || dy >= self.h as i32 {
                continue;
            }
            let s_row = &src.bgra[((sy as usize * src.w) + (x0 - x) as usize) * 4..][..(x1 - x0) as usize * 4];
            let d_row = &mut self.bgra[(dy as usize * self.w + x0 as usize) * 4..][..(x1 - x0) as usize * 4];
            for (d, s) in d_row.chunks_exact_mut(4).zip(s_row.chunks_exact(4)) {
                if s[3] == 0 {
                    continue;
                }
                let sa = (s[3] as u32 * k) >> 8;
                let inv = 255 - sa;
                for i in 0..4 {
                    d[i] = (((s[i] as u32 * k) >> 8) + (d[i] as u32 * inv + 127) / 255).min(255) as u8;
                }
            }
        }
    }

    #[cfg(test)]
    pub fn alpha_at(&self, x: usize, y: usize) -> f32 {
        self.bgra[(y * self.w + x) * 4 + 3] as f32 / 255.0
    }
}

// ------------------------------------------------------------------ shapes

pub(crate) fn coverage(d: f32) -> f32 {
    (0.5 - d).clamp(0.0, 1.0)
}

/// Signed distance to a rounded rectangle (negative inside).
pub(crate) fn rrect(px: f32, py: f32, x: f32, y: f32, w: f32, h: f32, r: f32) -> f32 {
    let r = r.min(w / 2.0).min(h / 2.0);
    let qx = (px - (x + w / 2.0)).abs() - (w / 2.0 - r);
    let qy = (py - (y + h / 2.0)).abs() - (h / 2.0 - r);
    let (ox, oy) = (qx.max(0.0), qy.max(0.0));
    (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - r
}

/// Signed distance (negative inside) from (dx, dy), seen from the centre, to an
/// arc `width` thick at radius `r` that runs clockwise from the top over
/// `sweep` radians, flat at both ends.
pub(crate) fn arc_dist(dx: f32, dy: f32, r: f32, width: f32, sweep: f32) -> f32 {
    let band = (dx.hypot(dy) - r).abs() - width / 2.0;
    if sweep >= std::f32::consts::TAU {
        return band;
    }
    let mut theta = dx.atan2(-dy);
    if theta < 0.0 {
        theta += std::f32::consts::TAU;
    }
    // Distance to the arc's two straight ends.
    let edge = |phi: f32| {
        let (ux, uy) = (phi.sin(), -phi.cos());
        if dx * ux + dy * uy > 0.0 {
            (dx * uy - dy * ux).abs()
        } else {
            dx.hypot(dy)
        }
    };
    let e = edge(0.0).min(edge(sweep));
    band.max(if theta <= sweep { -e } else { e })
}

/// Complementary error function (Abramowitz and Stegun 7.1.26), for soft shadows.
fn erfc(x: f32) -> f32 {
    let z = x.abs();
    let t = 1.0 / (1.0 + 0.327_591_1 * z);
    let y = t * (0.254_829_6 + t * (-0.284_496_7 + t * (1.421_413_7 + t * (-1.453_152 + t * 1.061_405_4)))) * (-z * z).exp();
    if x >= 0.0 {
        y
    } else {
        2.0 - y
    }
}

/// A see-through card: shadow, background, a thin light border.
struct Panel {
    radius: f32,
    bg: [u8; 3],
    bg_a: f32,
    border_a: f32,
    /// (down, blur, alpha), CSS box-shadow style.
    shadow: Option<(f32, f32, f32)>,
}

const CARD_PANEL: Panel = Panel { radius: 16.0, bg: CARD, bg_a: 0.62, border_a: 0.14, shadow: Some((12.0, 34.0, 0.35)) };
const PILL_PANEL: Panel = Panel { radius: 30.0, bg: CARD, bg_a: 0.58, border_a: 0.14, shadow: Some((10.0, 28.0, 0.30)) };
const BAR_PANEL: Panel = Panel { radius: 30.0, bg: BAR_BG, bg_a: 0.38, border_a: 0.08, shadow: None };
const LIST_PANEL: Panel = Panel { radius: 16.0, bg: CARD, bg_a: 0.58, border_a: 0.14, shadow: Some((10.0, 28.0, 0.30)) };

#[allow(clippy::too_many_arguments)]
fn panel(c: &mut Canvas, x: f32, y: f32, w: f32, h: f32, p: &Panel, s: f32, op: f32) {
    let r = p.radius * s;
    if let Some((dy, blur, a)) = p.shadow {
        // Outside the card only, as CSS draws it.
        let (dy, sigma) = (dy * s, (blur * s / 2.0).max(0.5));
        let reach = sigma * 3.0;
        c.paint(x - reach, y + dy - reach, x + w + reach, y + h + dy + reach, BLACK, |px, py| {
            let d = rrect(px, py, x, y + dy, w, h, r);
            let outside = 1.0 - coverage(rrect(px, py, x, y, w, h, r));
            a * op * 0.5 * erfc(d / (sigma * std::f32::consts::SQRT_2)) * outside
        });
    }
    c.paint(x, y, x + w, y + h, rgb(p.bg), |px, py| p.bg_a * op * coverage(rrect(px, py, x, y, w, h, r)));
    let bw = s.max(1.0);
    c.paint(x, y, x + w, y + h, WHITE, |px, py| {
        let d = rrect(px, py, x, y, w, h, r);
        p.border_a * op * coverage((d + bw / 2.0).abs() - bw / 2.0)
    });
}

/// The device pictogram in a box of about `px` pixels, for a place centred on
/// (cx, cy) in pixels: drawn an odd or even number of pixels wide and tall so it
/// sits right on it.
pub(crate) fn pictogram(kind: Kind, px: usize, cx: f32, cy: f32) -> Mask {
    let par = |c: f32| (c * 2.0).round().rem_euclid(2.0) as usize;
    crate::pictogram::mask(kind, px as f64 * 0.95, par(cx), par(cy))
}

/// The ring: a dark disc, a light track, the level as an arc from the top,
/// clockwise, the pictogram inside, a green bolt badge while charging and a
/// soft glow for the pulse. `size` pixels square, top-left at (x, y).
#[allow(clippy::too_many_arguments)]
fn ring(c: &mut Canvas, x: f32, y: f32, size: f32, kind: Kind, level: u8, col: Rgb, charging: bool, glow: f32, op: f32) {
    let u = size / 28.0;
    let (cx, cy) = (x + 14.0 * u, y + 14.0 * u);
    let (r, sw) = (11.0 * u, 3.0 * u);
    if glow > 0.0 {
        pulse_glow(c, x, y, size, col, glow, op);
    }
    let reach = r + sw;
    let dist = |px: f32, py: f32| (px - cx).hypot(py - cy);
    c.paint(cx - reach, cy - reach, cx + reach, cy + reach, BLACK, |px, py| 0.25 * op * coverage(dist(px, py) - r));
    c.paint(cx - reach, cy - reach, cx + reach, cy + reach, WHITE, |px, py| 0.2 * op * coverage((dist(px, py) - r).abs() - sw / 2.0));
    if level > 0 {
        let sweep = (level.min(100) as f32 / 100.0) * std::f32::consts::TAU;
        c.paint(cx - reach, cy - reach, cx + reach, cy + reach, col, |px, py| {
            op * coverage(arc_dist(px - cx, py - cy, r, sw, sweep))
        });
    }
    let gpx = (12.5 * u).round().max(6.0) as usize;
    let g = pictogram(kind, gpx, cx, cy);
    c.mask(&g, (cx - g.w as f32 / 2.0).round() as i32, (cy - g.h as f32 / 2.0).round() as i32, col, op, usize::MAX);
    if charging {
        let (bx, by) = (x + 23.0 * u, y + 23.0 * u);
        let (outer, inner) = (6.5 * u, 4.7 * u);
        c.paint(bx - outer - 1.0, by - outer - 1.0, bx + outer + 1.0, by + outer + 1.0, rgb(BADGE_RING), |px, py| {
            op * coverage((px - bx).hypot(py - by) - outer)
        });
        let green = rgb(tone_rgb(crate::overlay_model::Tone::Charging));
        c.paint(bx - outer, by - outer, bx + outer, by + outer, green, |px, py| op * coverage((px - bx).hypot(py - by) - inner));
        // The bolt, 7.4 units tall, in the middle of the badge.
        let h = 7.4 * u;
        let (ox, oy) = (bx - h * 0.3, by - h / 2.0);
        let (ix, iy) = (ox.floor(), oy.floor());
        let m = Bolt::new((ox - ix) as f64, (oy - iy) as f64, h as f64).mask((h * 0.6).ceil() as usize + 2, h.ceil() as usize + 2);
        c.mask(&m, ix as i32, iy as i32, rgb(BOLT_INK), op, usize::MAX);
    }
}

/// The pulse: a soft light around the ring (outside it only), as a CSS
/// drop-shadow in the ring's colour. The ring is `size` pixels, top-left at (x, y).
fn pulse_glow<T: Target>(t: &mut T, x: f32, y: f32, size: f32, col: Rgb, glow: f32, op: f32) {
    let u = size / 28.0;
    let (cx, cy) = (x + 14.0 * u, y + 14.0 * u);
    let edge = 11.0 * u + 1.5 * u;
    let sigma = (2.0 + 4.0 * glow) * u;
    let reach = edge + sigma * 2.5;
    fill_with(t, cx - reach, cy - reach, cx + reach, cy + reach, col, |px, py| {
        let d = (px - cx).hypot(py - cy) - edge;
        let fade = (d + 0.5).clamp(0.0, 1.0);
        0.6 * glow * op * fade * (-(d.max(0.0) / sigma).powi(2)).exp()
    });
}

fn bar<T: Target>(t: &mut T, x: f32, y: f32, w: f32, h: f32, col: Rgb, a: f32) {
    fill_with(t, x, y, x + w, y + h, col, |px, py| a * coverage(rrect(px, py, x, y, w, h, h / 2.0)));
}

/// Distance from (px, py) to the segment a-b.
fn segment(px: f32, py: f32, a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let t = (((px - a.0) * dx + (py - a.1) * dy) / (dx * dx + dy * dy).max(1e-6)).clamp(0.0, 1.0);
    (px - a.0 - t * dx).hypot(py - a.1 - t * dy)
}

/// The plug in the charge reminder's title, as its outline is drawn
/// everywhere else in the app: `size` pixels square, top-left at (x, y).
fn plug<T: Target>(t: &mut T, x: f32, y: f32, size: f32, col: Rgb, op: f32) {
    let u = size / 24.0;
    let half = (1.0 * u).max(0.6);
    let p = |a: f32, b: f32| (x + a * u, y + b * u);
    let lines = [
        (p(9.0, 3.0), p(9.0, 8.0)),
        (p(15.0, 3.0), p(15.0, 8.0)),
        (p(6.5, 8.0), p(17.5, 8.0)),
        (p(6.5, 8.0), p(6.5, 11.0)),
        (p(17.5, 8.0), p(17.5, 11.0)),
        (p(12.0, 16.5), p(12.0, 21.0)),
    ];
    let (cx, cy, r) = (x + 12.0 * u, y + 11.0 * u, 5.5 * u);
    fill_with(t, x, y, x + size, y + size, col, |px, py| {
        let mut d = lines.iter().map(|&(a, b)| segment(px, py, a, b)).fold(f32::MAX, f32::min);
        if py >= cy {
            d = d.min(((px - cx).hypot(py - cy) - r).abs());
        }
        op * coverage(d - half)
    });
}

/// Where an alert card's ring goes, from the card's top-left: (x, y, size).
fn card_ring(h: f32, s: f32) -> (f32, f32, f32) {
    let rs = (46.0 * s).round();
    ((12.0 * s).round(), ((h - rs) / 2.0).round(), rs)
}

/// Where a minimal alert's ring goes, from its top-left.
fn pill_ring(s: f32) -> (f32, f32, f32) {
    ((7.0 * s).round(), (7.0 * s).round(), (42.0 * s).round())
}

/// The 10-second line of a `w` x `h` card, from its top-left: (x, y, w, h).
fn card_bar(w: f32, h: f32, s: f32) -> (f32, f32, f32, f32) {
    let bh = (2.0 * s).round().max(2.0);
    ((14.0 * s).round(), h - (5.0 * s).round() - bh, w - (28.0 * s).round(), bh)
}

// ------------------------------------------------------------------ layout

/// Text that fits in `max_w` pixels, cut with "…" if needed.
pub(crate) fn fit(t: &mut dyn Text, s: &str, px: f32, weight: u16, max_w: f32) -> Mask {
    fit_text(t, s, px, weight, max_w).1
}

/// `fit`, with the text that was kept.
pub(crate) fn fit_text(t: &mut dyn Text, s: &str, px: f32, weight: u16, max_w: f32) -> (String, Mask) {
    let m = t.text(s, px, weight);
    if (m.w as f32) <= max_w {
        return (s.to_string(), m);
    }
    let chars: Vec<char> = s.chars().collect();
    for n in (1..chars.len()).rev() {
        let cut: String = chars[..n].iter().collect::<String>().trim_end().to_string() + "\u{2026}";
        let m = t.text(&cut, px, weight);
        if (m.w as f32) <= max_w {
            return (cut, m);
        }
    }
    ("\u{2026}".to_string(), t.text("\u{2026}", px, weight))
}

enum Block {
    /// Detailed alert: ring, name and level, time left, the 10-second line.
    Card { item: Item, title: Mask, sub: Mask, w: f32, h: f32 },
    /// Minimal alert: ring and level.
    Pill { item: Item, pct: Mask, w: f32, h: f32 },
    /// Minimal, always on: rings in a row, each level below its ring.
    Row { items: Vec<(Item, Mask)>, w: f32, h: f32 },
    /// Detailed, always on: one line per device.
    List { rows: Vec<(Item, Mask, Mask, Mask)>, w: f32, h: f32, row_h: f32 },
    /// The charge reminder: a title, then each device to plug in (name, time
    /// left, level), and the 10-second line. The same in both styles.
    Reminder { item: Item, head: Mask, rows: Vec<(Row, Mask, Mask, Mask)>, w: f32, h: f32, row_h: f32 },
}

impl Block {
    fn size(&self) -> (f32, f32) {
        match self {
            Block::Card { w, h, .. }
            | Block::Pill { w, h, .. }
            | Block::Row { w, h, .. }
            | Block::List { w, h, .. }
            | Block::Reminder { w, h, .. } => (*w, *h),
        }
    }

    fn slide(&self) -> f32 {
        match self {
            Block::Card { item, .. } | Block::Pill { item, .. } | Block::Reminder { item, .. } => item.slide,
            _ => 1.0,
        }
    }
}

/// Sizes of the charge reminder's card, at 100% scale (from the design).
const REMIND_W: f32 = 356.0;
const REMIND_RING: f32 = 34.0;
const REMIND_ICON: f32 = 19.0;

/// The charge reminder's card.
fn reminder(it: &Item, s: f32, t: &mut dyn Text) -> Block {
    let px = |v: f32| (v * s).round();
    let w = px(REMIND_W);
    let head = fit(t, &it.title, 16.5 * s, 600, w - px(16.0) * 2.0 - px(REMIND_ICON) - px(9.0));
    let pcts: Vec<Mask> = it.rows.iter().map(|r| t.text(&r.pct, 17.0 * s, 700)).collect();
    let pct_w = pcts.iter().map(|m| m.w).max().unwrap_or(0) as f32;
    let room = w - px(16.0) * 2.0 - px(REMIND_RING) - px(12.0) * 2.0 - pct_w;
    let rows: Vec<(Row, Mask, Mask, Mask)> = it
        .rows
        .iter()
        .zip(pcts)
        .map(|(r, pct)| (r.clone(), fit(t, &r.name, 15.5 * s, 600, room), fit(t, &r.sub, 13.5 * s, 400, room), pct))
        .collect();
    let text_h = rows.iter().map(|(_, n, sb, _)| n.h + sb.h).max().unwrap_or(0) as f32 + px(2.0);
    let row_h = px(6.0) * 2.0 + px(REMIND_RING).max(text_h);
    let head_h = (head.h as f32).max(px(REMIND_ICON));
    let h = px(14.0) + head_h + px(10.0) + row_h * rows.len() as f32 + px(18.0);
    Block::Reminder { item: it.clone(), head, rows, w, h, row_h }
}

fn build(style: Style, when: When, items: &[Item], s: f32, t: &mut dyn Text) -> Vec<Block> {
    // The charge reminder comes first, nearest the corner, in every view.
    let (notes, items): (Vec<&Item>, Vec<&Item>) = items.iter().partition(|it| !it.rows.is_empty());
    let items: Vec<Item> = items.into_iter().cloned().collect();
    let mut blocks: Vec<Block> = notes.into_iter().map(|it| reminder(it, s, t)).collect();
    blocks.extend(build_view(style, when, &items, s, t));
    blocks
}

fn build_view(style: Style, when: When, items: &[Item], s: f32, t: &mut dyn Text) -> Vec<Block> {
    let px = |v: f32| (v * s).round();
    match (when, style) {
        (When::Alert, Style::Detailed) => items
            .iter()
            .map(|it| {
                let title = t.text(&it.title, 19.0 * s, 600);
                let sub = fit(t, &it.sub, 14.5 * s, 400, px(320.0));
                let text_w = title.w.max(sub.w) as f32;
                let text_h = title.h as f32 + px(3.0) + sub.h as f32;
                let content = px(46.0).max(text_h);
                Block::Card { item: it.clone(), w: px(12.0) + px(46.0) + px(14.0) + text_w + px(18.0), h: content + px(24.0), title, sub }
            })
            .collect(),
        (When::Alert, Style::Minimal) => items
            .iter()
            .map(|it| {
                let pct = t.text(&it.pct, 22.0 * s, 700);
                Block::Pill { item: it.clone(), w: px(7.0) + px(42.0) + px(10.0) + pct.w as f32 + px(16.0), h: px(42.0) + px(14.0), pct }
            })
            .collect(),
        (When::Always, Style::Minimal) => {
            if items.is_empty() {
                return Vec::new();
            }
            let cells: Vec<(Item, Mask)> = items.iter().map(|it| (it.clone(), t.text(&it.pct, 11.5 * s, 700))).collect();
            let text_h = cells.iter().map(|(_, m)| m.h).max().unwrap_or(0) as f32;
            let cell_w: f32 = cells.iter().map(|(_, m)| px(34.0).max(m.w as f32)).sum();
            let w = px(12.0) * 2.0 + cell_w + px(12.0) * (cells.len() as f32 - 1.0);
            let h = px(8.0) * 2.0 + px(34.0) + px(2.0) + text_h;
            vec![Block::Row { items: cells, w, h }]
        }
        (When::Always, Style::Detailed) => {
            if items.is_empty() {
                return Vec::new();
            }
            let pct_w = items.iter().map(|it| t.text(&it.pct, 17.0 * s, 700).w).max().unwrap_or(0) as f32;
            let w = px(260.0);
            // Room for the name and second line: card padding, row padding, ring, two gaps, the percentage.
            let text_room = w - px(6.0) * 2.0 - px(9.0) * 2.0 - px(32.0) - px(11.0) * 2.0 - pct_w;
            let rows: Vec<(Item, Mask, Mask, Mask)> = items
                .iter()
                .map(|it| {
                    let name = fit(t, &it.title, 15.0 * s, 600, text_room);
                    let sub = fit(t, &it.sub, 12.5 * s, 400, text_room);
                    let pct = t.text(&it.pct, 17.0 * s, 700);
                    (it.clone(), name, sub, pct)
                })
                .collect();
            let text_h = rows.iter().map(|(_, n, sb, _)| n.h + sb.h).max().unwrap_or(0) as f32 + px(1.0);
            let row_h = px(7.0) * 2.0 + px(32.0).max(text_h);
            let h = px(6.0) * 2.0 + row_h * rows.len() as f32;
            vec![Block::List { rows, w, h, row_h }]
        }
    }
}

fn draw(c: &mut Canvas, b: &Block, x: f32, y: f32, s: f32, op: f32) {
    let px = |v: f32| (v * s).round();
    match b {
        Block::Card { item, title, sub, w, h } => {
            panel(c, x, y, *w, *h, &CARD_PANEL, s, op);
            let col = rgb(tone_rgb(item.tone));
            let (rx, ry, rs) = card_ring(*h, s);
            ring(c, x + rx, y + ry, rs, item.kind, item.level, col, item.charging, item.glow, op);
            let tx = (x + rx + rs + px(14.0)).round() as i32;
            let text_h = title.h as f32 + px(3.0) + sub.h as f32;
            let ty = (y + (h - text_h) / 2.0).round();
            c.mask(title, tx, ty as i32, col, op, usize::MAX);
            c.mask(sub, tx, (ty + title.h as f32 + px(3.0)) as i32, rgb(SUB), op, usize::MAX);
            if let Some(p) = item.progress {
                let (bx, by, bw, bh) = card_bar(*w, *h, s);
                let (bx, by) = (x + bx, y + by);
                bar(c, bx, by, bw, bh, WHITE, 0.12 * op);
                if p > 0.0 {
                    bar(c, bx, by, (bw * p).max(bh), bh, col, op);
                }
            }
        }
        Block::Pill { item, pct, w, h } => {
            panel(c, x, y, *w, *h, &PILL_PANEL, s, op);
            let col = rgb(tone_rgb(item.tone));
            let (rx, ry, rs) = pill_ring(s);
            ring(c, x + rx, y + ry, rs, item.kind, item.level, col, item.charging, item.glow, op);
            let ty = (y + (h - pct.h as f32) / 2.0).round() as i32;
            c.mask(pct, (x + rx + rs + px(10.0)) as i32, ty, col, op, usize::MAX);
        }
        Block::Row { items, w, h } => {
            panel(c, x, y, *w, *h, &BAR_PANEL, s, op);
            let rs = px(34.0);
            let mut cx = x + px(12.0);
            for (item, pct) in items {
                let col = rgb(tone_rgb(item.tone));
                let cw = rs.max(pct.w as f32);
                ring(c, (cx + (cw - rs) / 2.0).round(), y + px(8.0), rs, item.kind, item.level, col, item.charging, item.glow, op);
                c.mask(pct, (cx + (cw - pct.w as f32) / 2.0).round() as i32, (y + px(8.0) + rs + px(2.0)) as i32, col, op, usize::MAX);
                cx += cw + px(12.0);
            }
        }
        Block::List { rows, w, h, row_h } => {
            panel(c, x, y, *w, *h, &LIST_PANEL, s, op);
            let rs = px(32.0);
            for (i, (item, name, sub, pct)) in rows.iter().enumerate() {
                let col = rgb(tone_rgb(item.tone));
                let ry = y + px(6.0) + row_h * i as f32;
                let rx = x + px(6.0) + px(9.0);
                ring(c, rx, (ry + (row_h - rs) / 2.0).round(), rs, item.kind, item.level, col, item.charging, item.glow, op);
                let tx = (rx + rs + px(11.0)) as i32;
                let text_h = name.h as f32 + px(1.0) + sub.h as f32;
                let ty = (ry + (row_h - text_h) / 2.0).round();
                c.mask(name, tx, ty as i32, WHITE, op, usize::MAX);
                c.mask(sub, tx, (ty + name.h as f32 + px(1.0)) as i32, rgb(SUB_LIST), op, usize::MAX);
                let right = x + w - px(6.0) - px(9.0);
                c.mask(pct, (right - pct.w as f32).round() as i32, (ry + (row_h - pct.h as f32) / 2.0).round() as i32, col, op, usize::MAX);
            }
        }
        Block::Reminder { item, head, rows, w, h, row_h } => {
            panel(c, x, y, *w, *h, &CARD_PANEL, s, op);
            let accent = rgb(tone_rgb(item.tone));
            let (lx, top) = (x + px(16.0), y + px(14.0));
            let (icon, head_h) = (px(REMIND_ICON), (head.h as f32).max(px(REMIND_ICON)));
            plug(c, lx, (top + (head_h - icon) / 2.0).round(), icon, accent, op);
            let hy = (top + (head_h - head.h as f32) / 2.0).round() as i32;
            c.mask(head, (lx + icon + px(9.0)) as i32, hy, WHITE, op, usize::MAX);
            let rs = px(REMIND_RING);
            let mut ry = top + head_h + px(10.0);
            for (row, name, sub, pct) in rows {
                let col = rgb(tone_rgb(row.tone));
                ring(c, lx, (ry + (row_h - rs) / 2.0).round(), rs, row.kind, row.level, col, false, 0.0, op);
                let tx = (lx + rs + px(12.0)) as i32;
                let text_h = name.h as f32 + px(2.0) + sub.h as f32;
                let ty = (ry + (row_h - text_h) / 2.0).round();
                c.mask(name, tx, ty as i32, WHITE, op, usize::MAX);
                c.mask(sub, tx, (ty + name.h as f32 + px(2.0)) as i32, rgb(SUB), op, usize::MAX);
                let right = x + w - px(16.0);
                c.mask(pct, (right - pct.w as f32).round() as i32, (ry + (row_h - pct.h as f32) / 2.0).round() as i32, col, op, usize::MAX);
                ry += row_h;
            }
            if let Some(p) = item.progress {
                let (bx, by, bw, bh) = card_bar(*w, *h, s);
                let (bx, by) = (x + bx, y + by);
                bar(c, bx, by, bw, bh, WHITE, 0.12 * op);
                if p > 0.0 {
                    bar(c, bx, by, (bw * p).max(bh), bh, accent, op);
                }
            }
        }
    }
}

/// A drawn overlay. The window goes so that the content (cards without
/// their shadow) sits in the corner; the picture has room around it for the
/// shadows and the slide.
pub struct Frame {
    pub picture: Picture,
    /// Where the content starts in the picture, and its size.
    pub content: (i32, i32, i32, i32),
}

/// Room around the content for shadows and the slide, at 100% scale.
pub const PAD: f32 = 48.0;
/// How far an alert slides in from the edge, at 100% scale.
const SLIDE: f32 = 30.0;
/// Space between stacked alerts, at 100% scale.
const GAP: f32 = 10.0;

/// Draw `items` in `style`; alerts stack from the corner outwards. `scale`
/// is the screen's scale times the chosen size. None when there's nothing to show.
pub fn render(style: Style, when: When, items: &[Item], corner: Corner, scale: f32, t: &mut dyn Text) -> Option<Frame> {
    let blocks = build(style, when, items, scale, t);
    if blocks.is_empty() {
        return None;
    }
    let gap = (GAP * scale).round();
    let cw = blocks.iter().map(|b| b.size().0).fold(0.0, f32::max).ceil();
    let ch = (blocks.iter().map(|b| b.size().1).sum::<f32>() + gap * (blocks.len() as f32 - 1.0)).ceil();
    let pad = (PAD * scale).round();
    let mut c = Canvas::new((cw + 2.0 * pad) as usize, (ch + 2.0 * pad) as usize);
    // Nearest the corner first.
    let mut y = if corner.top() { pad } else { pad + ch };
    for b in &blocks {
        let (w, h) = b.size();
        let slid = b.slide();
        let shift = (1.0 - slid) * SLIDE * scale;
        let x = if corner.left() { pad - shift } else { pad + cw - w + shift };
        let top = if corner.top() { y } else { y - h };
        draw(&mut c, b, x.round(), top, scale, slid);
        if corner.top() {
            y += h + gap;
        } else {
            y -= h + gap;
        }
    }
    Some(Frame { picture: c.picture(), content: (pad as i32, pad as i32, cw as i32, ch as i32) })
}

/// A card drawn once, with room around it for its shadow: everything but
/// the slide, the pulse and the 10-second line's fill.
struct Layer {
    /// What it was drawn for: the card with its moving parts at rest (or
    /// the whole always-on view), the style, the view and the scale.
    key: (Vec<Item>, Style, When, u32),
    pic: Picture,
    pad: f32,
    w: f32,
    h: f32,
    ring: (f32, f32, f32),
    bar: Option<(f32, f32, f32, f32)>,
    used: bool,
}

/// Draws the overlay, keeping cards from one frame to the next.
#[derive(Default)]
pub struct Painter {
    layers: Vec<Layer>,
}

/// The card's moving parts at rest: the key its drawing is kept under.
fn at_rest(it: &Item) -> Item {
    Item { progress: it.progress.map(|_| 0.0), glow: 0.0, slide: 1.0, ..it.clone() }
}

impl Painter {
    /// The layer drawn for `key`, drawn now if there's none yet.
    fn pick(&mut self, key: (Vec<Item>, Style, When, u32), scale: f32, t: &mut dyn Text) -> usize {
        let i = match self.layers.iter().position(|l| l.key == key) {
            Some(i) => i,
            None => {
                self.layers.push(layer(key, scale, t));
                self.layers.len() - 1
            }
        };
        self.layers[i].used = true;
        i
    }

    /// Same picture as `render`, put together from cards drawn once. The
    /// always-on view is one card (it only changes with a level or a pulse).
    pub fn render(&mut self, style: Style, when: When, items: &[Item], corner: Corner, scale: f32, t: &mut dyn Text) -> Option<Frame> {
        if items.is_empty() {
            self.layers.clear();
            return None;
        }
        for l in &mut self.layers {
            l.used = false;
        }
        let sk = scale.to_bits();
        let (notes, view): (Vec<&Item>, Vec<&Item>) = items.iter().partition(|it| !it.rows.is_empty());
        // Nearest the corner first: each card, and the item that moves it.
        let mut parts: Vec<(usize, Option<&Item>)> = Vec::with_capacity(items.len());
        for it in notes {
            parts.push((self.pick((vec![at_rest(it)], style, When::Alert, sk), scale, t), Some(it)));
        }
        match when {
            When::Alert => {
                for it in view {
                    parts.push((self.pick((vec![at_rest(it)], style, when, sk), scale, t), Some(it)));
                }
            }
            When::Always if !view.is_empty() => {
                let all: Vec<Item> = view.into_iter().cloned().collect();
                parts.push((self.pick((all, style, when, sk), scale, t), None));
            }
            When::Always => {}
        }
        let gap = (GAP * scale).round();
        let cw = parts.iter().map(|&(i, _)| self.layers[i].w).fold(0.0, f32::max).ceil();
        let ch = (parts.iter().map(|&(i, _)| self.layers[i].h).sum::<f32>() + gap * (parts.len() as f32 - 1.0)).ceil();
        let pad = (PAD * scale).round();
        let mut pic = Picture::new((cw + 2.0 * pad) as usize, (ch + 2.0 * pad) as usize);
        let mut y = if corner.top() { pad } else { pad + ch };
        for (i, it) in parts {
            let l = &self.layers[i];
            let slide = it.map_or(1.0, |it| it.slide);
            let shift = (1.0 - slide) * SLIDE * scale;
            let x = (if corner.left() { pad - shift } else { pad + cw - l.w + shift }).round();
            let top = if corner.top() { y } else { y - l.h };
            pic.blit(&l.pic, (x - l.pad) as i32, (top - l.pad) as i32, slide);
            if let Some(it) = it {
                let col = rgb(tone_rgb(it.tone));
                if let (Some(p), Some((bx, by, bw, bh))) = (it.progress, l.bar) {
                    if p > 0.0 {
                        bar(&mut pic, x + bx, top + by, (bw * p).max(bh), bh, col, slide);
                    }
                }
                if it.glow > 0.0 {
                    let (rx, ry, rs) = l.ring;
                    pulse_glow(&mut pic, x + rx, top + ry, rs, col, it.glow, slide);
                }
            }
            if corner.top() {
                y += l.h + gap;
            } else {
                y -= l.h + gap;
            }
        }
        // Cards that left the screen are let go.
        self.layers.retain(|l| l.used);
        Some(Frame { picture: pic, content: (pad as i32, pad as i32, cw as i32, ch as i32) })
    }
}

/// Draw one card at rest into its own picture.
fn layer(key: (Vec<Item>, Style, When, u32), s: f32, t: &mut dyn Text) -> Layer {
    let block = build(key.1, key.2, &key.0, s, t).pop().expect("one card per layer");
    let (w, h) = block.size();
    let pad = (PAD * s).round();
    let mut c = Canvas::new((w + 2.0 * pad).ceil() as usize, (h + 2.0 * pad).ceil() as usize);
    draw(&mut c, &block, pad, pad, s, 1.0);
    let timed = key.0.first().is_some_and(|it| it.progress.is_some());
    let (ring, bar) = match &block {
        Block::Card { .. } => (card_ring(h, s), timed.then(|| card_bar(w, h, s))),
        Block::Reminder { .. } => ((0.0, 0.0, 0.0), timed.then(|| card_bar(w, h, s))),
        Block::Pill { .. } => (pill_ring(s), None),
        Block::Row { .. } | Block::List { .. } => ((0.0, 0.0, 0.0), None),
    };
    Layer { key, pic: c.picture(), pad, w, h, ring, bar, used: true }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::overlay_model::{alert_item, always_items, Alert, Device, Settings, Tone};

    /// Stand-in text: a solid block as wide as the text would roughly be.
    pub struct Blocks;

    impl Text for Blocks {
        fn text(&mut self, s: &str, px: f32, _weight: u16) -> Mask {
            let (w, h) = (((s.chars().count() as f32) * px * 0.55).ceil() as usize, (px * 1.33).ceil() as usize);
            let mut a = vec![0u8; w * h];
            for y in h / 4..h * 3 / 4 {
                for x in 0..w {
                    a[y * w + x] = 255;
                }
            }
            Mask { w, h, a }
        }
    }

    pub fn sample_devices() -> Vec<Device> {
        let d = |key: &str, kind, name: &str, level, charging, left: Option<&str>| Device {
            key: key.into(),
            kind,
            name: name.into(),
            level: Some(level),
            charging,
            left: left.map(String::from),
            low: 20,
        };
        vec![
            d("h", Kind::Headset, "Arctis Nova 5", 80, false, Some("About 14 h left")),
            d("m", Kind::Mouse, "PRO Wireless", 18, false, Some("About 40 min left")),
            d("c", Kind::Controller, "Xbox Wireless Controller", 61, true, None),
        ]
    }

    #[test]
    fn an_arc_has_smooth_ends() {
        use std::f32::consts::{PI, TAU};
        // Half way round, from the top to the bottom, clockwise.
        assert!(arc_dist(20.0, 0.0, 20.0, 4.0, PI) < 0.0, "right side drawn");
        assert!(arc_dist(-20.0, 0.0, 20.0, 4.0, PI) > 1.0, "left side empty");
        // The end fades over a pixel instead of stopping dead.
        let at = |x: f32| coverage(arc_dist(x, 20.0, 20.0, 4.0, PI));
        assert_eq!((at(1.0), at(-1.0)), (1.0, 0.0));
        assert!(at(0.25) > 0.6 && at(0.25) < 1.0 && at(-0.25) > 0.0 && at(-0.25) < 0.4);
        assert!(arc_dist(-0.5, -20.0, 20.0, 4.0, TAU) < 0.0, "a full ring has no gap");
    }

    #[test]
    fn cleartype_coverage() {
        // Dark text on a light card: each channel's coverage from how far it moved.
        let fg = [0x1a, 0x1a, 0x1a];
        let bg = [0xf3, 0xf3, 0xf3];
        let out = [[0xf3, 0xf3, 0xf3], [0x1a, 0x1a, 0x1a], [0x86, 0x50, 0xf3]];
        let l = Lcd::from_drawn(3, 1, out.into_iter(), fg, bg);
        assert_eq!(l.a[0], [0, 0, 0]);
        assert_eq!(l.a[1], [255, 255, 255]);
        assert_eq!(l.a[2][2], 0);
        assert!(l.a[2][0] > 100 && l.a[2][0] < 160 && l.a[2][1] > 180);
        // Blue text on blue: the blue channel can't tell, so it takes the others' mean.
        let l = Lcd::from_drawn(1, 1, [[128, 128, 200]].into_iter(), [255, 255, 200], [0, 0, 200]);
        assert_eq!(l.a[0], [128, 128, 128]);

        // Drawn back on the same background it gives what Windows drew.
        let mut pic = Picture::new(3, 1);
        for x in 0..3 {
            pic.blend(x, 0, rgb(bg), 1.0);
        }
        let l = Lcd::from_drawn(3, 1, out.into_iter(), fg, bg);
        pic.lcd(&l, 0, 0, rgb(fg));
        for (x, o) in out.iter().enumerate() {
            let got = pic.rgb_at(x, 0);
            assert!(got.iter().zip(o).all(|(g, o)| (*g as i32 - *o as i32).abs() <= 2), "{got:?} vs {o:?}");
        }
    }

    #[test]
    fn rounded_rect_distance() {
        assert!(rrect(50.0, 20.0, 0.0, 0.0, 100.0, 40.0, 10.0) < -15.0);
        assert!((rrect(100.0, 20.0, 0.0, 0.0, 100.0, 40.0, 10.0)).abs() < 1e-4);
        assert!(rrect(0.5, 0.5, 0.0, 0.0, 100.0, 40.0, 10.0) > 0.0, "corner is cut");
        assert!((erfc(0.0) - 1.0).abs() < 1e-3 && erfc(3.0) < 1e-4 && (erfc(-3.0) - 2.0).abs() < 1e-4);
    }

    #[test]
    fn ring_shows_the_level_clockwise_from_the_top() {
        let mut c = Canvas::new(56, 56);
        ring(&mut c, 0.0, 0.0, 56.0, Kind::Mouse, 25, WHITE, false, 0.0, 1.0);
        // u = 2: radius 22 around (28, 28). A quarter: top to the right side.
        let at = |c: &Canvas, x: usize, y: usize| c.px[y * c.w + x];
        let right = at(&c, 28 + 22, 28 - 6); // just before 90 degrees
        let left = at(&c, 28 - 22, 28); // 270 degrees: track only
        assert!(right[0] > 0.9, "arc drawn at the right: {right:?}");
        assert!(left[0] < 0.3, "only the faint track on the left: {left:?}");
        // The track is there all around.
        assert!(left[3] > 0.2);
    }

    #[test]
    fn every_style_renders_and_stays_in_its_corner() {
        let devices = sample_devices();
        let s = Settings::default();
        let always = always_items(&devices, &s, |_| None);
        let alert = vec![alert_item(&devices[1], Alert::Orange, 2.0, 20)];
        for (style, when, items) in [
            (Style::Detailed, When::Alert, &alert),
            (Style::Minimal, When::Alert, &alert),
            (Style::Detailed, When::Always, &always),
            (Style::Minimal, When::Always, &always),
        ] {
            for scale in [1.0f32, 1.5] {
                let f = render(style, when, items, Corner::TopLeft, scale, &mut Blocks).expect("something to show");
                let (x, y, w, h) = f.content;
                assert!(w > 0 && h > 0);
                assert_eq!((f.picture.w as i32, f.picture.h as i32), (w + 2 * x, h + 2 * y));
                // The card is there, see-through, and the far corner of the picture is empty.
                let mid = f.picture.alpha_at((x + w / 2) as usize, (y + h / 2) as usize);
                assert!(mid > 0.4, "{style:?} {when:?}: {mid}");
                assert_eq!(f.picture.alpha_at(f.picture.w - 1, 0), 0.0);
            }
        }
        assert!(render(Style::Detailed, When::Always, &[], Corner::TopLeft, 1.0, &mut Blocks).is_none());
    }

    #[test]
    fn alerts_stack_from_the_corner() {
        let devices = sample_devices();
        let items = vec![alert_item(&devices[1], Alert::Orange, 3.0, 20), alert_item(&devices[0], Alert::Red, 3.0, 20)];
        let one = render(Style::Minimal, When::Alert, &items[..1], Corner::BottomRight, 1.0, &mut Blocks).unwrap();
        let two = render(Style::Minimal, When::Alert, &items, Corner::BottomRight, 1.0, &mut Blocks).unwrap();
        assert_eq!(two.content.3, one.content.3 * 2 + 10);
        assert_eq!(items[1].tone, Tone::Red);
    }

    #[test]
    fn long_text_is_cut() {
        let m = fit(&mut Blocks, "A very long device name that won't fit", 10.0, 400, 60.0);
        assert!(m.w <= 60);
    }

    #[test]
    fn premultiplied_output() {
        let mut c = Canvas::new(2, 1);
        c.blend(0, 0, [1.0, 0.5, 0.0], 0.5);
        let p = c.picture();
        assert_eq!(p.bgra[..4], [0, 64, 128, 128]);
        assert_eq!(p.bgra[4..], [0, 0, 0, 0]);
        // Faded as a whole onto an empty picture: half of everything.
        let mut out = Picture::new(2, 1);
        out.blit(&p, 0, 0, 0.5);
        assert_eq!(out.bgra[..4], [0, 32, 64, 64]);
        // Drawing on the 8-bit picture matches the float canvas.
        let mut q = Picture::new(1, 1);
        q.blend(0, 0, [1.0, 0.5, 0.0], 0.5);
        assert_eq!(q.bgra, p.bgra[..4]);
    }

    /// Largest difference between two pictures, in 0-255 steps.
    fn diff(a: &Picture, b: &Picture) -> u8 {
        assert_eq!((a.w, a.h), (b.w, b.h));
        a.bgra.iter().zip(&b.bgra).map(|(x, y)| x.abs_diff(*y)).max().unwrap_or(0)
    }

    #[test]
    fn kept_cards_look_the_same_as_drawing_everything() {
        let devices = sample_devices();
        let mut painter = Painter::default();
        for style in [Style::Detailed, Style::Minimal] {
            for corner in Corner::ALL {
                // Resting in place, the line partly counted down.
                let items = vec![alert_item(&devices[1], Alert::Orange, 4.0, 20), alert_item(&devices[0], Alert::Orange, 6.5, 20)];
                let whole = render(style, When::Alert, &items, corner, 1.25, &mut Blocks).unwrap();
                let kept = painter.render(style, When::Alert, &items, corner, 1.25, &mut Blocks).unwrap();
                assert_eq!(whole.content, kept.content);
                assert!(diff(&whole.picture, &kept.picture) <= 3, "{style:?} {corner:?}: {}", diff(&whole.picture, &kept.picture));
            }
        }
    }

    #[test]
    fn cards_are_drawn_once_and_let_go() {
        let devices = sample_devices();
        let mut painter = Painter::default();
        let mut text = Counting(0);
        for age in [0.1f32, 0.2, 1.0, 5.0, 9.8] {
            let items = vec![alert_item(&devices[1], Alert::Orange, age, 20), alert_item(&devices[0], Alert::Red, age, 20)];
            painter.render(Style::Detailed, When::Alert, &items, Corner::TopLeft, 1.0, &mut text).unwrap();
        }
        assert_eq!(painter.layers.len(), 2);
        assert_eq!(text.0, 4, "each card's two lines of text drawn once");
        let items = vec![alert_item(&devices[0], Alert::Red, 3.0, 20)];
        painter.render(Style::Detailed, When::Alert, &items, Corner::TopLeft, 1.0, &mut text).unwrap();
        assert_eq!(painter.layers.len(), 1, "the card that left is let go");
        // A new level is a new card.
        let mut d = devices[0].clone();
        d.level = Some(8);
        painter.render(Style::Detailed, When::Alert, &[alert_item(&d, Alert::Red, 3.5, 20)], Corner::TopLeft, 1.0, &mut text).unwrap();
        assert_eq!(painter.layers.len(), 1);
        assert_eq!(text.0, 6);
    }

    #[test]
    fn charge_reminder_card() {
        use crate::overlay_model::{reminder_devices, reminder_item};
        let devices = sample_devices();
        let list = reminder_devices(&devices, &Settings::default(), 90);
        let note = reminder_item(&list, 5.0).unwrap();
        // One card whatever the style, as tall as its rows, in front of the alerts.
        let one = render(Style::Minimal, When::Alert, std::slice::from_ref(&note), Corner::TopRight, 1.0, &mut Blocks).unwrap();
        let blocks = build(Style::Detailed, When::Alert, &[alert_item(&devices[1], Alert::Orange, 2.0, 20), note.clone()], 1.0, &mut Blocks);
        assert!(matches!(blocks[0], Block::Reminder { .. }) && matches!(blocks[1], Block::Card { .. }));
        let Block::Reminder { rows, w, h, row_h, .. } = &blocks[0] else { unreachable!() };
        assert_eq!((rows.len(), *w), (2, REMIND_W));
        assert!(*h > 2.0 * row_h && one.content.3 == h.ceil() as i32);
        // A long name is cut to fit next to the level.
        let mut long = note.clone();
        long.rows[0].name = "A very long device name that goes on and on and on".into();
        let Block::Reminder { rows, .. } = reminder(&long, 1.0, &mut Blocks) else { unreachable!() };
        assert!((rows[0].1.w as f32) < REMIND_W - 100.0);
        // Next to the always-on view: the card first, then the view.
        let always = always_items(&devices, &Settings::default(), |_| None);
        let both = build(Style::Minimal, When::Always, &[always, vec![note]].concat(), 1.0, &mut Blocks);
        assert_eq!(both.len(), 2);
        assert!(matches!(both[0], Block::Reminder { .. }) && matches!(both[1], Block::Row { .. }));
    }

    #[test]
    fn kept_reminder_looks_the_same() {
        use crate::overlay_model::{reminder_devices, reminder_item};
        let devices = sample_devices();
        let note = reminder_item(&reminder_devices(&devices, &Settings::default(), 90), 4.0).unwrap();
        let always = always_items(&devices, &Settings::default(), |_| None);
        let mut painter = Painter::default();
        for corner in Corner::ALL {
            for (when, items) in [
                (When::Alert, vec![note.clone(), alert_item(&devices[1], Alert::Orange, 4.0, 20)]),
                (When::Always, [vec![note.clone()], always.clone()].concat()),
            ] {
                let whole = render(Style::Detailed, when, &items, corner, 1.25, &mut Blocks).unwrap();
                let kept = painter.render(Style::Detailed, when, &items, corner, 1.25, &mut Blocks).unwrap();
                assert_eq!(whole.content, kept.content);
                assert!(diff(&whole.picture, &kept.picture) <= 3, "{when:?} {corner:?}: {}", diff(&whole.picture, &kept.picture));
            }
        }
    }

    /// Counts how many texts were drawn.
    struct Counting(usize);

    impl Text for Counting {
        fn text(&mut self, s: &str, px: f32, w: u16) -> Mask {
            self.0 += 1;
            Blocks.text(s, px, w)
        }
    }
}
