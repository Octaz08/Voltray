//! The device drawings: headset, mouse, controller, keyboard, earbuds, speaker
//! and "other", plus the charging bolt. The same ones on the taskbar, in the
//! window, in the panel and in the overlay.
//!
//! They aren't pictures scaled to size: each one is drawn for the size it's
//! shown at, with every edge on a whole pixel, and with fewer details when
//! there's no room for them (no buttons on a controller under 13 px, one-pixel
//! keys on a small keyboard). Scaling one drawing down would blur it.

use crate::icon::Mask;
use crate::model::Kind;
use std::cell::RefCell;
use std::collections::HashMap;

type Points = Vec<(f64, f64)>;

/// A device as closed outlines in pixels, inside `w` x `h` (whole pixels).
pub struct Drawing {
    pub w: usize,
    pub h: usize,
    /// Filled, one over the other.
    on: Vec<Points>,
    /// Then taken out: buttons, keys, the wheel.
    cut: Vec<Points>,
}

/// To the nearest whole number, halves up.
fn whole(v: f64) -> f64 {
    (v + 0.5).floor()
}

/// The nearest whole number that is odd or even like `par`, one less if it isn't:
/// a drawing as odd or even as its icon can sit exactly in the middle.
fn like(v: f64, par: usize) -> f64 {
    let v = whole(v);
    if v as i64 % 2 == (par % 2) as i64 {
        v
    } else {
        v - 1.0
    }
}

/// The nearest whole number that is odd or even like `par`, or just the nearest
/// one when it doesn't matter.
fn nearest(v: f64, par: Option<usize>) -> f64 {
    let a = whole(v);
    match par {
        Some(p) if a as i64 % 2 != (p % 2) as i64 => {
            if v > a {
                a + 1.0
            } else {
                a - 1.0
            }
        }
        _ => a,
    }
}

/// The nearest odd number, one more if it isn't.
fn odd(v: f64) -> f64 {
    (whole(v) as i64 | 1) as f64
}

/// An outline drawn with straight lines, quarter circles and curves.
#[derive(Default)]
struct Pen(Points);

impl Pen {
    fn at(x: f64, y: f64) -> Pen {
        Pen(vec![(x, y)])
    }

    fn line(mut self, x: f64, y: f64) -> Pen {
        self.0.push((x, y));
        self
    }

    /// Part of a circle, from angle `from` to `to` (0 = right, a quarter turn = down).
    fn arc(mut self, cx: f64, cy: f64, r: f64, from: f64, to: f64) -> Pen {
        // Never more than a hundredth of a pixel off at the sizes drawn here.
        let steps = ((to - from).abs() * (r.max(1.0) * 12.0).sqrt()).ceil().max(4.0) as usize;
        self.0.extend((0..=steps).map(|i| {
            let a = from + (to - from) * i as f64 / steps as f64;
            (cx + r * a.cos(), cy + r * a.sin())
        }));
        self
    }

    fn curve(mut self, b: (f64, f64), c: (f64, f64), d: (f64, f64)) -> Pen {
        let a = *self.0.last().expect("a curve starts somewhere");
        self.0.extend((1..=24).map(|i| {
            let t = i as f64 / 24.0;
            let u = 1.0 - t;
            let k = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
            (k[0] * a.0 + k[1] * b.0 + k[2] * c.0 + k[3] * d.0, k[0] * a.1 + k[1] * b.1 + k[2] * c.1 + k[3] * d.1)
        }));
        self
    }
}

const TURN: f64 = std::f64::consts::TAU;

fn circle(cx: f64, cy: f64, r: f64) -> Points {
    Pen::default().arc(cx, cy, r, 0.0, TURN).0
}

