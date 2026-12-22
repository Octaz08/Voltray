//! Voltray's logo at small sizes: a V whose right side is a lightning bolt,
//! black on a yellow rounded square. Plain Rust, shared with the app.
//! `app/scripts/make_ico.py` draws the icon files from the same shape.

pub const YELLOW: [u8; 3] = [0xff, 0xd9, 0x1a];
pub const BLACK: [u8; 3] = [0x15, 0x13, 0x0a];
/// The square's corner radius, for a side of 1.
pub const CORNER: f32 = 0.2;

/// The V's left side and the bolt, in a box of 100.
const LEFT: [(f32, f32); 5] = [(8.0, 20.0), (30.0, 20.0), (46.0, 62.0), (40.0, 82.0), (31.0, 82.0)];
const BOLT: [(f32, f32); 7] = [(63.0, 20.0), (92.0, 20.0), (79.0, 45.0), (90.0, 45.0), (49.0, 84.0), (60.0, 55.0), (52.0, 55.0)];
/// Corners are rounded by this much, in the same box.
const ROUND: f32 = 1.0;

/// How much of the pixel centred on (px, py) the V covers, 0 to 1, for a logo
/// `side` pixels wide with its corner at (x, y).
pub fn mark(px: f32, py: f32, x: f32, y: f32, side: f32) -> f32 {
    const N: usize = 4;
    let k = 100.0 / side;
    let mut hits = 0;
    for i in 0..N * N {
        let at = |j: usize| (j as f32 + 0.5) / N as f32 - 0.5;
        let p = ((px + at(i % N) - x) * k, (py + at(i / N) - y) * k);
        if covers(&LEFT, p) || covers(&BOLT, p) {
            hits += 1;
        }
    }
    hits as f32 / (N * N) as f32
}

/// Is `p` in the shape, or within `ROUND` of its edge?
fn covers(shape: &[(f32, f32)], p: (f32, f32)) -> bool {
    let mut inside = false;
    for (i, &a) in shape.iter().enumerate() {
        let b = shape[(i + 1) % shape.len()];
        if (a.1 > p.1) != (b.1 > p.1) && p.0 < (b.0 - a.0) * (p.1 - a.1) / (b.1 - a.1) + a.0 {
            inside = !inside;
        }
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let t = (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
        if (p.0 - a.0 - t * dx).hypot(p.1 - a.1 - t * dy) <= ROUND {
            return true;
        }
    }
    inside
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn black_where_the_v_is() {
        let at = |x: f32, y: f32| mark(x, y, 0.0, 0.0, 100.0);
        assert_eq!(at(20.0, 30.0), 1.0, "the left side");
        assert_eq!(at(75.0, 30.0), 1.0, "the bolt's top");
        assert_eq!(at(62.0, 65.0), 1.0, "the bolt's tip");
        assert_eq!(at(48.0, 30.0), 0.0, "between the two");
        assert_eq!(at(3.0, 50.0), 0.0, "the yellow edge");
    }

    #[test]
    fn stays_inside_its_square_at_any_size() {
        for side in [16.0, 18.0, 22.5, 36.0] {
            let ink: f32 = (0..40).flat_map(|y| (0..40).map(move |x| (x, y))).map(|(x, y)| mark(x as f32 + 0.5, y as f32 + 0.5, 2.0, 2.0, side)).sum();
            let share = ink / (side * side);
            assert!((0.25..0.45).contains(&share), "{side}: {share}");
            assert_eq!(mark(1.0, 1.0, 2.0, 2.0, side), 0.0);
        }
    }
}
