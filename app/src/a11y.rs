//! The windows without a mouse: what's on screen as a list, in reading order,
//! for the keyboard (Tab, arrows) and for screen readers. Built by hub_draw.rs
//! from what it draws. Plain logic, tested on any OS; Windows' side is msaa.rs.

use crate::hub_draw::Rect;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Role {
    Text,
    Button,
    /// Opens a page or something outside Voltray.
    Link,
    /// On or off.
    Check,
    /// One of several.
    Radio,
    /// Opens a list of choices.
    Menu,
    Slider,
    /// The name box: a real Windows text box, which speaks for itself.
    Edit,
}

/// One thing on screen. `H` is what a click on it means.
#[derive(Clone, Debug, PartialEq)]
pub struct Node<H> {
    /// In window pixels, also when it's scrolled out of sight.
    pub rect: Rect,
    pub role: Role,
    pub name: String,
    /// Ticked, on, or the chosen one.
    pub on: bool,
    /// What a slider or a list of choices is set to.
    pub value: String,
    /// In the menu on the left, which doesn't scroll.
    pub nav: bool,
    /// None: only text.
    pub hit: Option<H>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Dir {
    Up,
    Down,
    Left,
    Right,
}

/// The next control after `from` (the first one if None), round and round.
pub fn step<H>(nodes: &[Node<H>], from: Option<usize>, back: bool) -> Option<usize> {
    let stops: Vec<usize> = (0..nodes.len()).filter(|&i| nodes[i].hit.is_some()).collect();
    let n = stops.len();
    if n == 0 {
        return None;
    }
    let at = from.and_then(|f| stops.iter().position(|&i| i == f));
    Some(match (at, back) {
        (Some(p), false) => stops[(p + 1) % n],
        (Some(p), true) => stops[(p + n - 1) % n],
        (None, false) => stops[0],
        (None, true) => stops[n - 1],
    })
}

/// The first control of the page itself, past the menu.
pub fn first_in_page<H>(nodes: &[Node<H>]) -> Option<usize> {
    nodes.iter().position(|n| n.hit.is_some() && !n.nav)
}

/// The control an arrow key goes to: the closest one that way, straight ahead first.
pub fn toward<H>(nodes: &[Node<H>], from: usize, dir: Dir) -> Option<usize> {
    let a = nodes.get(from)?.rect;
    // How far b starts past a's end, and how far they are from facing each other.
    let gap = |a0: f32, a1: f32, b0: f32, b1: f32| (b0 - a1).max(a0 - b1).max(0.0);
    let far = |b: Rect| -> Option<f32> {
        let (ax, ay, bx, by) = (a.x + a.w / 2.0, a.y + a.h / 2.0, b.x + b.w / 2.0, b.y + b.h / 2.0);
        let (ahead, along, aside) = match dir {
            Dir::Up => (by < ay && b.y + b.h <= a.y + a.h, gap(a.y, a.y + a.h, b.y, b.y + b.h), gap(a.x, a.x + a.w, b.x, b.x + b.w)),
            Dir::Down => (by > ay && b.y >= a.y, gap(a.y, a.y + a.h, b.y, b.y + b.h), gap(a.x, a.x + a.w, b.x, b.x + b.w)),
            Dir::Left => (bx < ax && b.x + b.w <= a.x + a.w, gap(a.x, a.x + a.w, b.x, b.x + b.w), gap(a.y, a.y + a.h, b.y, b.y + b.h)),
            Dir::Right => (bx > ax && b.x >= a.x, gap(a.x, a.x + a.w, b.x, b.x + b.w), gap(a.y, a.y + a.h, b.y, b.y + b.h)),
        };
        // Sideways, only what's on the same line.
        let across = matches!(dir, Dir::Left | Dir::Right);
        if !ahead || (across && aside > 0.0) {
            return None;
        }
        let off = if across { (ay - by).abs() } else { (ax - bx).abs() };
        Some(along + aside * 3.0 + off * 0.01)
    };
    (0..nodes.len())
        .filter(|&i| i != from && nodes[i].hit.is_some())
        .filter_map(|i| far(nodes[i].rect).map(|d| (i, d)))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

/// How far to scroll (pixels, may be negative) so that `r` shows in a window
/// `h` pixels tall, with some room around it.
pub fn reveal(r: Rect, h: f32, margin: f32) -> f32 {
    if r.y < margin || r.h + 2.0 * margin > h {
        r.y - margin
    } else if r.y + r.h > h - margin {
        r.y + r.h - (h - margin)
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(x: f32, y: f32, hit: Option<u8>, nav: bool) -> Node<u8> {
        Node { rect: Rect { x, y, w: 50.0, h: 20.0 }, role: Role::Button, name: String::new(), on: false, value: String::new(), nav, hit }
    }

    #[test]
    fn tab_goes_round() {
        let v = [n(0.0, 0.0, Some(1), true), n(100.0, 0.0, None, false), n(100.0, 30.0, Some(2), false)];
        assert_eq!(step(&v, None, false), Some(0));
        assert_eq!(step(&v, Some(0), false), Some(2));
        assert_eq!(step(&v, Some(2), false), Some(0));
        assert_eq!(step(&v, Some(0), true), Some(2));
        assert_eq!(step(&v, None, true), Some(2));
        assert_eq!(first_in_page(&v), Some(2));
        assert_eq!(step::<u8>(&[], None, false), None);
    }

    #[test]
    fn arrows_go_that_way() {
        // Two rows of two, and a menu item on the left of the first row.
        let v = [n(0.0, 0.0, Some(0), true), n(100.0, 0.0, Some(1), false), n(200.0, 0.0, Some(2), false), n(100.0, 50.0, Some(3), false), n(200.0, 50.0, Some(4), false)];
        assert_eq!(toward(&v, 1, Dir::Right), Some(2));
        assert_eq!(toward(&v, 1, Dir::Down), Some(3));
        assert_eq!(toward(&v, 4, Dir::Up), Some(2));
        assert_eq!(toward(&v, 4, Dir::Left), Some(3));
        assert_eq!(toward(&v, 1, Dir::Left), Some(0));
        assert_eq!(toward(&v, 2, Dir::Right), None);
        assert_eq!(toward(&v, 3, Dir::Down), None);
    }

    #[test]
    fn scrolls_only_when_out_of_sight() {
        let r = |y| Rect { x: 0.0, y, w: 10.0, h: 30.0 };
        assert_eq!(reveal(r(100.0), 400.0, 20.0), 0.0);
        assert_eq!(reveal(r(500.0), 400.0, 20.0), 150.0);
        assert_eq!(reveal(r(-60.0), 400.0, 20.0), -80.0);
        // Taller than the window: its top.
        assert_eq!(reveal(Rect { x: 0.0, y: 50.0, w: 10.0, h: 900.0 }, 400.0, 20.0), 30.0);
    }
}