/// A box with one radius for its top corners and another for the bottom ones.
fn boxed(x: f64, y: f64, w: f64, h: f64, top: f64, bottom: f64) -> Points {
    let (r, b) = (x + w, y + h);
    Pen::default()
        .arc(x + top, y + top, top, TURN * 0.5, TURN * 0.75)
        .arc(r - top, y + top, top, TURN * 0.75, TURN)
        .arc(r - bottom, b - bottom, bottom, 0.0, TURN * 0.25)
        .arc(x + bottom, b - bottom, bottom, TURN * 0.25, TURN * 0.5)
        .0
}

fn rounded(x: f64, y: f64, w: f64, h: f64, r: f64) -> Points {
    let r = r.min(w / 2.0).min(h / 2.0);
    boxed(x, y, w, h, r, r)
}

fn square(x: f64, y: f64, w: f64, h: f64) -> Points {
    vec![(x, y), (x + w, y), (x + w, y + h), (x, y + h)]
}

/// The controller's outline, with its two grips, on a 100 x 70 grid.
fn gamepad(w: f64, h: f64) -> Points {
    let p = |x: f64, y: f64| (w * x / 100.0, h * y / 70.0);
    let to = |pen: Pen, (x, y): (f64, f64)| pen.line(x, y);
    let start = p(27.0, 0.0);
    let pen = to(Pen::at(start.0, start.1), p(73.0, 0.0)).curve(p(87.0, 0.0), p(93.0, 9.0), p(96.0, 26.0));
    let pen = to(pen, p(100.0, 52.0))
        .curve(p(101.5, 63.0), p(96.0, 70.0), p(89.0, 70.0))
        .curve(p(83.0, 70.0), p(79.0, 66.0), p(75.0, 59.0))
        .curve(p(72.0, 53.5), p(69.0, 52.0), p(64.0, 52.0));
    let pen = to(pen, p(36.0, 52.0))
        .curve(p(31.0, 52.0), p(28.0, 53.5), p(25.0, 59.0))
        .curve(p(21.0, 66.0), p(17.0, 70.0), p(11.0, 70.0))
        .curve(p(4.0, 70.0), p(-1.5, 63.0), p(0.0, 52.0));
    to(pen, p(4.0, 26.0)).curve(p(7.0, 9.0), p(13.0, 0.0), start).0
}

/// The D-pad: a cross `len` long, `thick` thick.
fn cross(cx: f64, cy: f64, len: f64, thick: f64) -> [Points; 2] {
    [square(cx - thick / 2.0, cy - len / 2.0, thick, len), square(cx - len / 2.0, cy - thick / 2.0, len, thick)]
}

/// The D-pad and two buttons.
fn buttons(w: f64, h: f64) -> Vec<Points> {
    if w < 14.0 {
        let mut cut = cross(3.5, 3.5, 3.0, 1.0).to_vec();
        cut.push(square(w - 3.0, 2.0, 1.0, 1.0));
        cut.push(square(w - 5.0, 4.0, 1.0, 1.0));
        return cut;
    }
    if w < 24.0 {
        let (y, a) = (whole(h * 0.42).max(3.0), whole(w * 0.3));
        let mut cut = cross(a + 0.5, y + 0.5, 3.0, 1.0).to_vec();
        cut.push(square(w - a, y - 1.0, 1.0, 1.0));
        cut.push(square(w - a - 2.0, y + 1.0, 1.0, 1.0));
        return cut;
    }
    let cy = h * 0.41;
    let mut cut = cross(w * 0.3, cy, w * 0.19, w * 0.058).to_vec();
    cut.push(circle(w * 0.755, cy - w * 0.05, w * 0.042));
    cut.push(circle(w * 0.655, cy + w * 0.05, w * 0.042));
    cut
}

/// A row of keys, then a shorter key on each side of the space bar.
fn keys(w: f64, h: f64) -> Vec<Points> {
    let mut cut = Vec::new();
    if w < 20.0 {
        let y1 = (h * 0.28).floor().max(1.0);
        let y2 = h - 1.0 - y1;
        let m = if w > 12.0 { 2.0 } else { 1.0 };
        let mut x = m;
        while x < w / 2.0 - 0.6 {
            cut.push(square(x, y1, 1.0, 1.0));
            cut.push(square(w - 1.0 - x, y1, 1.0, 1.0));
            x += 2.0;
        }
        cut.push(square(m, y2, 1.0, 1.0));
        cut.push(square(w - 1.0 - m, y2, 1.0, 1.0));
        let space = w - 2.0 * m - 4.0;
        if space > 0.0 {
            cut.push(square(m + 2.0, y2, space, 1.0));
        }
        return cut;
    }
    let small = w < 30.0;
    let snap = |v: f64| if small { whole(v) } else { v };
    let k = if small { 2.0 } else { w * 0.072 };
    let m = if small { whole(w * 0.16) } else { w * 0.145 };
    let step = (w - 2.0 * m - k) / 4.0;
    let y1 = snap(h * 0.24);
    let y2 = h - y1 - k;
    let r = if small { 0.4 } else { k * 0.3 };
    for i in [0.0, 1.0] {
        let x = snap(m + i * step);
        cut.push(rounded(x, y1, k, k, r));
        cut.push(rounded(w - k - x, y1, k, k, r));
    }
    cut.push(rounded((w - k) / 2.0, y1, k, k, r));
    cut.push(rounded(m, y2, k, k, r));
    cut.push(rounded(w - m - k, y2, k, k, r));
    let space = snap(m + step);
    cut.push(rounded(space, y2, w - 2.0 * space, k, r));
    cut
}

/// The device drawn about `size` pixels big: tall ones are `size` tall, wide
/// ones a little wider than `size`, so they all look the same size side by side.
/// Its width and height are odd or even like `wide` and `tall`, the room it
/// will be centred in, so it can sit exactly in the middle both ways.
pub fn draw(kind: Kind, size: f64, wide: usize, tall: usize) -> Drawing {
    let b = size;
    let fit = |v: f64| like(v, wide);
    let up = |v: f64| nearest(v, Some(tall));
    let (w, h, on, cut) = match kind {
        Kind::Headset => {
            let (w, h) = (fit(b), up(b * 0.96));
            let band = (b * 0.135).max(1.5);
            let (cw, ch) = (whole(w * 0.29).max(2.0), whole(h * 0.47));
            let (r, low) = (w / 2.0, h - ch / 2.0);
            let hoop = Pen::at(0.0, low)
                .arc(r, r, r, TURN * 0.5, TURN)
                .line(w, low)
                .line(w - band, low)
                .arc(r, r, r - band, TURN, TURN * 0.5)
                .line(band, low);
            (w, h, vec![hoop.0, rounded(0.0, h - ch, cw, ch, cw * 0.42), rounded(w - cw, h - ch, cw, ch, cw * 0.42)], vec![])
        }
        Kind::Mouse => {
            let (h, w) = (up(b), fit(b * 0.66));
            let wheel = if w % 2.0 == 1.0 { (2.0 * (b * 0.06).floor() + 1.0).max(1.0) } else { (2.0 * whole(b * 0.055)).max(2.0) };
            let (y, len) = (whole(h * 0.17).max(1.0), whole(h * 0.24).max(2.0));
            (w, h, vec![rounded(0.0, 0.0, w, h, w / 2.0)], vec![rounded((w - wheel) / 2.0, y, wheel, len, wheel / 2.0)])
        }
        Kind::Controller => {
            let w = fit(b * 1.08);
            let h = up(w * if w < 12.0 { 0.76 } else { 0.69 });
            (w, h, vec![gamepad(w, h)], if w >= 10.0 { buttons(w, h) } else { vec![] })
        }
        Kind::Keyboard => {
            let w = fit(b * 1.08);
            let h = up(w * 0.62);
            (w, h, vec![rounded(0.0, 0.0, w, h, (w * 0.14).max(1.5))], keys(w, h))
        }
        Kind::Earbuds => {
            let (w, h) = (fit(b * 1.04), up(b * 0.98));
            let gap = whole(w * 0.17).max(2.0);
            let gap = if (w - gap) % 2.0 == 1.0 { gap + 1.0 } else { gap };
            let d = (w - gap) / 2.0;
            let stem = if d < 4.0 {
                1.5
            } else if d < 9.0 {
                2.0
            } else {
                d * 0.36
            };
            let end = (stem / 2.0).min(if d < 9.0 { 0.8 } else { 99.0 });
            let r = d / 2.0;
            let on = vec![circle(r, r, r), boxed(d - stem, r, stem, h - r, 0.0, end), circle(w - r, r, r), boxed(w - d, r, stem, h - r, 0.0, end)];
            (w, h, on, vec![])
        }
        Kind::Speaker => {
            let (h, w) = (up(b), fit(b * 0.72));
            let (big, small) = if w % 2.0 == 1.0 {
                (odd(w * 0.52).max(3.0), odd(w * 0.2).max(1.0))
            } else {
                (2.0 * whole(w * 0.27).max(2.0), (2.0 * whole(w * 0.1)).max(2.0))
            };
            let (low, high) = (whole(w * 0.2).max(1.0), whole(h * 0.12).max(1.0));
            let cut = vec![circle(w / 2.0, h - low - big / 2.0, big / 2.0), circle(w / 2.0, high + small / 2.0, small / 2.0)];
            (w, h, vec![rounded(0.0, 0.0, w, h, (w * 0.2).max(1.5))], cut)
        }
        // A battery.
        Kind::Other => {
            let w = fit(b * 1.08);
            let h = up(w * 0.56);
            let (t, tip) = (if w < 18.0 { 1.0 } else { whole(w * 0.1) }, whole(w * 0.09).max(1.0));
            // From 21 px the tip stands off the body.
            let apart = w > 20.0;
            let body = w - tip - if apart { 1.0 } else { 0.0 };
            let end = if apart { rounded(body + 1.0, h * 0.28, tip, h * 0.44, tip * 0.6) } else { rounded(body - 1.0, h * 0.28, tip + 1.0, h * 0.44, tip * 0.6) };
            let on = vec![rounded(0.0, 0.0, body, h, (h * 0.28).max(1.5)), end];
            (w, h, on, vec![rounded(t, t, body - 2.0 * t, h - 2.0 * t, (h * 0.28 - t).max(0.5))])
        }
    };
    Drawing { w: w as usize, h: h as usize, on, cut }
}

/// Samples per pixel, across and down.
const N: usize = 8;

/// Which samples of a `w` x `h` pixel area are inside `outline`.
fn cover(outline: &Points, w: usize, h: usize, mut each: impl FnMut(usize)) {
    let mut xs: Vec<(f64, i32)> = Vec::new();
    for row in 0..h * N {
        let y = (row as f64 + 0.5) / N as f64;
        xs.clear();
        for (i, &(x0, y0)) in outline.iter().enumerate() {
            let (x1, y1) = outline[(i + 1) % outline.len()];
            if (y0 <= y) != (y1 <= y) {
                xs.push((x0 + (y - y0) / (y1 - y0) * (x1 - x0), if y1 > y0 { 1 } else { -1 }));
            }
        }
        xs.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut winding = 0;
        for pair in xs.windows(2) {
            winding += pair[0].1;
            if winding == 0 {
                continue;
            }
            let at = |x: f64| ((x * N as f64 - 0.5).ceil().max(0.0) as usize).min(w * N);
            (at(pair[0].0)..at(pair[1].0)).for_each(|s| each(row * w * N + s));
        }
    }
}

/// `on` without `cut`, as coverage.
pub fn paint(on: &[Points], cut: &[Points], w: usize, h: usize) -> Mask {
    let mut samples = vec![false; w * h * N * N];
    on.iter().for_each(|o| cover(o, w, h, |i| samples[i] = true));
    cut.iter().for_each(|o| cover(o, w, h, |i| samples[i] = false));
    let mut count = vec![0u32; w * h];
    for (i, _) in samples.iter().enumerate().filter(|(_, &s)| s) {
        count[i / (w * N) / N * w + i % (w * N) / N] += 1;
    }
    let all = (N * N) as u32;
    Mask { w, h, a: count.iter().map(|&c| ((c * 255 + all / 2) / all) as u8).collect() }
}

impl Drawing {
    pub fn mask(&self) -> Mask {
        paint(&self.on, &self.cut, self.w, self.h)
    }
}

/// The left and the right earbud apart, each in a mask as big as both together
/// (the same drawing as `mask` gives in one piece).
pub fn earbuds(size: f64, wide: usize, tall: usize) -> [Mask; 2] {
    let d = draw(Kind::Earbuds, size, wide, tall);
    [&d.on[..2], &d.on[2..]].map(|one| paint(one, &[], d.w, d.h))
}

thread_local! {
    /// Drawings already painted, by kind, size (in hundredths) and parity.
    static MASKS: RefCell<HashMap<(Kind, u32, usize, usize), Mask>> = RefCell::new(HashMap::new());
}

/// The device painted at `size` (see `draw`).
pub fn mask(kind: Kind, size: f64, wide: usize, tall: usize) -> Mask {
    let key = (kind, whole(size * 100.0) as u32, wide % 2, tall % 2);
    MASKS.with(|c| c.borrow_mut().entry(key).or_insert_with(|| draw(kind, size, wide, tall).mask()).clone())
}

/// The size of the biggest drawing that fits in `w` x `h` pixels, to be centred
/// `in_w` wide.
pub fn fit(kind: Kind, w: usize, h: usize, in_w: usize) -> f64 {
    let mut size = (w.max(h) * 2) as f64;
    while size > 4.0 {
        let d = draw(kind, size, in_w, h);
        if d.w <= w && d.h <= h {
            break;
        }
        size -= 0.25;
    }
    size
}

/// The charging bolt: 12 wide for 20 high.
const BOLT: [(f64, f64); 8] = [(9.5, 0.0), (5.5, 0.0), (0.0, 11.8), (5.0, 11.8), (2.5, 20.0), (4.0, 20.0), (12.0, 7.8), (7.2, 7.8)];

/// A charging bolt `h` pixels tall, 0.6 times as wide, its top-left corner at (x, y).
pub struct Bolt(Points);

impl Bolt {
    pub fn new(x: f64, y: f64, h: f64) -> Bolt {
        let k = h / 20.0;
        Bolt(BOLT.iter().map(|&(a, b)| (x + a * k, y + b * k)).collect())
    }

    pub fn mask(&self, w: usize, h: usize) -> Mask {
        paint(std::slice::from_ref(&self.0), &[], w, h)
    }

    /// Whether a point is on the bolt or less than `gap` pixels from it.
    pub fn near(&self, x: f64, y: f64, gap: f64) -> bool {
        let mut inside = false;
        for (i, &(x0, y0)) in self.0.iter().enumerate() {
            let (x1, y1) = self.0[(i + 1) % self.0.len()];
            let (dx, dy) = (x1 - x0, y1 - y0);
            let t = (((x - x0) * dx + (y - y0) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
            if (x - x0 - t * dx).hypot(y - y0 - t * dy) <= gap {
                return true;
            }
            if (y0 <= y) != (y1 <= y) && x < x0 + (y - y0) / dy * dx {
                inside = !inside;
            }
        }
        inside
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paints_what_is_covered() {
        let sq = |x: f64, y: f64| [square(x, y, 2.0, 2.0)];
        let m = paint(&sq(1.0, 1.0), &[], 4, 4);
        assert_eq!((m.at(0, 0), m.at(1, 1), m.at(2, 2), m.at(3, 3)), (0, 255, 255, 0));
        // Half a pixel across and down: a quarter covered.
        assert_eq!(paint(&sq(0.5, 0.5), &[], 2, 2).at(0, 0), 64);
        // One over the other counts once, and a cut takes it all out.
        let m = paint(&[square(0.0, 0.0, 2.0, 2.0), square(1.0, 0.0, 2.0, 2.0)], &sq(1.0, 1.0), 3, 2);
        assert_eq!(m.a, [255, 255, 255, 255, 0, 0]);
    }

    #[test]
    fn devices_sit_exactly_in_the_middle() {
        for kind in Kind::ALL {
            for size in 7..=64 {
                for (wide, tall) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
                    let d = draw(kind, size as f64, wide, tall);
                    assert_eq!((d.w % 2, d.h % 2), (wide, tall), "{kind:?} at {size}: no half pixel left over");
                    let m = d.mask();
                    let (row, col) = (|y: usize| (0..m.w).any(|x| m.at(x, y) > 0), |x: usize| (0..m.h).any(|y| m.at(x, y) > 0));
                    assert!(row(0) && row(m.h - 1) && col(0) && col(m.w - 1), "{kind:?} at {size} reaches all four edges");
                    // The controller's buttons and the battery's tip have a side.
                    if matches!(kind, Kind::Controller | Kind::Other) {
                        continue;
                    }
                    let worst = (0..m.a.len()).map(|i| m.a[i].abs_diff(m.at(m.w - 1 - i % m.w, i / m.w))).max().unwrap();
                    assert!(worst <= 8, "{kind:?} at {size}: both sides the same ({worst})");
                }
            }
        }
    }

    #[test]
    fn each_earbud_on_its_side() {
        let [l, r] = earbuds(14.0, 0, 1);
        let both = mask(Kind::Earbuds, 14.0, 0, 1);
        assert_eq!((l.w, l.h), (both.w, both.h));
        for i in 0..both.a.len() {
            assert_eq!(l.a[i].max(r.a[i]), both.a[i]);
            assert!(if i % l.w < l.w / 2 { r.a[i] == 0 } else { l.a[i] == 0 });
        }
    }

    #[test]
    fn small_ones_keep_only_what_can_be_seen() {
        assert!(draw(Kind::Controller, 8.0, 0, 0).cut.is_empty());
        assert!(!draw(Kind::Controller, 10.0, 0, 0).cut.is_empty());
        // A mouse wheel and one-pixel keys, exactly on the pixels.
        let m = mask(Kind::Mouse, 14.0, 0, 0);
        assert!((0..m.h).any(|y| m.at(m.w / 2, y) == 0 && m.at(m.w / 2 - 1, y) == 0), "the wheel");
        let k = mask(Kind::Keyboard, 14.0, 0, 0);
        assert_eq!((k.at(2, 2), k.at(3, 2), k.at(4, 2)), (0, 255, 0));
    }

    #[test]
    fn fits_the_room_it_gets() {
        for kind in Kind::ALL {
            for (w, h) in [(16, 10), (16, 7), (20, 14), (32, 20)] {
                let m = mask(kind, fit(kind, w, h, 0), 0, h);
                assert!(m.w <= w && m.h <= h, "{kind:?} in {w}x{h}: {}x{}", m.w, m.h);
                assert!(m.w + 2 >= w || m.h + 1 >= h, "{kind:?} fills {w}x{h}: {}x{}", m.w, m.h);
            }
        }
    }

    #[test]
    fn the_bolt_fills_its_corner() {
        let b = Bolt::new(8.0, 0.0, 20.0);
        let m = b.mask(20, 20);
        assert_eq!((m.at(14, 9), m.at(8, 0), m.at(19, 19)), (255, 0, 0));
        assert!(m.at(19, 7) > 0 && m.at(11, 19) > 0, "to the right edge and the bottom");
        assert!(b.near(14.0, 10.0, 0.0) && b.near(20.5, 7.8, 1.0) && !b.near(20.0, 19.0, 3.0));
    }
}
