//! Draws Voltray's main window and its click panel, as in the design:
//! a list of device cards (level ring, last hours of use), a page per device
//! (history, figures, how it's read, name, icon, colour, alerts), "Add a
//! device" (the scan), tr("Alerts"), tr("In-game overlay") (a pretend game screen
//! with the real overlay drawn on it), tr("Make it yours") and tr("Settings"). Plain Rust
//! into an opaque BGRA picture, text from the platform through `Text`, so
//! it is tested on any OS and the windows only put the picture on screen.
//! Returns where things are, for the mouse.
// Drawing helpers take a box (x, y, w, h) plus what to draw in it.
#![allow(clippy::too_many_arguments)]

use crate::a11y::{Node, Role};
use crate::ask::{self, Problem};
use crate::fix::{self, Fix};
use crate::i18n::{lower_first, pct, tr, trf};
use crate::hub_model::{self as hm, Device, Ink, Mark, Range, Seg, Step, View};
use crate::icon::{self, Mask};
use crate::logo;
use crate::look::{Colours, IconSize, PanelStyle, Theme, TrayStyle, ICON_SIZES, TRAY_STYLES};
use crate::model::Kind;
use crate::overlay_model as om;
use crate::pictogram::Bolt;
use crate::overlay_draw::{self as od, coverage, fill_with, fit_text, pictogram, rrect, Picture, Rgb, Target, Text};
use crate::panel_model::Tone;
use crate::prefs::{Answer, WARN_MAX, WARN_MIN};
use crate::unread::{Unread, Why};

const fn hex(v: u32) -> Rgb {
    [((v >> 16) & 255) as f32 / 255.0, ((v >> 8) & 255) as f32 / 255.0, (v & 255) as f32 / 255.0]
}

const fn rgbf(c: [u8; 3]) -> Rgb {
    [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0]
}

pub struct Pal {
    pub bg: Rgb,
    nav_sel: Rgb,
    card: Rgb,
    card_hover: Rgb,
    border: Rgb,
    pub text: Rgb,
    sub: Rgb,
    faint: Rgb,
    /// The logo's yellow: the main buttons, switches and whatever is chosen,
    /// with the logo's black on it.
    accent: Rgb,
    accent_hover: Rgb,
    on_accent: Rgb,
    /// Its thin lines and links: yellow doesn't show on white, so a dark gold there.
    accent_ink: Rgb,
    low: Rgb,
    critical: Rgb,
    charging: Rgb,
    off: Rgb,
    track: Rgb,
    grid: Rgb,
    pub field: Rgb,
    control: Rgb,
    control_hover: Rgb,
    /// The little taskbar in tr("Make it yours").
    taskbar: Rgb,
    /// Blue, teal, violet, pink, orange, grey.
    pub devices: [Rgb; 6],
}

const fn devices(c: [[u8; 3]; 6]) -> [Rgb; 6] {
    [rgbf(c[0]), rgbf(c[1]), rgbf(c[2]), rgbf(c[3]), rgbf(c[4]), rgbf(c[5])]
}

pub const DARK: Pal = Pal {
    bg: hex(0x202020),
    nav_sel: hex(0x2d2d2d),
    card: hex(0x2b2b2b),
    card_hover: hex(0x323232),
    border: hex(0x3a3a3a),
    text: hex(0xffffff),
    sub: hex(0xc8c8c8),
    faint: hex(0x9a9a9a),
    accent: rgbf(logo::YELLOW),
    accent_hover: hex(0xffe45c),
    on_accent: rgbf(logo::BLACK),
    accent_ink: rgbf(logo::YELLOW),
    low: hex(0xffa01a),
    critical: hex(0xff6b6b),
    charging: hex(0x6ccb5f),
    off: hex(0x8f8f8f),
    track: hex(0x474747),
    grid: hex(0x363636),
    field: hex(0x1f1f1f),
    control: hex(0x373737),
    control_hover: hex(0x3f3f3f),
    taskbar: hex(0x1c1c1c),
    devices: devices(icon::DEVICE_DARK),
};

pub const LIGHT: Pal = Pal {
    bg: hex(0xf3f3f3),
    nav_sel: hex(0xe8e8e8),
    card: hex(0xffffff),
    card_hover: hex(0xf9f9f9),
    border: hex(0xe3e3e3),
    text: hex(0x1a1a1a),
    sub: hex(0x5c5c5c),
    faint: hex(0x8a8a8a),
    accent: rgbf(logo::YELLOW),
    accent_hover: hex(0xf2cb00),
    on_accent: rgbf(logo::BLACK),
    accent_ink: hex(0x7a5f00),
    low: hex(0xad5700),
    critical: hex(0xc42b1c),
    charging: hex(0x0f7b0f),
    off: hex(0x8a8a8a),
    track: hex(0xd6d6d6),
    grid: hex(0xececec),
    field: hex(0xffffff),
    control: hex(0xfbfbfb),
    control_hover: hex(0xf3f3f3),
    taskbar: hex(0xeeeeee),
    devices: devices(icon::DEVICE_LIGHT),
};

pub fn pal(dark: bool) -> &'static Pal {
    if dark {
        &DARK
    } else {
        &LIGHT
    }
}

/// The icons a device can pick.
pub const ICONS: [Kind; 7] = [Kind::Headset, Kind::Earbuds, Kind::Mouse, Kind::Keyboard, Kind::Controller, Kind::Speaker, Kind::Other];

pub const NAV_W: f32 = 240.0;
const PAD: f32 = 32.0;
const GAP: f32 = 16.0;
/// Wide enough for a name like "SteelSeries Arctis Nova 5" next to its icon.
const CARD_MIN: f32 = 290.0;
const CARD_H: f32 = 226.0;
const MAX_CONTENT: f32 = 1160.0;

#[derive(Clone, Debug, PartialEq)]
pub enum Page {
    List,
    Device(String),
    Add,
    /// "Help add this device", for one of the connected devices without a level.
    Help(String),
    /// "My device isn't recognised".
    Ask,
    Alerts,
    Overlay,
    Look,
    Settings,
    /// "Fix a problem".
    Fix,
}

impl Page {
    /// Where Esc goes from here.
    pub fn up(&self) -> Page {
        match self {
            Page::Ask => Page::Add,
            Page::Fix => Page::Settings,
            _ => Page::List,
        }
    }
}

/// A card being dragged to a new place: which one, where it was grabbed
/// (from its top-left) and where the pointer is, in window pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct Drag {
    pub key: String,
    pub grab: (f32, f32),
    pub at: (f32, f32),
}

/// What the window keeps between frames.
#[derive(Clone, Debug)]
pub struct Ui {
    pub page: Page,
    pub range: Range,
    pub hover: Option<Hit>,
    /// How far the content is scrolled, in DIPs.
    pub scroll: f32,
    /// The name box has the keyboard (accent line under it).
    pub name_focus: bool,
    /// A real text box sits on the name field and draws the name itself.
    pub live_name: bool,
    pub drag: Option<Drag>,
    /// Hidden devices are listed too (dimmed).
    pub show_hidden: bool,
    /// The number picked after a scan.
    pub pick: usize,
    /// The control the keyboard is on, and whether it's in the left menu.
    pub focus: Option<(bool, Hit)>,
    /// Draw a frame around it: from the first key until the next click.
    pub ring: bool,
    /// They said the level is right: the report they can share, until they
    /// close it or leave the page.
    pub works: Option<ask::Works>,
}

impl Default for Ui {
    fn default() -> Ui {
        Ui {
            page: Page::List,
            range: Range::Day,
            hover: None,
            scroll: 0.0,
            name_focus: false,
            live_name: false,
            drag: None,
            show_hidden: false,
            pick: 0,
            focus: None,
            ring: false,
            works: None,
        }
    }
}

/// Something that reacts to the mouse.
#[derive(Clone, Debug, PartialEq)]
pub enum Hit {
    Go(Page),
    Sort,
    Refresh,
    Remind,
    Open(String),
    More(String),
    ShowHidden,
    Back,
    Range(Range),
    Icon(Kind),
    Color(usize),
    Tray,
    LowAlert,
    Sound,
    Charged,
    /// Ask a PlayStation controller on Bluetooth for its level.
    PadLevel,
    Slider,
    Name,
    // App-wide.
    TrayStyle(TrayStyle),
    IconSize(IconSize),
    Colours(Colours),
    Theme(Theme),
    Panel(PanelStyle),
    QuietGames,
    Evening,
    CancelRemind,
    Updates(crate::look::Updates),
    UpdateNow,
    StartReminder,
    StartSlider,
    DefaultLow,
    DefaultCharged,
    DefaultSlider,
    Overlay,
    // In-game overlay page.
    OvStyle(om::Style),
    OvWhen(om::When),
    OvCorner(om::Corner),
    OvScreen,
    OvSize(om::Size),
    OvGames,
    OvHide,
    OvSound,
    OvDevice(String),
    OvTry,
    Autostart,
    HideOff,
    Language,
    /// A button of "Fix a problem".
    Fix(Fix),
    Report,
    /// The project's GitHub issues page.
    Issues,
    /// The Voltray Discord, in the browser.
    Discord,
    // Add a device.
    Found(String),
    StartScan,
    ShowCaught,
    CancelScan,
    Candidate(usize),
    UseThis,
    ScanAgain,
    /// "Is this level right?"
    Right(Answer),
    ShareGitHub,
    ShareDiscord,
    ShareClose,
    // My device isn't recognised.
    /// Open it for this device.
    AskFor(String),
    AskPick(String),
    AskProblem(Problem),
    AskTick,
    AskScan,
    AskStop,
    AskCopy,
    AskOpen,
    // Help add this device.
    HelpGitHub,
    /// Copy the text and open the Discord.
    HelpDiscord,
    /// A connected device without a level isn't wanted here.
    HideUnread(String),
}

/// Which setting a slider sets.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SliderFor {
    Device,
    Default,
    Start,
}

/// A rectangle in window pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
}

pub struct Out {
    pub picture: Picture,
    pub hits: Vec<(Rect, Hit)>,
    /// Height of the scrolling part, in DIPs.
    pub content_h: f32,
    /// Where the name box goes (window pixels), when it's on screen.
    pub name_field: Option<Rect>,
    /// The warning-level sliders: track from x to x (window pixels), and what each sets.
    pub sliders: Vec<((f32, f32), SliderFor)>,
    /// While a card is dragged: the device it would go before (None = last).
    pub drop: Option<Option<String>>,
    /// Everything on the page, scrolled out of sight or not, for the keyboard
    /// and screen readers: the menu, then the page, in reading order.
    pub nodes: Vec<Node<Hit>>,
}

/// What's under the pointer (the last one drawn wins).
pub fn hit_at(hits: &[(Rect, Hit)], x: f32, y: f32) -> Option<Hit> {
    hits.iter().rev().find(|(r, _)| r.contains(x, y)).map(|(_, h)| h.clone())
}

/// Where a hit is (the last one drawn).
pub fn rect_of(hits: &[(Rect, Hit)], hit: &Hit) -> Option<Rect> {
    hits.iter().rev().find(|(_, h)| h == hit).map(|(r, _)| *r)
}

/// The warning level for a pointer at `x` on the slider track.
pub fn slider_value(track: (f32, f32), x: f32) -> u8 {
    let k = ((x - track.0) / (track.1 - track.0).max(1.0)).clamp(0.0, 1.0);
    let v = WARN_MIN as f32 + k * (WARN_MAX - WARN_MIN) as f32;
    ((v / 5.0).round() * 5.0) as u8
}

// ------------------------------------------------------------------ painting

#[derive(Clone, Copy, PartialEq)]
enum Align {
    Left,
    Center,
    Right,
}

fn draw_mask(pic: &mut Picture, m: &Mask, x: i32, y: i32, c: Rgb, a: f32, max_w: usize) {
    let (w, h) = pic.dims();
    for my in 0..m.h {
        let py = y + my as i32;
        if py < 0 || py as usize >= h {
            continue;
        }
        for mx in 0..m.w.min(max_w) {
            let px = x + mx as i32;
            if px < 0 || px as usize >= w {
                continue;
            }
            let v = m.at(mx, my);
            if v > 0 {
                pic.blend(px as usize, py as usize, c, v as f32 / 255.0 * a);
            }
        }
    }
}

fn seg_dist(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let (dx, dy) = (bx - ax, by - ay);
    let l2 = dx * dx + dy * dy;
    let k = if l2 < 1e-6 { 0.0 } else { (((px - ax) * dx + (py - ay) * dy) / l2).clamp(0.0, 1.0) };
    (px - ax - k * dx).hypot(py - ay - k * dy)
}

struct P<'a> {
    pic: &'a mut Picture,
    s: f32,
    pal: &'static Pal,
    t: &'a mut dyn Text,
    hits: Vec<(Rect, Hit)>,
    /// Added to every y, in DIPs: minus the scroll for the content.
    dy: f32,
    /// Hits are only kept below this (window pixels): the content scrolls under nothing.
    top: f32,
    /// What was drawn, for the keyboard and screen readers.
    said: Vec<Said>,
    /// The control the keyboard is on, then where it was drawn (DIPs).
    focus: Option<Hit>,
    focused: Option<(f32, f32, f32, f32)>,
}

/// A text or a control, as drawn (window pixels, also out of sight).
enum Said {
    Text { s: String, rect: Rect, size: f32, weight: u16 },
    Hit { rect: Rect, hit: Hit },
}

impl<'a> P<'a> {
    fn new(pic: &'a mut Picture, s: f32, pal: &'static Pal, t: &'a mut dyn Text) -> P<'a> {
        P { pic, s, pal, t, hits: Vec::new(), dy: 0.0, top: 0.0, said: Vec::new(), focus: None, focused: None }
    }
}

impl P<'_> {
    /// The frame around the control the keyboard is on, over everything else.
    fn focus_ring(&mut self) {
        if let Some((x, y, w, h)) = self.focused.take() {
            let pal = self.pal;
            self.stroke(x - 3.0, y - 3.0, w + 6.0, h + 6.0, 7.0, 2.0, pal.text, 1.0);
            self.stroke(x - 1.0, y - 1.0, w + 2.0, h + 2.0, 5.0, 1.0, pal.bg, 1.0);
        }
    }

    fn r(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect { x: x * self.s, y: (y + self.dy) * self.s, w: w * self.s, h: h * self.s }
    }

    /// The box in whole pixels, so its straight sides are sharp at every scale.
    /// Thin lines and small shapes keep the same size wherever they are.
    fn snapped(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        let b = self.r(x, y, w, h);
        let side = |at: f32, len: f32| {
            let from = at.round();
            let len = if len < 8.0 { len.round().max(if len > 0.0 { 1.0 } else { 0.0 }) } else { (at + len).round() - from };
            (from, len)
        };
        let ((x, w), (y, h)) = (side(b.x, b.w), side(b.y, b.h));
        Rect { x, y, w, h }
    }

    /// (x, y) moved to the nearest whole pixel, in DIPs: where a control made
    /// of several shapes starts, so they stay lined up with each other.
    fn on_pixel(&self, x: f32, y: f32) -> (f32, f32) {
        ((x * self.s).round() / self.s, ((y + self.dy) * self.s).round() / self.s - self.dy)
    }

    /// A centre in pixels, on a pixel's middle or edge: round shapes come out
    /// the same on every side, and everything around one centre shares it.
    fn centre(&self, cx: f32, cy: f32) -> (f32, f32) {
        let half = |v: f32| (v * 2.0).round() / 2.0;
        (half(cx * self.s), half((cy + self.dy) * self.s))
    }

    /// A line's width in pixels: whole, so it's as sharp on both sides.
    fn line_px(&self, width: f32) -> f32 {
        (width * self.s).round().max(1.0)
    }

    fn fill(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, c: Rgb, a: f32) {
        let Rect { x, y, w, h } = self.snapped(x, y, w, h);
        let r = r * self.s;
        let (pw, ph) = self.pic.dims();
        let (x0, y0) = (x.floor().max(0.0) as usize, y.floor().max(0.0) as usize);
        let (x1, y1) = (((x + w).ceil().max(0.0) as usize).min(pw), ((y + h).ceil().max(0.0) as usize).min(ph));
        for py in y0..y1 {
            let fy = py as f32 + 0.5;
            let mid_y = fy > y + r && fy < y + h - r;
            for px in x0..x1 {
                let fx = px as f32 + 0.5;
                let inside = fx > x + 1.0 && fx < x + w - 1.0 && fy > y + 1.0 && fy < y + h - 1.0;
                let cov = if inside && (mid_y || (fx > x + r && fx < x + w - r)) {
                    1.0
                } else {
                    coverage(rrect(fx, fy, x, y, w, h, r))
                };
                if cov > 0.0 {
                    self.pic.blend(px, py, c, cov * a);
                }
            }
        }
    }

    fn stroke(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, width: f32, c: Rgb, a: f32) {
        let Rect { x, y, w, h } = self.snapped(x, y, w, h);
        let (r, bw) = (r * self.s, self.line_px(width));
        fill_with(self.pic, x - 1.0, y - 1.0, x + w + 1.0, y + h + 1.0, c, |px, py| {
            let d = rrect(px, py, x, y, w, h, r);
            a * coverage((d + bw / 2.0).abs() - bw / 2.0)
        });
    }

    fn dashed(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, c: Rgb, a: f32) {
        let Rect { x, y, w, h } = self.snapped(x, y, w, h);
        let (r, bw, s) = (r * self.s, self.line_px(1.0), self.s);
        fill_with(self.pic, x - 1.0, y - 1.0, x + w + 1.0, y + h + 1.0, c, |px, py| {
            let d = rrect(px, py, x, y, w, h, r);
            let on = (px + py).rem_euclid(10.0 * s) < 6.0 * s;
            if on {
                a * coverage((d + bw / 2.0).abs() - bw / 2.0)
            } else {
                0.0
            }
        });
    }

    fn circle(&mut self, cx: f32, cy: f32, rad: f32, c: Rgb, a: f32) {
        let ((cx, cy), rad) = (self.centre(cx, cy), rad * self.s);
        fill_with(self.pic, cx - rad - 1.0, cy - rad - 1.0, cx + rad + 1.0, cy + rad + 1.0, c, |px, py| {
            a * coverage((px - cx).hypot(py - cy) - rad)
        });
    }

    fn ring(&mut self, cx: f32, cy: f32, rad: f32, width: f32, c: Rgb, a: f32) {
        let ((cx, cy), rad, bw) = (self.centre(cx, cy), rad * self.s, width * self.s);
        let reach = rad + bw + 1.0;
        fill_with(self.pic, cx - reach, cy - reach, cx + reach, cy + reach, c, |px, py| {
            a * coverage(((px - cx).hypot(py - cy) - rad).abs() - bw / 2.0)
        });
    }

    /// The background colour a line of text at (x, y), `w` by `h` pixels,
    /// goes on: the middle value of five points along it.
    fn under(&self, x: i32, y: i32, w: usize, h: usize) -> [u8; 3] {
        let (pw, ph) = self.pic.dims();
        if pw == 0 || ph == 0 {
            return [0, 0, 0];
        }
        let cy = (y + h as i32 / 2).clamp(0, ph as i32 - 1) as usize;
        let mut pts: Vec<[u8; 3]> = (0..5)
            .map(|k| {
                let cx = (x + (w as i32 * k) / 4).clamp(0, pw as i32 - 1) as usize;
                self.pic.rgb_at(cx, cy)
            })
            .collect();
        let mut out = [0u8; 3];
        for (c, o) in out.iter_mut().enumerate() {
            pts.sort_by_key(|p| p[c]);
            *o = pts[2][c];
        }
        out
    }

    fn measure(&mut self, s: &str, size: f32, weight: u16) -> f32 {
        self.t.text(s, size * self.s, weight).w as f32 / self.s
    }

    /// One line of text in the box, cut with "…" if too long, centred
    /// vertically. Returns its width in DIPs.
    fn text(&mut self, s: &str, x: f32, y: f32, w: f32, h: f32, size: f32, weight: u16, c: Rgb, align: Align) -> f32 {
        if s.is_empty() || w <= 0.0 {
            return 0.0;
        }
        let (kept, m) = fit_text(self.t, s, size * self.s, weight, w * self.s);
        // Centred text goes by the box as it's drawn.
        let bx = if align == Align::Center { self.snapped(x, y, w, h) } else { self.r(x, y, w, h) };
        let mx = match align {
            Align::Left => bx.x,
            Align::Center => bx.x + (bx.w - m.w as f32) / 2.0,
            Align::Right => bx.x + bx.w - m.w as f32,
        };
        let my = bx.y + (bx.h - m.h as f32) / 2.0;
        let (ix, iy) = (mx.round() as i32, my.round() as i32);
        #[cfg(test)]
        previews::DRAWN.with_borrow_mut(|d| d.push((s.to_string(), kept.clone(), Rect { x: mx, y: my, w: m.w as f32, h: m.h as f32 })));
        self.said.push(Said::Text { s: s.to_string(), rect: Rect { x: mx, y: my, w: m.w as f32, h: m.h as f32 }, size, weight });
        // ClearType where Windows uses it: drawn for the colour under the text.
        let bg = self.under(ix, iy, m.w, m.h);
        let bg_f = bg.map(|v| v as f32 / 255.0);
        match self.t.lcd(&kept, size * self.s, weight, c, bg_f) {
            Some(l) => self.pic.lcd(&l, ix, iy, c),
            None => draw_mask(self.pic, &m, ix, iy, c, 1.0, usize::MAX),
        }
        m.w as f32 / self.s
    }

    /// `text` in a slightly smaller size when it's too long for the box (down to
    /// three quarters), before it's cut.
    #[allow(clippy::too_many_arguments)]
    fn text_fit(&mut self, s: &str, x: f32, y: f32, w: f32, h: f32, size: f32, weight: u16, c: Rgb) {
        let mut z = size;
        while z > size * 0.75 && self.t.text(s, z * self.s, weight).w as f32 > w * self.s {
            z -= 0.5;
        }
        self.text(s, x, y, w, h, z, weight, c, Align::Left);
    }

    /// Words on as many lines as they need, each at most `max_w` wide.
    fn wrap(&mut self, s: &str, size: f32, weight: u16, max_w: f32) -> Vec<String> {
        let mut lines = Vec::new();
        let mut cur = String::new();
        // Only plain spaces break a line (a no-break space keeps French
        // "texte :" together), and never between a number and its unit.
        // Chinese breaks between its characters.
        let mut words: Vec<(bool, String)> = Vec::new();
        for (space, w) in crate::langs::pieces(s) {
            match words.last_mut() {
                Some((_, last)) if space && matches!(w.trim_end_matches(['.', ',', ')']), "h" | "min" | "%") && last.ends_with(|c: char| c.is_ascii_digit()) => {
                    last.push(' ');
                    last.push_str(&w);
                }
                _ => words.push((space, w)),
            }
        }
        for (space, word) in words {
            let next = if space && !cur.is_empty() { format!("{cur} {word}") } else { format!("{cur}{word}") };
            if !cur.is_empty() && self.measure(&next, size, weight) > max_w {
                lines.push(std::mem::replace(&mut cur, word));
            } else {
                cur = next;
            }
        }
        if !cur.is_empty() {
            lines.push(cur);
        }
        lines
    }

    fn glyph(&mut self, kind: Kind, cx: f32, cy: f32, size: f32, c: Rgb) {
        let px = (size * self.s).round().max(6.0) as usize;
        let (cx, cy) = self.centre(cx, cy);
        let g = pictogram(kind, px, cx, cy);
        draw_mask(self.pic, &g, (cx - g.w as f32 / 2.0).round() as i32, (cy - g.h as f32 / 2.0).round() as i32, c, 1.0, usize::MAX);
    }

    /// Discord's logo, `w` wide, its middle at (cx, cy).
    fn discord(&mut self, cx: f32, cy: f32, w: f32) {
        let (cx, cy) = self.centre(cx, cy);
        let g = crate::discord::logo((w * self.s).round() as usize);
        draw_mask(self.pic, &g, (cx - g.w as f32 / 2.0).round() as i32, (cy - g.h as f32 / 2.0).round() as i32, rgbf(crate::discord::COLOR), 1.0, usize::MAX);
    }

    fn bolt(&mut self, x: f32, y: f32, h: f32, c: Rgb) {
        let h = h * self.s;
        let (ox, oy) = (x * self.s, (y + self.dy) * self.s);
        let (ix, iy) = (ox.floor(), oy.floor());
        let (w, hh) = ((h * 0.6).ceil() as usize + 2, h.ceil() as usize + 2);
        let m = Bolt::new((ox - ix) as f64, (oy - iy) as f64, h as f64).mask(w, hh);
        draw_mask(self.pic, &m, ix as i32, iy as i32, c, 1.0, usize::MAX);
    }

    fn hit(&mut self, x: f32, y: f32, w: f32, h: f32, hit: Hit) {
        let mut r = self.r(x, y, w, h);
        self.said.push(Said::Hit { rect: r, hit: hit.clone() });
        // The first one, when two buttons do the same (as in `nodes`).
        if self.focused.is_none() && self.focus.as_ref() == Some(&hit) {
            self.focused = Some((x, y, w, h));
        }
        let bottom = r.y + r.h;
        r.y = r.y.max(self.top);
        r.h = bottom - r.y;
        if r.h > 0.0 && r.y < self.pic.h as f32 {
            self.hits.push((r, hit));
        }
    }

    /// The level line (and the soft fill under it) in the box, in window pixels.
    fn chart(&mut self, x: f32, y: f32, w: f32, h: f32, segs: &[Seg], ink: impl Fn(Ink) -> Rgb, fill: Rgb, fill_a: f32, line_w: f32) {
        let s = self.s;
        let (x, y, w, h) = (x * s, (y + self.dy) * s, w * s, h * s);
        let pt = |sx: f32, sy: f32| (x + sx * w, y + h - sy * h);
        let (pw, ph) = self.pic.dims();
        // Fill under the line, fading towards the bottom.
        let (cx0, cx1) = (x.floor().max(0.0) as usize, ((x + w).ceil().max(0.0) as usize).min(pw));
        if cx1 <= cx0 {
            return;
        }
        let mut top = vec![f32::INFINITY; cx1 - cx0];
        for sg in segs {
            let ((ax, ay), (bx, by)) = (pt(sg.x0, sg.y0), pt(sg.x1, sg.y1));
            let (c0, c1) = (ax.floor().max(cx0 as f32) as usize, (bx.ceil() as usize).min(cx1));
            for c in c0..c1 {
                let fx = (c as f32 + 0.5).clamp(ax, bx);
                let yy = if bx - ax < 1e-3 { ay.min(by) } else { ay + (by - ay) * (fx - ax) / (bx - ax) };
                let slot = &mut top[c - cx0];
                *slot = slot.min(yy);
            }
        }
        let bottom = y + h;
        for (i, &t) in top.iter().enumerate() {
            if !t.is_finite() {
                continue;
            }
            let (r0, r1) = (t.floor().max(0.0) as usize, (bottom.ceil() as usize).min(ph));
            for py in r0..r1 {
                let fy = py as f32 + 0.5;
                let cov = (py as f32 + 1.0 - t).clamp(0.0, 1.0) * (bottom - py as f32).clamp(0.0, 1.0);
                let k = ((fy - t) / (bottom - t).max(1.0)).clamp(0.0, 1.0);
                let a = fill_a * (1.0 - 0.85 * k) * cov;
                if a > 0.0 {
                    self.pic.blend(cx0 + i, py, fill, a);
                }
            }
        }
        // The line: the strongest coverage per pixel, so joints don't darken.
        let pad = line_w + 2.0;
        let (bx0, by0) = ((x - pad).floor().max(0.0) as usize, (y - pad).floor().max(0.0) as usize);
        let (bx1, by1) = (((x + w + pad).ceil() as usize).min(pw), ((y + h + pad).ceil() as usize).min(ph));
        if bx1 <= bx0 || by1 <= by0 {
            return;
        }
        let bw = bx1 - bx0;
        let mut cov = vec![0f32; bw * (by1 - by0)];
        let mut col = vec![0u8; bw * (by1 - by0)];
        for sg in segs {
            let ((ax, ay), (bx, by)) = (pt(sg.x0, sg.y0), pt(sg.x1, sg.y1));
            let (lx, hx) = ((ax.min(bx) - pad).max(bx0 as f32) as usize, ((ax.max(bx) + pad).ceil() as usize).min(bx1));
            let (ly, hy) = ((ay.min(by) - pad).max(by0 as f32) as usize, ((ay.max(by) + pad).ceil() as usize).min(by1));
            for py in ly..hy {
                for px in lx..hx {
                    let d = seg_dist(px as f32 + 0.5, py as f32 + 0.5, ax, ay, bx, by);
                    let c = coverage(d - line_w / 2.0);
                    let i = (py - by0) * bw + (px - bx0);
                    if c > cov[i] {
                        cov[i] = c;
                        col[i] = sg.ink as u8;
                    }
                }
            }
        }
        let inks = [ink(Ink::Normal), ink(Ink::Low), ink(Ink::Charging), ink(Ink::Off)];
        for (i, (&c, &k)) in cov.iter().zip(&col).enumerate() {
            if c > 0.0 {
                self.pic.blend(bx0 + i % bw, by0 + i / bw, inks[k as usize], c);
            }
        }
    }

    /// A dashed level line across the chart.
    fn dash_line(&mut self, x: f32, y: f32, w: f32, c: Rgb, a: f32) {
        let s = self.s;
        let (x, y, w) = (x * s, (y + self.dy) * s, w * s);
        let th = s.max(1.0);
        fill_with(self.pic, x, y - th - 1.0, x + w, y + th + 1.0, c, |px, py| {
            if (px - x).rem_euclid(9.0 * s) < 5.0 * s {
                a * coverage((py - y).abs() - th / 2.0)
            } else {
                0.0
            }
        });
    }
}

/// Small line pictures for the menu and buttons, drawn in a 16-unit box.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Icon {
    Grid,
    Plus,
    Bell,
    Contrast,
    Sliders,
    Shield,
    Bulb,
    Refresh,
    Dots,
    Chevron,
    Check,
    Screen,
    Download,
    /// Opens in the browser.
    Out,
}

fn arc_points(cx: f32, cy: f32, r: f32, from_deg: f32, to_deg: f32) -> Vec<(f32, f32)> {
    let n = (((to_deg - from_deg).abs() / 12.0).ceil() as usize).max(2);
    (0..=n)
        .map(|i| {
            let a = (from_deg + (to_deg - from_deg) * i as f32 / n as f32).to_radians();
            (cx + r * a.cos(), cy + r * a.sin())
        })
        .collect()
}

impl P<'_> {
    /// Lines through `pts` (DIPs), `w` wide.
    fn poly(&mut self, pts: &[(f32, f32)], closed: bool, w: f32, c: Rgb, a: f32) {
        if pts.len() < 2 {
            return;
        }
        let s = self.s;
        let dy = self.dy;
        let px: Vec<(f32, f32)> = pts.iter().map(|&(x, y)| (x * s, (y + dy) * s)).collect();
        let lw = (w * s).max(1.0);
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for &(x, y) in &px {
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
        }
        let pad = lw + 1.0;
        let mut segs: Vec<((f32, f32), (f32, f32))> = px.windows(2).map(|w| (w[0], w[1])).collect();
        if closed {
            segs.push((px[px.len() - 1], px[0]));
        }
        fill_with(self.pic, x0 - pad, y0 - pad, x1 + pad, y1 + pad, c, |x, y| {
            let d = segs.iter().map(|&((ax, ay), (bx, by))| seg_dist(x, y, ax, ay, bx, by)).fold(f32::MAX, f32::min);
            a * coverage(d - lw / 2.0)
        });
    }

    /// A ring that fills clockwise from the top, `frac` of the way, flat ends.
    fn arc(&mut self, cx: f32, cy: f32, rad: f32, width: f32, frac: f32, c: Rgb) {
        let ((cx, cy), rad, bw) = (self.centre(cx, cy), rad * self.s, width * self.s);
        let sweep = frac.clamp(0.0, 1.0) * std::f32::consts::TAU;
        let reach = rad + bw + 1.0;
        fill_with(self.pic, cx - reach, cy - reach, cx + reach, cy + reach, c, |px, py| {
            coverage(od::arc_dist(px - cx, py - cy, rad, bw, sweep))
        });
    }

    /// One of the small line pictures, `size` DIPs square, top-left at (x, y).
    /// Voltray's logo, `side` wide.
    fn logo(&mut self, x: f32, y: f32, side: f32) {
        let rgb = |c: [u8; 3]| c.map(|v| v as f32 / 255.0);
        self.fill(x, y, side, side, side * logo::CORNER, rgb(logo::YELLOW), 1.0);
        let Rect { x, y, w, h } = self.snapped(x, y, side, side);
        fill_with(self.pic, x, y, x + w, y + h, rgb(logo::BLACK), |px, py| logo::mark(px, py, x, y, w));
    }

    fn icon(&mut self, which: Icon, x: f32, y: f32, size: f32, c: Rgb) {
        let k = size / 16.0;
        // Straight lines run through whole pixels: an odd width needs the
        // middle of one. Boxes are put on whole pixels by `stroke`.
        let slanted = matches!(which, Icon::Check | Icon::Chevron | Icon::Refresh);
        let lw = if slanted { 1.3 * k } else { self.line_px(1.3 * k) / self.s };
        let (bx, by) = self.on_pixel(x, y);
        let mid = if slanted { 0.0 } else { (lw * self.s) % 2.0 / 2.0 / self.s };
        let (x, y) = (bx + mid, by + mid);
        let pt = |px: f32, py: f32| (x + px * k, y + py * k);
        let pts = |v: &[(f32, f32)]| v.iter().map(|&(a, b)| pt(a, b)).collect::<Vec<_>>();
        match which {
            Icon::Grid => {
                for (gx, gy) in [(2.0, 2.0), (9.0, 2.0), (2.0, 9.0), (9.0, 9.0)] {
                    let (a, b) = (bx + gx * k, by + gy * k);
                    self.stroke(a, b, 5.0 * k, 5.0 * k, 1.3 * k, lw, c, 1.0);
                }
            }
            Icon::Plus => {
                self.poly(&pts(&[(8.0, 2.5), (8.0, 13.5)]), false, lw, c, 1.0);
                self.poly(&pts(&[(2.5, 8.0), (13.5, 8.0)]), false, lw, c, 1.0);
            }
            Icon::Bell => {
                let mut v = arc_points(8.0, 7.0, 4.2, 180.0, 360.0);
                v.extend_from_slice(&[(12.2, 10.3), (13.6, 12.0), (2.4, 12.0), (3.8, 10.3)]);
                self.poly(&pts(&v), true, lw, c, 1.0);
                self.poly(&pts(&arc_points(8.0, 12.4, 1.7, 0.0, 180.0)), false, lw, c, 1.0);
            }
            Icon::Contrast => {
                let (cx, cy) = pt(8.0, 8.0);
                self.ring(cx, cy, 5.8 * k, lw, c, 1.0);
                let ((scx, scy), r) = (self.centre(cx, cy), 5.8 * k * self.s);
                fill_with(self.pic, scx - r - 1.0, scy - r - 1.0, scx + 1.0, scy + r + 1.0, c, |px, py| {
                    coverage((px - scx).hypot(py - scy) - r) * (scx - px + 0.5).clamp(0.0, 1.0)
                });
            }
            Icon::Sliders => {
                self.poly(&pts(&[(2.0, 5.0), (14.0, 5.0)]), false, lw, c, 1.0);
                self.poly(&pts(&[(2.0, 11.0), (14.0, 11.0)]), false, lw, c, 1.0);
                for (kx, ky) in [(10.5, 5.0), (5.5, 11.0)] {
                    let (a, b) = pt(kx, ky);
                    let bg = self.pal.bg;
                    self.circle(a, b, 2.2 * k, bg, 1.0);
                    self.ring(a, b, 2.0 * k, lw, c, 1.0);
                }
            }
            Icon::Shield => {
                let v = [(8.0, 1.6), (13.4, 3.5), (13.4, 7.6), (12.9, 10.2), (11.0, 12.5), (8.0, 14.4), (5.0, 12.5), (3.1, 10.2), (2.6, 7.6), (2.6, 3.5)];
                self.poly(&pts(&v), true, lw, c, 1.0);
                self.poly(&pts(&[(5.5, 8.0), (7.3, 9.8), (10.6, 6.3)]), false, lw, c, 1.0);
            }
            Icon::Bulb => {
                let mut v = arc_points(8.0, 6.4, 4.6, 135.0, 405.0);
                v.extend_from_slice(&[(10.0, 11.4), (6.0, 11.4)]);
                self.poly(&pts(&v), true, lw, c, 1.0);
                self.poly(&pts(&[(6.3, 13.6), (9.7, 13.6)]), false, lw, c, 1.0);
            }
            Icon::Refresh => {
                // Clockwise, open on the right; the arrowhead's corner is the line's end.
                let mut v = arc_points(8.0, 8.0, 5.4, 20.0, 318.0);
                v.push((13.5, 5.5));
                self.poly(&pts(&v), false, lw, c, 1.0);
                self.poly(&pts(&[(13.5, 1.5), (13.5, 5.5), (9.5, 5.5)]), false, lw, c, 1.0);
            }
            Icon::Dots => {
                for dx in [3.0, 8.0, 13.0] {
                    let (a, b) = pt(dx, 8.0);
                    self.circle(a, b, 1.25 * k, c, 1.0);
                }
            }
            Icon::Chevron => self.poly(&pts(&[(4.0, 6.0), (8.0, 10.0), (12.0, 6.0)]), false, lw, c, 1.0),
            Icon::Check => self.poly(&pts(&[(3.0, 8.5), (6.3, 11.8), (13.0, 4.8)]), false, lw * 1.1, c, 1.0),
            Icon::Screen => {
                let (a, b) = (bx + 1.5 * k, by + 2.5 * k);
                self.stroke(a, b, 13.0 * k, 9.0 * k, 1.6 * k, lw, c, 1.0);
                self.poly(&pts(&[(8.0, 11.5), (8.0, 14.0)]), false, lw, c, 1.0);
                self.poly(&pts(&[(5.5, 14.0), (10.5, 14.0)]), false, lw, c, 1.0);
                let (a, b) = (bx + 3.6 * k, by + 4.6 * k);
                self.fill(a, b, 4.4 * k, 2.4 * k, 1.2 * k, c, 1.0);
            }
            Icon::Download => {
                self.poly(&pts(&[(8.0, 2.0), (8.0, 10.5)]), false, lw, c, 1.0);
                self.poly(&pts(&[(4.5, 7.2), (8.0, 10.7), (11.5, 7.2)]), false, lw, c, 1.0);
                self.poly(&pts(&[(2.5, 13.8), (13.5, 13.8)]), false, lw, c, 1.0);
            }
            Icon::Out => {
                self.poly(&pts(&[(7.0, 3.2), (3.6, 3.2), (2.6, 4.2), (2.6, 12.4), (3.6, 13.4), (11.8, 13.4), (12.8, 12.4), (12.8, 9.0)]), false, lw, c, 1.0);
                self.poly(&pts(&[(9.4, 2.4), (13.6, 2.4), (13.6, 6.6)]), false, lw, c, 1.0);
                self.poly(&pts(&[(13.6, 2.4), (7.4, 8.6)]), false, lw, c, 1.0);
            }
        }
    }

    /// A small ">" (opens a page), its left side middle at (x, y).
    fn into(&mut self, x: f32, y: f32, c: Rgb) {
        self.poly(&[(x, y - 4.0), (x + 4.0, y), (x, y + 4.0)], false, 1.3, c, 1.0);
    }

    /// An RGBA picture (a taskbar icon), its top-left at (x, y) DIPs, 1:1 pixels.
    fn rgba(&mut self, px: &[u8], size: usize, x: f32, y: f32) {
        let (ox, oy) = ((x * self.s).round() as isize, ((y + self.dy) * self.s).round() as isize);
        let (w, h) = self.pic.dims();
        for iy in 0..size {
            for ix in 0..size {
                let p = &px[(iy * size + ix) * 4..][..4];
                let (tx, ty) = (ox + ix as isize, oy + iy as isize);
                if p[3] == 0 || tx < 0 || ty < 0 || tx as usize >= w || ty as usize >= h {
                    continue;
                }
                self.pic.blend(tx as usize, ty as usize, rgbf([p[0], p[1], p[2]]), p[3] as f32 / 255.0);
            }
        }
    }

    /// Words wrapped to `w`, one line every `line_h`; returns the height used.
    fn para(&mut self, s: &str, x: f32, y: f32, w: f32, size: f32, weight: u16, c: Rgb, line_h: f32) -> f32 {
        let lines = self.wrap(s, size, weight, w);
        for (i, l) in lines.iter().enumerate() {
            self.text(l, x, y + i as f32 * line_h, w, line_h, size, weight, c, Align::Left);
        }
        lines.len() as f32 * line_h
    }

    fn card(&mut self, x: f32, y: f32, w: f32, h: f32) {
        let pal = self.pal;
        self.fill(x, y, w, h, 8.0, pal.card, 1.0);
        self.stroke(x, y, w, h, 8.0, 1.0, pal.border, 1.0);
    }

    fn title(&mut self, s: &str, x: f32, y: f32, w: f32) {
        let c = self.pal.text;
        self.text(s, x, y, w, 24.0, 15.0, 600, c, Align::Left);
    }

    /// The number for a taskbar icon preview, as Windows would draw it.
    fn digits(&mut self, text: &str, digit_h: usize, max_w: usize) -> Mask {
        let mut px = digit_h as f32 * 1.45;
        while px > 4.0 {
            let m = self.t.text(text, px, 700);
            let rows: Vec<usize> = (0..m.h).filter(|&y| (0..m.w).any(|x| m.at(x, y) > 40)).collect();
            let cols: Vec<usize> = (0..m.w).filter(|&x| (0..m.h).any(|y| m.at(x, y) > 40)).collect();
            let (Some(&y0), Some(&y1), Some(&x0), Some(&x1)) = (rows.first(), rows.last(), cols.first(), cols.last()) else {
                return Mask::default();
            };
            if y1 + 1 - y0 <= digit_h && x1 + 1 - x0 <= max_w {
                let mut a = Vec::new();
                for y in y0..=y1 {
                    a.extend_from_slice(&m.a[y * m.w + x0..y * m.w + x1 + 1]);
                }
                return Mask { w: x1 + 1 - x0, h: y1 + 1 - y0, a };
            }
            px -= 0.5;
        }
        Mask::default()
    }
}

fn tone_color(p: &Pal, tone: Tone) -> Rgb {
    match tone {
        Tone::Normal => p.text,
        Tone::Low => p.low,
        Tone::Critical => p.critical,
        Tone::Charging => p.charging,
        Tone::Off => p.off,
    }
}

fn device_color(p: &Pal, d: &Device) -> Rgb {
    p.devices[d.e.color.min(5)]
}

fn inks(p: &'static Pal, d: &Device) -> impl Fn(Ink) -> Rgb {
    let normal = device_color(p, d);
    move |i| match i {
        Ink::Normal => normal,
        Ink::Low => p.low,
        Ink::Charging => p.charging,
        Ink::Off => p.off,
    }
}

// ------------------------------------------------------------------ controls

fn button(p: &mut P, ui: &Ui, label: &str, x: f32, y: f32, w: f32, h: f32, hit: Hit, accent: bool) {
    let pal = p.pal;
    let hovered = ui.hover.as_ref() == Some(&hit);
    if accent {
        p.fill(x, y, w, h, 4.0, if hovered { pal.accent_hover } else { pal.accent }, 1.0);
        p.text(label, x, y, w, h, 14.0, 600, pal.on_accent, Align::Center);
    } else {
        p.fill(x, y, w, h, 4.0, if hovered { pal.control_hover } else { pal.control }, 1.0);
        p.stroke(x, y, w, h, 4.0, 1.0, pal.border, 1.0);
        p.text(label, x, y, w, h, 14.0, 400, pal.text, Align::Center);
    }
    p.hit(x, y, w, h, hit);
}

/// A button as wide as its label; returns its width.
fn button_fit(p: &mut P, ui: &Ui, label: &str, x: f32, y: f32, h: f32, hit: Hit, accent: bool) -> f32 {
    let w = p.measure(label, 14.0, if accent { 600 } else { 400 }) + 36.0;
    button(p, ui, label, x, y, w, h, hit, accent);
    w
}

fn switch(p: &mut P, x: f32, y: f32, on: bool) {
    let pal = p.pal;
    let (x, y) = p.on_pixel(x, y);
    if on {
        p.fill(x, y, 40.0, 20.0, 10.0, pal.accent, 1.0);
        p.circle(x + 30.0, y + 10.0, 6.0, pal.on_accent, 1.0);
    } else {
        p.stroke(x, y, 40.0, 20.0, 10.0, 1.0, pal.sub, 1.0);
        p.circle(x + 10.0, y + 10.0, 6.0, pal.sub, 1.0);
    }
}

/// A row with a title, maybe a line under it, and a switch on the right; the
/// whole row toggles. Returns its height.
fn switch_row(p: &mut P, ui: &Ui, x: f32, y: f32, w: f32, title: &str, sub: Option<&str>, on: bool, hit: Hit) -> f32 {
    let pal = p.pal;
    let lines = sub.map(|s| p.wrap(s, 12.5, 400, w - 64.0)).unwrap_or_default();
    let h = 24.0 + lines.len() as f32 * 18.0;
    if ui.hover.as_ref() == Some(&hit) {
        p.fill(x - 8.0, y - 6.0, w + 16.0, h + 12.0, 4.0, pal.card_hover, 1.0);
    }
    p.text(title, x, y, w - 64.0, 24.0, 14.0, 400, pal.text, Align::Left);
    for (i, l) in lines.iter().enumerate() {
        p.text(l, x, y + 24.0 + i as f32 * 18.0, w - 64.0, 18.0, 12.5, 400, pal.sub, Align::Left);
    }
    switch(p, x + w - 40.0, y + 2.0, on);
    p.hit(x - 8.0, y - 6.0, w + 16.0, h + 12.0, hit);
    h
}

/// How tall `switch_row` draws, without drawing it.
fn switch_h(p: &mut P, w: f32, sub: Option<&str>) -> f32 {
    24.0 + sub.map_or(0, |s| p.wrap(s, 12.5, 400, w - 64.0).len()) as f32 * 18.0
}

/// How wide `segmented` draws `items`.
fn segmented_w(p: &mut P, items: &[(&str, Hit, bool)]) -> f32 {
    items.iter().map(|(l, _, _)| p.measure(l, 13.5, 600) + 28.0).sum::<f32>() + 8.0
}

/// A label and its choices: side by side when they fit in `w`, else the
/// choices under the label. Returns the height used.
fn labeled_choices(p: &mut P, ui: &Ui, label: &str, x: f32, y: f32, w: f32, items: &[(&str, Hit, bool)]) -> f32 {
    let pal = p.pal;
    let sw = segmented_w(p, items);
    let lw = p.measure(label, 14.0, 400);
    if lw + 16.0 + sw <= w {
        p.text(label, x, y, w - sw - 16.0, 34.0, 14.0, 400, pal.text, Align::Left);
        segmented(p, ui, x + w, y, items);
        34.0
    } else {
        p.text(label, x, y, w, 34.0, 14.0, 400, pal.text, Align::Left);
        segmented(p, ui, x + sw.min(w), y + 34.0, items);
        70.0
    }
}

/// The extra height `labeled_choices` takes when the choices go under the label.
fn choices_extra(p: &mut P, label: &str, w: f32, items: &[(&str, Hit, bool)]) -> f32 {
    if p.measure(label, 14.0, 400) + 16.0 + segmented_w(p, items) <= w {
        0.0
    } else {
        36.0
    }
}

/// Buttons left to right, on more lines when they don't fit in `w`. Returns the height used.
fn button_flow(p: &mut P, ui: &Ui, items: &[(&str, Hit)], x: f32, y: f32, w: f32) -> f32 {
    let (mut bx, mut by) = (x, y);
    for (label, hit) in items {
        let bw = p.measure(label, 14.0, 400) + 32.0;
        if bx > x && bx + bw > x + w {
            bx = x;
            by += 42.0;
        }
        bx += button_fit(p, ui, label, bx, by, 34.0, hit.clone(), false) + 8.0;
    }
    by + 34.0 - y
}

/// How tall `button_flow` draws, without drawing.
fn button_flow_h(p: &mut P, items: &[(&str, Hit)], w: f32) -> f32 {
    let (mut bx, mut rows) = (0.0, 1);
    for (label, _) in items {
        let bw = p.measure(label, 14.0, 400) + 32.0;
        if bx > 0.0 && bx + bw > w {
            bx = 0.0;
            rows += 1;
        }
        bx += bw + 8.0;
    }
    34.0 + (rows - 1) as f32 * 42.0
}

/// Choices side by side, the chosen one filled. Right-aligned at `right`.
fn segmented(p: &mut P, ui: &Ui, right: f32, y: f32, items: &[(&str, Hit, bool)]) {
    let pal = p.pal;
    // Measured bold: the chosen one is drawn bold and must keep its room.
    let widths: Vec<f32> = items.iter().map(|(l, _, _)| p.measure(l, 13.5, 600) + 28.0).collect();
    let total: f32 = widths.iter().sum::<f32>() + 8.0;
    let x0 = right - total;
    p.fill(x0, y, total, 34.0, 6.0, pal.field, 1.0);
    p.stroke(x0, y, total, 34.0, 6.0, 1.0, pal.border, 1.0);
    let mut x = x0 + 4.0;
    for ((label, hit, on), w) in items.iter().zip(&widths) {
        let hovered = ui.hover.as_ref() == Some(hit);
        if *on {
            p.fill(x, y + 4.0, *w, 26.0, 4.0, pal.accent, 1.0);
        } else if hovered {
            p.fill(x, y + 4.0, *w, 26.0, 4.0, pal.control_hover, 1.0);
        }
        p.text(label, x, y + 4.0, *w, 26.0, 13.5, if *on { 600 } else { 400 }, if *on { pal.on_accent } else { pal.text }, Align::Center);
        p.hit(x, y + 4.0, *w, 26.0, hit.clone());
        x += w;
    }
}

/// A field that opens a list of choices.
fn dropdown(p: &mut P, ui: &Ui, label: &str, x: f32, y: f32, w: f32, hit: Hit) {
    let pal = p.pal;
    let hovered = ui.hover.as_ref() == Some(&hit);
    p.fill(x, y, w, 34.0, 4.0, if hovered { pal.control_hover } else { pal.field }, 1.0);
    p.stroke(x, y, w, 34.0, 4.0, 1.0, pal.border, 1.0);
    p.text(label, x + 12.0, y, w - 40.0, 34.0, 14.0, 400, pal.text, Align::Left);
    p.icon(Icon::Chevron, x + w - 26.0, y + 9.0, 16.0, pal.sub);
    p.hit(x, y, w, 34.0, hit);
}

/// A slider for a warning level; returns its track (window pixels).
fn slider(p: &mut P, ui: &Ui, x: f32, y: f32, w: f32, value: u8, hit: Hit) -> (f32, f32) {
    let pal = p.pal;
    let (tx0, tx1) = (x + 10.0, x + w - 10.0);
    let k = (value.clamp(WARN_MIN, WARN_MAX) - WARN_MIN) as f32 / (WARN_MAX - WARN_MIN) as f32;
    let kx = tx0 + (tx1 - tx0) * k;
    p.fill(tx0, y - 2.0, tx1 - tx0, 4.0, 2.0, pal.track, 1.0);
    p.fill(tx0, y - 2.0, kx - tx0, 4.0, 2.0, pal.accent_ink, 1.0);
    p.circle(kx, y, 10.0, pal.control, 1.0);
    p.ring(kx, y, 10.0, 1.0, pal.border, 1.0);
    let hovered = ui.hover.as_ref() == Some(&hit);
    p.circle(kx, y, if hovered { 7.0 } else { 6.0 }, pal.accent_ink, 1.0);
    p.hit(x, y - 14.0, w, 28.0, hit);
    (tx0 * p.s, tx1 * p.s)
}

// ------------------------------------------------------------------ the frame

/// Draw the whole window, `w`×`h` pixels at `s` pixels per DIP.
pub fn render(v: &View, ui: &Ui, w: usize, h: usize, s: f32, dark: bool, t: &mut dyn Text) -> Out {
    let pal = pal(dark);
    let mut pic = Picture::new(w, h);
    let bg = [(pal.bg[2] * 255.0) as u8, (pal.bg[1] * 255.0) as u8, (pal.bg[0] * 255.0) as u8, 255];
    for px in pic.bgra.chunks_exact_mut(4) {
        px.copy_from_slice(&bg);
    }
    let mut p = P::new(&mut pic, s, pal, t);
    p.dy = -(ui.scroll * s).round() / s;
    let focus = |nav: bool| ui.focus.as_ref().filter(|(n, _)| ui.ring && *n == nav).map(|(_, h)| h.clone());
    p.focus = focus(false);
    let (win_w, win_h) = (w as f32 / s, h as f32 / s);

    // The content, scrolled; the menu on the left is drawn over it afterwards.
    let x0 = NAV_W + PAD;
    let cw = (win_w - NAV_W - 2.0 * PAD).clamp(200.0, MAX_CONTENT);
    let mut f = Frame { name_field: None, sliders: Vec::new(), drop: None };
    let device = match &ui.page {
        Page::Device(k) => v.devices.iter().find(|d| &d.key == k),
        _ => None,
    };
    let content_h = match (&ui.page, device) {
        (Page::Device(_), Some(d)) => device_page(&mut p, v, ui, d, x0, cw, &mut f),
        (Page::Add, _) => add_page(&mut p, v, ui, x0, cw),
        (Page::Help(_), _) if v.help.is_some() => help_page(&mut p, v.help.as_ref().unwrap(), ui, x0, cw, &mut f),
        (Page::Ask, _) => ask_page(&mut p, v, ui, x0, cw),
        (Page::Alerts, _) => alerts_page(&mut p, v, ui, x0, cw, &mut f),
        (Page::Overlay, _) => overlay_page(&mut p, v, ui, x0, cw),
        (Page::Look, _) => look_page(&mut p, v, ui, x0, cw),
        (Page::Settings, _) => settings_page(&mut p, v, ui, x0, cw),
        (Page::Fix, _) => fix_page(&mut p, v, ui, x0, cw),
        _ => list_page(&mut p, v, ui, x0, cw, &mut f),
    };

    p.focus_ring();
    let page = std::mem::take(&mut p.said);
    p.dy = 0.0;
    p.focus = focus(true);
    nav(&mut p, v, ui, win_h);
    p.focus_ring();
    let mut nodes = nodes(std::mem::take(&mut p.said), true, v, ui);
    nodes.extend(self::nodes(page, false, v, ui));
    let hits = std::mem::take(&mut p.hits);
    Out { picture: pic, hits, content_h, name_field: f.name_field, sliders: f.sliders, drop: f.drop, nodes }
}

/// What was drawn as a list: the texts on a control are its name, the lines
/// of a paragraph are one text.
fn nodes(said: Vec<Said>, nav: bool, v: &View, ui: &Ui) -> Vec<Node<Hit>> {
    let hits: Vec<(usize, Rect)> = said.iter().enumerate().filter_map(|(i, s)| if let Said::Hit { rect, .. } = s { Some((i, *rect)) } else { None }).collect();
    let mut names: Vec<Vec<String>> = vec![Vec::new(); said.len()];
    let mut out: Vec<Node<Hit>> = Vec::new();
    // Where the last text started, and its size: is the next line its continuation?
    let mut line: Option<(f32, f32, f32, f32, u16)> = None;
    // Each text goes to the smallest control under its middle.
    for s in &said {
        let Said::Text { s, rect, .. } = s else { continue };
        let (cx, cy) = (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
        let on = hits.iter().filter(|(_, r)| r.contains(cx, cy)).min_by(|a, b| (a.1.w * a.1.h).total_cmp(&(b.1.w * b.1.h)));
        if let Some((i, _)) = on {
            names[*i].push(s.clone());
        }
    }
    for (i, s) in said.into_iter().enumerate() {
        match s {
            Said::Text { s, rect, size, weight } => {
                let (cx, cy) = (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
                if hits.iter().any(|(_, r)| r.contains(cx, cy)) {
                    continue;
                }
                let follows = line.is_some_and(|(x, y, h, z, w)| (x - rect.x).abs() < 2.0 && rect.y > y && rect.y - y < h * 1.7 && (z, w) == (size, weight));
                line = Some((rect.x, rect.y, rect.h, size, weight));
                match out.last_mut().filter(|n| follows && n.hit.is_none()) {
                    Some(n) => {
                        n.name = format!("{} {s}", n.name);
                        n.rect.w = n.rect.w.max(rect.w);
                        n.rect.h = rect.y + rect.h - n.rect.y;
                    }
                    None => out.push(Node { rect, role: Role::Text, name: s, on: false, value: String::new(), nav, hit: None }),
                }
            }
            Said::Hit { rect, hit } => {
                line = None;
                // Two buttons that do the same are one stop.
                if out.iter().any(|n| n.hit.as_ref() == Some(&hit)) {
                    continue;
                }
                let (role, on, value) = state(v, ui, &hit);
                let name = spoken(v, ui, &hit, &std::mem::take(&mut names[i]).join(", "), &value);
                out.push(Node { rect, role, name, on, value, nav, hit: Some(hit) });
            }
        }
    }
    out
}

/// What a control is, whether it's on or chosen, and what it's set to.
fn state(v: &View, ui: &Ui, hit: &Hit) -> (Role, bool, String) {
    let device = match &ui.page {
        Page::Device(k) => v.devices.iter().find(|d| &d.key == k),
        _ => None,
    };
    let e = |f: fn(&crate::prefs::Effective) -> bool| device.is_some_and(|d| f(&d.e));
    let (l, o) = (&v.look, &v.overlay);
    let check = |on: bool| (Role::Check, on, String::new());
    let radio = |on: bool| (Role::Radio, on, String::new());
    let button = (Role::Button, false, String::new());
    let link = (Role::Link, false, String::new());
    let menu = |value: String| (Role::Menu, false, value);
    let slider = |value: u8| (Role::Slider, false, pct(value));
    match hit {
        Hit::Go(page) => (Role::Link, *page == ui.page, String::new()),
        Hit::Sort | Hit::More(_) | Hit::OvGames => menu(String::new()),
        Hit::Open(_) | Hit::Back | Hit::Issues | Hit::Discord | Hit::AskFor(_) | Hit::AskOpen | Hit::HelpGitHub | Hit::HelpDiscord | Hit::ShareGitHub | Hit::ShareDiscord => link,
        Hit::Refresh | Hit::Remind | Hit::ShowHidden | Hit::CancelRemind | Hit::UpdateNow | Hit::OvTry | Hit::Fix(_) | Hit::Report => button,
        Hit::StartScan | Hit::ShowCaught | Hit::CancelScan | Hit::UseThis | Hit::ScanAgain | Hit::AskScan | Hit::AskStop | Hit::AskCopy | Hit::Right(_) | Hit::ShareClose | Hit::HideUnread(_) => button,
        Hit::Range(r) => radio(ui.range == *r),
        Hit::Icon(k) => radio(device.is_some_and(|d| d.e.kind == *k)),
        Hit::Color(i) => radio(device.is_some_and(|d| d.e.color == *i)),
        Hit::Tray => check(e(|e| e.tray)),
        Hit::LowAlert => check(e(|e| e.low_alert)),
        Hit::Charged => check(e(|e| e.charged_alert)),
        Hit::PadLevel => check(device.is_some_and(|d| d.asks == Some(true))),
        Hit::Sound => menu(device.map_or_else(String::new, |d| crate::prefs::sound_label(d.e.sound).to_string())),
        Hit::Slider => slider(device.map_or(0, |d| d.e.warn)),
        Hit::DefaultSlider => slider(v.defaults.warn),
        Hit::StartSlider => slider(l.start_below),
        Hit::Name => (Role::Edit, false, String::new()),
        Hit::TrayStyle(s) => radio(l.tray == *s),
        Hit::IconSize(z) => radio(l.icon_size == *z),
        Hit::Colours(c) => radio(l.colours == *c),
        Hit::Theme(t) => radio(l.theme == *t),
        Hit::Panel(s) => radio(l.panel == *s),
        Hit::Updates(u) => radio(l.updates == *u),
        Hit::QuietGames => check(l.quiet_games),
        Hit::Evening => check(l.evening),
        Hit::StartReminder => check(l.start_reminder),
        Hit::DefaultLow => check(v.defaults.low_alerts),
        Hit::DefaultCharged => check(v.defaults.charged_alerts),
        Hit::Overlay => check(o.on),
        Hit::OvStyle(s) => radio(o.style == *s),
        Hit::OvWhen(w) => radio(o.when == *w),
        Hit::OvCorner(c) => radio(o.corner == *c),
        Hit::OvSize(z) => radio(o.size == *z),
        Hit::OvScreen => menu(screen_label(o.screen)),
        Hit::OvHide => check(o.hide_from_capture),
        Hit::OvSound => check(o.sound),
        Hit::OvDevice(k) => check(v.devices.iter().any(|d| &d.key == k && on_overlay(v, d))),
        Hit::Autostart => check(v.autostart),
        Hit::HideOff => check(v.hide_offline),
        Hit::Language => menu(l.language.label()),
        Hit::Found(k) => radio(v.add.target.as_ref() == Some(k)),
        Hit::Candidate(i) => radio(ui.pick == *i),
        Hit::AskPick(k) => radio(v.ask.state.target.as_ref() == Some(k)),
        Hit::AskProblem(q) => radio(v.ask.state.problem == *q),
        Hit::AskTick => check(if matches!(ui.page, Page::Help(_)) { v.help.as_ref().is_some_and(|h| h.with_scan) } else { v.ask.state.with_scan }),
    }
}

/// What a screen reader says for a control: the words on it, with what they're
/// about when they don't say it alone, or words for a picture.
fn spoken(v: &View, ui: &Ui, hit: &Hit, on_it: &str, value: &str) -> String {
    let about = |what: &str| if on_it.is_empty() { what.to_string() } else { format!("{what}, {on_it}") };
    match hit {
        Hit::More(k) => {
            let device = v.devices.iter().find(|d| &d.key == k).map(|d| d.e.name.as_str());
            let name = device.or_else(|| v.unread.iter().find(|u| &u.key == k).map(|u| u.name.as_str()));
            trf("More for {}", &[&name.unwrap_or("")])
        }
        Hit::Go(Page::Help(k)) | Hit::HideUnread(k) => about(v.unread.iter().find(|u| &u.key == k).map_or("", |u| u.name.as_str())),
        Hit::Back => tr("Devices").to_string(),
        Hit::Open(k) if ui.page == Page::List => v.devices.iter().find(|d| &d.key == k).map_or_else(String::new, |d| device_words(v, d)),
        Hit::Icon(k) => format!("{}, {}", tr("Icon"), k.label()),
        Hit::Color(i) => format!("{}, {}", tr("Colour"), [tr("Blue"), tr("Teal"), tr("Violet"), tr("Pink"), tr("Orange"), tr("Grey")][(*i).min(5)]),
        Hit::Slider | Hit::DefaultSlider => tr("Warn me at").to_string(),
        Hit::StartSlider => tr("Devices under").to_string(),
        Hit::Name if matches!(ui.page, Page::Help(_)) => tr("Brand and model, as on the box").to_string(),
        Hit::Name => tr("Name").to_string(),
        Hit::Right(Answer::Closed) => tr("Close").to_string(),
        Hit::Right(_) => format!("{}, {on_it}", tr("Is this level right?")),
        Hit::OvCorner(c) => format!("{}, {}", tr("Corner"), c.label()),
        // Only its arrow when the window is narrow.
        Hit::Refresh => tr("Refresh").to_string(),
        // The words on it are its value.
        Hit::Sound => tr("Sound").to_string(),
        Hit::Language => tr("Language").to_string(),
        Hit::OvScreen => tr("Screen").to_string(),
        Hit::IconSize(_) => about(tr("Icon size")),
        Hit::Colours(_) => about(tr("Colours")),
        Hit::Theme(_) => about(tr("Theme")),
        Hit::Panel(_) => about(tr("Panel")),
        Hit::Updates(_) => about(tr("Updates")),
        Hit::Range(_) => about(tr("Battery history")),
        Hit::OvSize(_) => about(tr("Size")),
        Hit::Fix(f) => match v.fix.rows.iter().find(|r| r.fix == *f) {
            Some(r) => about(&r.title),
            None => on_it.to_string(),
        },
        _ if on_it.is_empty() => value.to_string(),
        // Not the "+" or the arrow in front.
        _ => on_it.trim_start_matches(['+', '\u{2039}', ' ']).to_string(),
    }
}

/// A device in one breath: "PRO Wireless, 18%, Low · about 3 h left".
fn device_words(v: &View, d: &Device) -> String {
    format!("{}, {}, {}", d.e.name, d.pct(), panel_sub(v, d))
}

/// What a page tells the window besides the picture.
struct Frame {
    name_field: Option<Rect>,
    sliders: Vec<((f32, f32), SliderFor)>,
    drop: Option<Option<String>>,
}

fn nav(p: &mut P, v: &View, ui: &Ui, win_h: f32) {
    let pal = p.pal;
    p.fill(0.0, 0.0, NAV_W, win_h, 0.0, pal.bg, 1.0);
    p.logo(24.0, 23.0, 18.0);
    p.text("Voltray", 52.0, 16.0, NAV_W - 60.0, 32.0, 14.0, 600, pal.text, Align::Left);

    let on = |page: &Page| match (&ui.page, page) {
        (Page::Device(_), Page::List) | (Page::Ask, Page::Add) | (Page::Fix, Page::Settings) => true,
        (a, b) => a == b,
    };
    let items = [
        (tr("Devices"), Icon::Grid, Page::List),
        (tr("Add a device"), Icon::Plus, Page::Add),
        (tr("Alerts"), Icon::Bell, Page::Alerts),
        (tr("In-game overlay"), Icon::Screen, Page::Overlay),
        (tr("Make it yours"), Icon::Contrast, Page::Look),
        (tr("Settings"), Icon::Sliders, Page::Settings),
    ];
    let mut y = 68.0;
    for (label, ic, page) in items {
        let selected = on(&page);
        let hit = Hit::Go(page);
        let hovered = ui.hover.as_ref() == Some(&hit);
        if selected || hovered {
            p.fill(8.0, y, NAV_W - 16.0, 36.0, 4.0, pal.nav_sel, if selected { 1.0 } else { 0.7 });
        }
        if selected {
            p.fill(8.0, y + 10.0, 3.0, 16.0, 1.5, pal.accent_ink, 1.0);
        }
        p.icon(ic, 24.0, y + 10.0, 16.0, pal.text);
        p.text(label, 52.0, y, NAV_W - 68.0, 36.0, 14.0, if selected { 600 } else { 400 }, pal.text, Align::Left);
        p.hit(8.0, y, NAV_W - 16.0, 36.0, hit);
        y += 40.0;
    }

    // Privacy, under the menu.
    let (title, body) = if v.look.updates.on() {
        (tr("Offline"), tr("Your data stays on your PC. Only asks GitHub for new versions."))
    } else {
        (tr("Offline"), tr("Your data stays on your PC. Nothing is ever sent."))
    };
    let lines = p.wrap(body, 12.5, 400, NAV_W - 24.0 - 32.0);
    let box_h = 14.0 + 20.0 + 4.0 + lines.len() as f32 * 18.0 + 14.0;
    let by = y + 20.0;
    p.fill(12.0, by, NAV_W - 24.0, box_h, 8.0, pal.card, 1.0);
    p.icon(Icon::Shield, 26.0, by + 16.0, 15.0, pal.charging);
    p.text(title, 48.0, by + 13.0, NAV_W - 76.0, 20.0, 13.0, 600, pal.text, Align::Left);
    for (i, l) in lines.iter().enumerate() {
        p.text(l, 26.0, by + 38.0 + i as f32 * 18.0, NAV_W - 50.0, 18.0, 12.5, 400, pal.sub, Align::Left);
    }
    // The Discord, at the bottom. In a window too low for both, it takes the
    // version's place (Settings says it too).
    let fits = by + box_h + 8.0 <= win_h - 78.0;
    let dy = if fits { win_h - 78.0 } else { (by + box_h + 6.0).max(win_h - 78.0) };
    if ui.hover.as_ref() == Some(&Hit::Discord) {
        p.fill(8.0, dy, NAV_W - 16.0, 36.0, 4.0, pal.nav_sel, 0.7);
    }
    p.discord(32.0, dy + 18.0, 18.0);
    p.text(tr("Join us on Discord"), 52.0, dy, NAV_W - 92.0, 36.0, 14.0, 400, pal.text, Align::Left);
    p.icon(Icon::Out, NAV_W - 36.0, dy + 12.0, 12.0, pal.faint);
    p.hit(8.0, dy, NAV_W - 16.0, 36.0, Hit::Discord);
    if fits {
        p.text(&trf("Version {}", &[&env!("CARGO_PKG_VERSION")]), 24.0, win_h - 30.0, NAV_W - 40.0, 18.0, 12.0, 400, pal.faint, Align::Left);
    }
}

/// A page's big title (and maybe a line under it); returns where the content starts.
fn page_title(p: &mut P, title: &str, sub: Option<&str>, x0: f32, cw: f32) -> f32 {
    let pal = p.pal;
    p.text(title, x0, 28.0, cw, 40.0, 28.0, 600, pal.text, Align::Left);
    if let Some(s) = sub {
        let lines = p.wrap(s, 13.0, 400, cw);
        for (i, l) in lines.iter().take(2).enumerate() {
            p.text(l, x0, 70.0 + i as f32 * 18.0, cw, 20.0, 13.0, 400, pal.sub, Align::Left);
        }
        110.0 + 18.0 * (lines.len().clamp(1, 2) - 1) as f32
    } else {
        92.0
    }
}

// ------------------------------------------------------------------ devices

fn list_page(p: &mut P, v: &View, ui: &Ui, x0: f32, cw: f32, f: &mut Frame) -> f32 {
    let pal = p.pal;
    // Sort, Refresh, Add a device: right-aligned next to the title, or under
    // it when the window is too narrow for both (longer words in French).
    let add_w = p.measure(tr("+  Add a device"), 14.0, 600) + 32.0;
    let mut ref_w = p.measure(tr("Refresh"), 14.0, 400) + 54.0;
    let sort = trf("Sort: {}", &[&v.look.sort.label()]);
    let sort_w = p.measure(&sort, 14.0, 400) + 52.0;
    // Still too wide at the narrowest window: Refresh keeps only its arrow.
    let refresh_word = add_w + ref_w + sort_w + 16.0 <= cw;
    if !refresh_word {
        ref_w = 48.0;
    }
    let buttons_w = add_w + ref_w + sort_w + 16.0;
    let subtitle = hm::subtitle(v);
    let title_w = p.measure(tr("Devices"), 28.0, 600).max(p.measure(&subtitle, 13.0, 400).min(300.0));
    let below = cw - buttons_w - 24.0 < title_w;
    let (by, head_w) = if below { (102.0, cw) } else { (38.0, cw - buttons_w - 24.0) };
    p.text(tr("Devices"), x0, 28.0, head_w, 40.0, 28.0, 600, pal.text, Align::Left);
    p.text(&subtitle, x0, 70.0, head_w, 20.0, 13.0, 400, pal.sub, Align::Left);

    let mut bx = x0 + cw - add_w;
    button(p, ui, tr("+  Add a device"), bx, by, add_w, 34.0, Hit::Go(Page::Add), true);
    bx -= ref_w + 8.0;
    button(p, ui, "", bx, by, ref_w, 34.0, Hit::Refresh, false);
    p.icon(Icon::Refresh, bx + 16.0, by + 9.0, 16.0, pal.text);
    if refresh_word {
        p.text(tr("Refresh"), bx + 40.0, by, ref_w - 48.0, 34.0, 14.0, 400, pal.text, Align::Left);
    }
    bx -= sort_w + 8.0;
    button(p, ui, "", bx, by, sort_w, 34.0, Hit::Sort, false);
    p.text(&sort, bx + 14.0, by, sort_w - 40.0, 34.0, 14.0, 400, pal.text, Align::Left);
    p.icon(Icon::Chevron, bx + sort_w - 30.0, by + 9.0, 16.0, pal.text);

    let mut y = if below { 152.0 } else { 110.0 };
    if let Some((text, action)) = v.update.banner() {
        let bw = action.map_or(0.0, |a| p.measure(a, 14.0, 600) + 36.0);
        let lines = p.wrap(&text, 14.0, 400, cw - 72.0 - bw - 16.0);
        let th = (lines.len() as f32 * 20.0 + 28.0).max(58.0);
        p.fill(x0, y, cw, th, 6.0, pal.card, 1.0);
        p.fill(x0, y, cw, th, 6.0, pal.accent, 0.10);
        p.stroke(x0, y, cw, th, 6.0, 1.0, pal.accent_ink, 0.45);
        p.icon(Icon::Download, x0 + 18.0, y + th / 2.0 - 8.0, 16.0, pal.accent_ink);
        let ty = y + (th - lines.len() as f32 * 20.0) / 2.0;
        for (i, l) in lines.iter().enumerate() {
            p.text(l, x0 + 46.0, ty + i as f32 * 20.0, cw - 72.0 - bw, 20.0, 14.0, 400, pal.text, Align::Left);
        }
        if let Some(a) = action {
            button(p, ui, a, x0 + cw - bw - 16.0, y + (th - 34.0) / 2.0, bw, 34.0, Hit::UpdateNow, true);
        }
        y += th + GAP;
    }
    if let Some(tip) = hm::tip(v) {
        let label = hm::remind_label(v);
        let bw = p.measure(&label, 14.0, 400) + 32.0;
        let lines = p.wrap(&tip.text, 14.0, 400, cw - 72.0 - bw - 16.0);
        let th = (lines.len() as f32 * 20.0 + 28.0).max(58.0);
        p.fill(x0, y, cw, th, 6.0, pal.card, 1.0);
        p.fill(x0, y, cw, th, 6.0, pal.low, 0.13);
        p.stroke(x0, y, cw, th, 6.0, 1.0, pal.low, 0.45);
        p.icon(Icon::Bulb, x0 + 18.0, y + th / 2.0 - 8.0, 16.0, pal.low);
        let ty = y + (th - lines.len() as f32 * 20.0) / 2.0;
        for (i, l) in lines.iter().enumerate() {
            p.text(l, x0 + 46.0, ty + i as f32 * 20.0, cw - 72.0 - bw, 20.0, 14.0, 400, pal.text, Align::Left);
        }
        button(p, ui, &label, x0 + cw - bw - 16.0, y + (th - 34.0) / 2.0, bw, 34.0, Hit::Remind, false);
        y += th + GAP;
    }

    let cols = (((cw + GAP) / (CARD_MIN + GAP)).floor() as usize).max(1);
    let card_w = (cw - GAP * (cols - 1) as f32) / cols as f32;
    let cell = |i: usize| (x0 + (i % cols) as f32 * (card_w + GAP), y + (i / cols) as f32 * (CARD_H + GAP));
    let mut list: Vec<&Device> = v.devices.iter().filter(|d| ui.show_hidden || !d.e.hidden).collect();

    // A card being dragged: the others make room where it would go.
    let mut dragged = None;
    if let Some(dr) = &ui.drag {
        if let Some(pos) = list.iter().position(|d| d.key == dr.key) {
            dragged = Some(list.remove(pos));
            let (px, py) = (dr.at.0 / p.s, dr.at.1 / p.s + ui.scroll);
            let col = (((px - x0) / (card_w + GAP)).floor().max(0.0) as usize).min(cols - 1);
            let row = ((py - y) / (CARD_H + GAP)).floor().max(0.0) as usize;
            let at = (row * cols + col).min(list.len());
            f.drop = Some(list.get(at).map(|d| d.key.clone()));
            let (cx, cy) = cell(at);
            p.dashed(cx, cy, card_w, CARD_H, 8.0, pal.accent_ink, 0.8);
            list.insert(at, dragged.unwrap());
        }
    }
    let unread: Vec<&Unread> = v.unread_cards(ui.show_hidden).collect();
    let n = list.len() + unread.len() + 1;
    for i in 0..n {
        let (cx, cy) = cell(i);
        match list.get(i) {
            Some(d) if dragged.is_some_and(|g| g.key == d.key) => {}
            Some(d) => device_card(p, v, ui, d, cx, cy, card_w, false),
            None => match unread.get(i - list.len()) {
                Some(u) => unread_card(p, ui, u, cx, cy, card_w),
                None => add_card(p, ui, cx, cy, card_w),
            },
        }
    }
    y += n.div_ceil(cols) as f32 * (CARD_H + GAP);
    if let (Some(d), Some(dr)) = (dragged, &ui.drag) {
        let (cx, cy) = ((dr.at.0 - dr.grab.0) / p.s, (dr.at.1 - dr.grab.1) / p.s + ui.scroll);
        p.fill(cx + 2.0, cy + 6.0, card_w, CARD_H, 10.0, [0.0; 3], 0.25);
        device_card(p, v, ui, d, cx, cy, card_w, true);
    }

    // The hint's parts side by side, on more lines when narrow.
    let hint = tr("Drag to change the order.     \u{b7}\u{b7}\u{b7} on a card: rename, change icon or colour, hide.     No brand software needed.");
    let mut hx = x0;
    for part in hint.split("     ") {
        for line in p.wrap(part, 12.5, 400, cw) {
            let w = p.measure(&line, 12.5, 400);
            if hx > x0 && hx + w > x0 + cw {
                hx = x0;
                y += 20.0;
            }
            p.text(&line, hx, y, w + 4.0, 20.0, 12.5, 400, pal.faint, Align::Left);
            hx += w + 28.0;
        }
    }
    y += 26.0;
    let hidden = v.hidden_count();
    if hidden > 0 {
        let label = match (ui.show_hidden, hidden) {
            (true, _) => tr("Leave hidden devices out").to_string(),
            (false, 1) => tr("Show 1 hidden device").to_string(),
            (false, n) => trf("Show {} hidden devices", &[&n]),
        };
        let w = p.measure(&label, 13.0, 400) + 4.0;
        let hovered = ui.hover == Some(Hit::ShowHidden);
        p.text(&label, x0, y, w, 22.0, 13.0, if hovered { 600 } else { 400 }, pal.accent_ink, Align::Left);
        p.hit(x0, y, w, 22.0, Hit::ShowHidden);
        y += 26.0;
    }
    link(p, ui, not_recognised(), x0, y, Hit::Go(Page::Ask));
    y += 26.0;
    y + PAD
}

fn device_card(p: &mut P, v: &View, ui: &Ui, d: &Device, x: f32, y: f32, w: f32, lifted: bool) {
    let pal = p.pal;
    let hit = Hit::Open(d.key.clone());
    let more = Hit::More(d.key.clone());
    let hovered = !lifted && ui.drag.is_none() && (ui.hover.as_ref() == Some(&hit) || ui.hover.as_ref() == Some(&more));
    let tone = if d.e.hidden { Tone::Off } else { d.tone() };
    p.fill(x, y, w, CARD_H, 8.0, if hovered || lifted { pal.card_hover } else { pal.card }, 1.0);
    let edge = match tone {
        _ if lifted => (pal.accent_ink, 1.0),
        Tone::Low => (pal.low, 0.8),
        Tone::Critical => (pal.critical, 0.8),
        _ => (pal.border, 1.0),
    };
    p.stroke(x, y, w, CARD_H, 8.0, 1.0, edge.0, edge.1);
    let col = device_color(pal, d);
    let ink_col = if tone == Tone::Off { pal.off } else { col };
    p.fill(x + 16.0, y + 16.0, 40.0, 40.0, 8.0, ink_col, 0.18);
    p.glyph(d.e.kind, x + 36.0, y + 36.0, 20.0, ink_col);
    p.text(&d.e.name, x + 68.0, y + 16.0, w - 116.0, 20.0, 14.5, 600, pal.text, Align::Left);
    p.text(&hm::source_label(&d.source), x + 68.0, y + 36.0, w - 116.0, 18.0, 12.5, 400, pal.sub, Align::Left);
    // ⋯: rename, icon, colour, hide.
    if !lifted {
        let (mx, my) = (x + w - 44.0, y + 14.0);
        if ui.hover.as_ref() == Some(&more) {
            p.fill(mx, my, 30.0, 28.0, 4.0, pal.control_hover, 1.0);
        }
        p.icon(Icon::Dots, mx + 7.0, my + 6.0, 16.0, pal.sub);
    }

    // The level as a thin ring that fills clockwise from the top, the number inside.
    let pct_col = tone_color(pal, tone);
    let rad = 47.0;
    let (rcx, rcy) = (x + 19.0 + rad, y + 125.0);
    level_ring(p, d, rcx, rcy, rad, pct_col);

    // Right of the ring: what's going on, then its last hours of use.
    let word_col = match tone {
        Tone::Normal => pal.sub,
        Tone::Off => pal.faint,
        t => tone_color(pal, t),
    };
    let (rx, rw) = (rcx + rad + 22.0, x + w - 16.0 - (rcx + rad + 22.0));
    p.text(d.status(), rx, y + 76.0, rw, 22.0, 13.0, 600, word_col, Align::Left);
    let segs = hm::simplify(&hm::card_chart(d, v.now).segs, 4.0 / rw);
    let (gy, gh) = (y + 110.0, 52.0);
    if !d.online && d.level.is_some() && segs.is_empty() {
        // Off, with no use to show: a dashed line at its last level.
        let ly = gy + gh - gh * d.level.unwrap_or(0) as f32 / 100.0;
        p.dash_line(rx, ly, rw, pal.off, 0.9);
    } else if d.silent && d.asks == Some(false) {
        // The switch is on its page: the card (one big button) says so.
        let label = format!("{} \u{203a}", tr("Show its level"));
        p.text(&label, rx, gy, rw, 20.0, 13.5, 600, pal.accent_ink, Align::Left);
    } else if segs.is_empty() {
        let lines = p.wrap(tr("Its last hours of use show here"), 12.0, 400, rw);
        for (i, l) in lines.iter().enumerate() {
            p.text(l, rx, gy + i as f32 * 17.0, rw, 17.0, 12.0, 400, pal.faint, Align::Left);
        }
    } else {
        p.chart(rx, gy, rw, gh, &segs, inks(pal, d), ink_col, 0.0, 2.0 * p.s);
    }

    // The right-hand text takes the room it needs (the same with the pointer
    // on the card or not, so the left one doesn't move), up to half the card.
    let right = d.footer_right(v.now);
    let open = tr("Open \u{203a}");
    let right_w = (p.measure(&right, 12.5, 400).max(p.measure(open, 12.5, 600)) + 2.0).clamp(100.0, (w - 32.0) * 0.55);
    p.text(&d.footer(v.now, v.tz), x + 16.0, y + 194.0, w - 44.0 - right_w, 18.0, 12.5, 400, pal.sub, Align::Left);
    if hovered {
        p.text(open, x + w - 16.0 - right_w, y + 194.0, right_w, 18.0, 12.5, 600, pal.accent_ink, Align::Right);
    } else {
        p.text(&right, x + w - 16.0 - right_w, y + 194.0, right_w, 18.0, 12.5, 400, pal.sub, Align::Right);
    }
    if !lifted {
        p.hit(x, y, w, CARD_H, hit);
        p.hit(x + w - 44.0, y + 14.0, 30.0, 28.0, more);
    }
}

/// A thin ring for the level, the number inside with a small "%", and a bolt
/// above it while charging. A grey ring and a dash when the level isn't known.
fn level_ring(p: &mut P, d: &Device, cx: f32, cy: f32, rad: f32, c: Rgb) {
    let pal = p.pal;
    let width = (rad / 12.0).max(2.5);
    p.ring(cx, cy, rad, width, pal.track, 1.0);
    let Some(level) = d.level else {
        p.text("\u{2014}", cx - rad, cy - 20.0, rad * 2.0, 40.0, 28.0, 600, pal.faint, Align::Center);
        return;
    };
    if level > 0 {
        p.arc(cx, cy, rad, width, level.min(100) as f32 / 100.0, c);
    }
    let size = (rad * 0.62).round();
    let num = level.to_string();
    let nw = p.measure(&num, size, 600);
    let pw = p.measure("%", size * 0.5, 600);
    // The "%" tucks in close to the digits, its top level with theirs.
    let tuck = size * 0.08;
    let gx = cx - (nw - tuck + pw) / 2.0;
    let lh = size * 1.34;
    let ny = cy - lh / 2.0 + if d.charging { 6.0 } else { 1.0 };
    p.text(&num, gx, ny, nw + 2.0, lh, size, 600, c, Align::Left);
    p.text("%", gx + nw - tuck, ny + size * 0.2, pw + 2.0, lh * 0.5, size * 0.5, 600, c, Align::Left);
    if d.charging {
        let bh = (rad * 0.27).round();
        p.bolt(cx - bh * 0.3, ny - bh * 0.55, bh, c);
    }
}

/// A connected device without a level: why, and "Help add it".
fn unread_card(p: &mut P, ui: &Ui, u: &Unread, x: f32, y: f32, w: f32) {
    let pal = p.pal;
    p.card(x, y, w, CARD_H);
    p.fill(x + 16.0, y + 16.0, 40.0, 40.0, 8.0, pal.off, 0.18);
    p.glyph(u.kind, x + 36.0, y + 36.0, 20.0, pal.sub);
    p.text(&u.name, x + 68.0, y + 16.0, w - 116.0, 20.0, 14.5, 600, pal.text, Align::Left);
    p.text(u.sub(), x + 68.0, y + 36.0, w - 116.0, 18.0, 12.5, 400, pal.sub, Align::Left);
    let more = Hit::More(u.key.clone());
    let (mx, my) = (x + w - 44.0, y + 14.0);
    if ui.hover.as_ref() == Some(&more) {
        p.fill(mx, my, 30.0, 28.0, 4.0, pal.control_hover, 1.0);
    }
    p.icon(Icon::Dots, mx + 7.0, my + 6.0, 16.0, pal.sub);
    p.hit(mx, my, 30.0, 28.0, more);
    let rad = 47.0;
    let (rcx, rcy) = (x + 19.0 + rad, y + 125.0);
    p.ring(rcx, rcy, rad, (rad / 12.0f32).max(2.5), pal.track, 1.0);
    p.text("\u{2014}", rcx - rad, rcy - 20.0, rad * 2.0, 40.0, 28.0, 600, pal.faint, Align::Center);

    // What's going on, then the buttons under it: the words take up to four lines.
    let (title, why) = u.words();
    let rx = rcx + rad + 22.0;
    let rw = x + w - 16.0 - rx;
    let lines = p.wrap(why, 12.5, 400, rw);
    let ty = y + if lines.len() > 3 { 64.0 } else { 74.0 };
    p.text(title, rx, ty, rw, 22.0, 13.0, 600, pal.text, Align::Left);
    for (i, l) in lines.iter().enumerate() {
        p.text(l, rx, ty + 23.0 + i as f32 * 17.0, rw, 17.0, 12.5, 400, pal.sub, Align::Left);
    }
    let by = (ty + 23.0 + lines.len() as f32 * 17.0 + 10.0).max(y + 158.0);
    let help = tr("Help add it");
    let bw = (p.measure(help, 14.0, 600) + 22.0).min(rw);
    button(p, ui, help, rx, by, bw, 34.0, Hit::Go(Page::Help(u.key.clone())), u.why == Why::Unknown);
    if u.why == Why::Unsure && !u.hidden {
        let hide = tr("Hide");
        let hw = p.measure(hide, 14.0, 400) + 22.0;
        // When the words are too long for both, it's in the "..." menu only.
        if bw + 8.0 + hw <= rw + 4.0 {
            button(p, ui, hide, rx + bw + 8.0, by, hw, 34.0, Hit::HideUnread(u.key.clone()), false);
        }
    }
}

fn add_card(p: &mut P, ui: &Ui, x: f32, y: f32, w: f32) {
    let pal = p.pal;
    let hit = Hit::Go(Page::Add);
    let hovered = ui.hover.as_ref() == Some(&hit) && ui.drag.is_none();
    if hovered {
        p.fill(x, y, w, CARD_H, 8.0, pal.card, 0.6);
    }
    p.dashed(x, y, w, CARD_H, 8.0, if hovered { pal.accent_ink } else { pal.faint }, if hovered { 1.0 } else { 0.7 });
    let cx = x + w / 2.0;
    p.icon(Icon::Plus, cx - 11.0, y + 70.0, 22.0, pal.text);
    p.text(tr("Add a device"), x + 16.0, y + 102.0, w - 32.0, 22.0, 14.5, 600, pal.text, Align::Center);
    let lines = p.wrap(tr("Not listed? Voltray can learn it."), 12.5, 400, w - 64.0);
    for (i, l) in lines.iter().enumerate() {
        p.text(l, x + 16.0, y + 132.0 + i as f32 * 18.0, w - 32.0, 18.0, 12.5, 400, pal.sub, Align::Center);
    }
    p.hit(x, y, w, CARD_H, hit);
}

fn back_link(p: &mut P, ui: &Ui, x: f32, y: f32) -> f32 {
    let pal = p.pal;
    let bw = p.measure(tr("\u{2039}  Devices"), 14.0, 400) + 20.0;
    if ui.hover == Some(Hit::Back) {
        p.fill(x - 10.0, y, bw, 30.0, 4.0, pal.nav_sel, 1.0);
    }
    p.text(tr("\u{2039}  Devices"), x, y, bw, 30.0, 14.0, 400, pal.accent_ink, Align::Left);
    p.hit(x - 10.0, y, bw, 30.0, Hit::Back);
    bw
}

fn device_page(p: &mut P, v: &View, ui: &Ui, d: &Device, x0: f32, cw: f32, f: &mut Frame) -> f32 {
    let pal = p.pal;
    let tone = d.tone();
    let col = device_color(pal, d);
    let ink_col = if tone == Tone::Off { pal.off } else { col };

    // Header: back, the device, its level.
    let bw = back_link(p, ui, x0, 40.0);
    let tx = x0 + bw + 12.0;
    p.fill(tx, 26.0, 56.0, 56.0, 10.0, ink_col, 0.18);
    p.stroke(tx, 26.0, 56.0, 56.0, 10.0, 1.0, ink_col, 0.9);
    p.glyph(d.e.kind, tx + 28.0, 54.0, 28.0, ink_col);
    // The level sits on the right; when the name wouldn't fit next to it,
    // it moves to its own row under the header.
    let (level, footer) = (d.pct(), d.footer(v.now, v.tz));
    let level_w = p.measure(&level, 44.0, 600);
    let footer_w = p.measure(&footer, 13.0, 400);
    let sub = format!("{} \u{b7} {}", hm::source_label(&d.source), lower_first(d.status()));
    let full_w = cw - (tx - x0) - 72.0;
    let side_w = full_w - level_w.max(footer_w) - 20.0;
    let fits = p.measure(&d.e.name, 28.0, 600) <= side_w && p.measure(&sub, 13.0, 400) <= side_w;
    let name_w = if fits { side_w } else { full_w };
    p.text(&d.e.name, tx + 72.0, 24.0, name_w, 40.0, 28.0, 600, pal.text, Align::Left);
    p.text(&sub, tx + 72.0, 62.0, name_w, 20.0, 13.0, 400, pal.sub, Align::Left);
    let level_col = tone_color(pal, tone);
    let top = if fits {
        p.text(&level, x0 + cw - level_w - 8.0, 18.0, level_w + 8.0, 56.0, 44.0, 600, level_col, Align::Right);
        p.text(&footer, x0 + cw - footer_w - 8.0, 72.0, footer_w + 8.0, 20.0, 13.0, 400, pal.sub, Align::Right);
        112.0
    } else {
        p.text(&level, x0, 96.0, level_w + 8.0, 56.0, 44.0, 600, level_col, Align::Left);
        let fx = x0 + level_w + 16.0;
        p.text(&footer, fx, 122.0, cw - (fx - x0), 20.0, 13.0, 400, pal.sub, Align::Left);
        172.0
    };
    let top = match &ui.works {
        Some(w) if w.key == d.key => top + share_card(p, ui, w, x0, top, cw) + GAP,
        _ if d.asks_right() => top + right_card(p, ui, x0, top, cw) + GAP,
        _ => top,
    };
    let two = cw >= 760.0;
    let rw = if two { ((cw - GAP) * 0.36).clamp(320.0, 400.0) } else { cw };
    let lw = if two { cw - GAP - rw } else { cw };
    let (rx, mut ry) = if two { (x0 + lw + GAP, top) } else { (x0, 0.0) };

    // Left: history, figures, how it's read.
    let mut y = top;
    if let Some(on) = d.asks {
        y += pad_level(p, ui, on, x0, y, lw) + GAP;
    }
    let card_h = 340.0;
    p.card(x0, y, lw, card_h);
    p.title(tr("Battery history"), x0 + 20.0, y + 22.0, lw - 240.0);
    segmented(
        p,
        ui,
        x0 + lw - 20.0,
        y + 18.0,
        &[(tr("24 hours"), Hit::Range(Range::Day), ui.range == Range::Day), (tr("7 days"), Hit::Range(Range::Week), ui.range == Range::Week)],
    );
    let (gx, gy, gw, gh) = (x0 + 20.0 + 40.0, y + 76.0, lw - 40.0 - 40.0, 180.0);
    let warn = d.e.warn;
    for lv in [0u8, 50, 100] {
        let ly = gy + gh - gh * lv as f32 / 100.0;
        p.fill(gx, ly - 0.5, gw, 1.0, 0.0, if lv == 0 { pal.track } else { pal.grid }, 1.0);
        p.text(&pct(lv), x0 + 14.0, ly - 9.0, 40.0, 18.0, 12.0, 400, pal.faint, Align::Left);
    }
    let chart = hm::page_chart(d, ui.range, v.now);
    for m in hm::breaks(&chart.spans, ui.range, v.tz) {
        p.fill(gx + m * gw - 0.5, gy, 1.0, gh, 0.0, pal.grid, 1.0);
    }
    let warn_y = gy + gh - gh * warn as f32 / 100.0;
    p.dash_line(gx, warn_y, gw, pal.low, 0.85);
    let segs = hm::simplify(&chart.segs, 5.0 / gw);
    if segs.is_empty() {
        let used = d.history.iter().any(|s| s.level.is_some());
        let why = match ui.range {
            Range::Day if used => tr("Not used in the last 24 hours."),
            _ => tr("Nothing yet: the chart fills in while Voltray runs."),
        };
        let lines = p.wrap(why, 13.0, 400, gw);
        for (i, l) in lines.iter().enumerate() {
            let up = (lines.len() - 1) as f32 * 9.0;
            p.text(l, gx, gy - up + i as f32 * 18.0, gw, gh, 13.0, 400, pal.faint, Align::Center);
        }
    } else {
        p.chart(gx, gy, gw, gh, &segs, inks(pal, d), ink_col, 0.18, 2.5 * p.s);
    }
    // Ticks from the right ("Now" always stays); one that would touch the
    // next is left out.
    let mut right_edge = f32::MAX;
    for (fx, label) in hm::ticks(&chart.spans, d.online, ui.range, v.now, v.tz).into_iter().rev() {
        let lw_ = p.measure(&label, 12.0, 400);
        let tw = lw_.max(56.0) + 4.0;
        let tx = (gx + fx * gw - tw / 2.0).clamp(gx - 8.0, gx + gw - tw + 8.0);
        let align = if fx >= 0.999 { Align::Right } else { Align::Center };
        let (ink_l, ink_r) = match align {
            Align::Right => (tx + tw - lw_, tx + tw),
            _ => (tx + (tw - lw_) / 2.0, tx + (tw + lw_) / 2.0),
        };
        if ink_r + 10.0 > right_edge {
            continue;
        }
        right_edge = ink_l;
        p.text(&label, tx, gy + gh + 10.0, tw, 18.0, 12.0, 400, pal.faint, align);
    }
    let ly = gy + gh + 44.0;
    p.dash_line(x0 + 20.0, ly + 9.0, 16.0, pal.low, 1.0);
    p.text(&trf("Your alert level ({})", &[&pct(warn)]), x0 + 44.0, ly, lw - 64.0, 18.0, 12.5, 400, pal.sub, Align::Left);
    y += card_h + GAP;

    let stats = hm::stats(d, v.now, v.tz);
    let cols = if lw >= 4.0 * 170.0 + 3.0 * GAP { 4 } else { 2 };
    let tw = (lw - GAP * (cols - 1) as f32) / cols as f32;
    for (i, (label, value)) in stats.iter().enumerate() {
        let (sx, sy) = (x0 + (i % cols) as f32 * (tw + GAP), y + (i / cols) as f32 * (68.0 + GAP));
        p.card(sx, sy, tw, 68.0);
        p.text(label, sx + 14.0, sy + 12.0, tw - 28.0, 18.0, 12.5, 400, pal.sub, Align::Left);
        p.text(value, sx + 14.0, sy + 32.0, tw - 28.0, 26.0, 18.0, 600, pal.text, Align::Left);
    }
    y += (4 / cols) as f32 * (68.0 + GAP);

    if let Some(hs) = &d.health {
        y += health_card(p, d, hs, x0, y, lw) + GAP;
    }

    // A long value goes on more lines, right-aligned under each other.
    let how = d.how();
    let label_w = how.iter().map(|(l, _, _)| p.measure(l, 13.0, 400) + 16.0).fold(120.0f32, f32::max);
    let value_w = lw - 40.0 - label_w - 24.0;
    let rows: Vec<Vec<String>> = how.iter().map(|(_, value, _)| p.wrap(value, 13.5, 400, value_w)).collect();
    let how_h = 60.0 + rows.iter().map(|r| 30.0 + (r.len().max(1) - 1) as f32 * 20.0).sum::<f32>() + 10.0;
    p.card(x0, y, lw, how_h);
    p.title(tr("How it's read"), x0 + 20.0, y + 18.0, lw - 40.0);
    let mut ry2 = y + 56.0;
    for ((label, _, mark), lines) in how.iter().zip(&rows) {
        p.text(label, x0 + 20.0, ry2, label_w, 22.0, 13.0, 400, pal.sub, Align::Left);
        let mut vw = 0.0;
        for (j, line) in lines.iter().enumerate() {
            let w = p.text(line, x0 + 20.0 + label_w, ry2 + j as f32 * 20.0, lw - 40.0 - label_w, 22.0, 13.5, 400, pal.text, Align::Right);
            if j == 0 {
                vw = w;
            }
        }
        match mark {
            Mark::Ok => p.icon(Icon::Check, x0 + lw - 20.0 - vw - 22.0, ry2 + 3.0, 16.0, pal.charging),
            Mark::Differs => p.fill(x0 + lw - 20.0 - vw - 16.0, ry2 + 7.0, 8.0, 8.0, 4.0, pal.low, 1.0),
            Mark::None => {}
        }
        ry2 += 30.0 + (lines.len().max(1) - 1) as f32 * 20.0;
    }
    y += how_h;

    // Right: make it yours, alerts.
    if !two {
        ry = y + GAP;
    }
    let yh = yours(p, ui, d, rx, ry, rw, f);
    ry += yh + GAP;
    let ah = device_alerts(p, v, ui, d, rx, ry, rw, f);
    ry += ah;
    y.max(ry) + PAD
}

/// "Is this level right?", on a model nobody has confirmed. Returns its height.
fn right_card(p: &mut P, ui: &Ui, x: f32, y: f32, w: f32) -> f32 {
    let pal = p.pal;
    let (ix, iw) = (x + 20.0, w - 40.0);
    let title = tr("Is this level right?");
    let sub = tr("Not confirmed on this model yet. Your answer helps the next owner.");
    let answers = [(tr("Yes"), Answer::Yes), (tr("No"), Answer::No)];
    let bw = answers.iter().map(|(l, _)| p.measure(l, 14.0, 600) + 36.0).fold(76.0, f32::max);
    // The cross stays in the corner; the answers go under the text when
    // there's no room next to it.
    let buttons_w = bw * 2.0 + 8.0;
    let text_w = p.measure(sub, 13.0, 400).max(p.measure(title, 15.0, 600)) + 4.0;
    let beside = text_w + 20.0 + buttons_w + 40.0 <= iw;
    let lines = p.wrap(sub, 13.0, 400, if beside { text_w } else { iw - 32.0 });
    let text_h = 24.0 + lines.len() as f32 * 18.0;
    let h = if beside { 76.0 } else { 16.0 + text_h + 12.0 + 36.0 + 18.0 };
    p.card(x, y, w, h);
    p.fill(x, y, w, h, 8.0, pal.accent, 0.07);
    p.stroke(x, y, w, h, 8.0, 1.0, pal.accent, 0.55);
    p.title(title, ix, y + 16.0, iw - 32.0);
    for (i, l) in lines.iter().enumerate() {
        p.text(l, ix, y + 40.0 + i as f32 * 18.0, iw, 18.0, 13.0, 400, pal.sub, Align::Left);
    }
    let (mut bx, by) = if beside { (x + w - 60.0 - buttons_w, y + 20.0) } else { (ix, y + 16.0 + text_h + 12.0) };
    for (label, answer) in answers {
        button(p, ui, label, bx, by, bw, 36.0, Hit::Right(answer), answer == Answer::Yes);
        bx += bw + 8.0;
    }
    let (cx, cy) = (x + w - 28.0, if beside { y + 38.0 } else { y + 26.0 });
    let hit = Hit::Right(Answer::Closed);
    if ui.hover.as_ref() == Some(&hit) {
        p.fill(cx - 14.0, cy - 14.0, 28.0, 28.0, 4.0, pal.control_hover, 1.0);
    }
    p.poly(&[(cx - 4.5, cy - 4.5), (cx + 4.5, cy + 4.5)], false, 1.4, pal.sub, 1.0);
    p.poly(&[(cx + 4.5, cy - 4.5), (cx - 4.5, cy + 4.5)], false, 1.4, pal.sub, 1.0);
    p.hit(cx - 14.0, cy - 14.0, 28.0, 28.0, hit);
    h
}

/// After Yes: every line of what they can share, and where. Returns its height.
fn share_card(p: &mut P, ui: &Ui, works: &ask::Works, x: f32, y: f32, w: f32) -> f32 {
    let pal = p.pal;
    let (ix, iw) = (x + 20.0, w - 40.0);
    let sub = match works.shared {
        None => tr("Then this model gets its green tick for everyone. This is all that's in it:"),
        Some(ask::Shared::GitHub) => tr("Press Submit on GitHub, and that's it. Thank you!"),
        Some(ask::Shared::Discord) => tr("Copied. Paste it in #my-device on Discord. Thank you!"),
    };
    let sub_lines = p.wrap(sub, 13.0, 400, iw);
    let checks = [tr("No user name or PC name"), tr("No folders or file paths"), tr("You post it, not Voltray")];
    let two = iw >= 640.0;
    let checks_w = if two { 236.0 } else { iw };
    let box_w = if two { iw - checks_w - 20.0 } else { iw };
    let what_w = works.rows.iter().map(|(k, _)| p.measure(k, 13.0, 400)).fold(0.0, f32::max) + 16.0;
    let value_w = box_w - 32.0 - what_w;
    let rows: Vec<Vec<String>> = works.rows.iter().map(|(_, s)| p.wrap(s, 13.0, 400, value_w)).collect();
    let box_h = 24.0 + rows.iter().map(|l| l.len() as f32 * 20.0 + 2.0).sum::<f32>();
    let check_lines: Vec<Vec<String>> = checks.iter().map(|c| p.wrap(c, 13.0, 400, checks_w - 26.0)).collect();
    let checks_h = check_lines.iter().map(|l| l.len() as f32 * 18.0 + 8.0).sum::<f32>();
    let body_h = if two { box_h.max(checks_h) } else { box_h + 14.0 + checks_h };

    // The buttons, on more lines when they don't fit on one.
    let close = if works.shared.is_some() { tr("Close") } else { tr("No thanks") };
    let buttons = [(tr("Open on GitHub"), Hit::ShareGitHub), (tr("Copy and open Discord"), Hit::ShareDiscord), (close, Hit::ShareClose)];
    let (mut bx, mut by) = (0.0, 0.0);
    let mut spots = Vec::new();
    for (label, hit) in &buttons {
        let icon = if *hit == Hit::ShareClose { 0.0 } else { 26.0 };
        let bw = p.measure(label, 14.0, 600) + 34.0 + icon;
        if bx > 0.0 && bx + bw > iw {
            bx = 0.0;
            by += 42.0;
        }
        spots.push((bx, by, bw));
        bx += bw + 8.0;
    }
    let top = 46.0 + sub_lines.len() as f32 * 18.0 + 14.0;
    let h = top + body_h + 16.0 + by + 36.0 + 20.0;
    p.card(x, y, w, h);
    p.stroke(x, y, w, h, 8.0, 1.0, pal.accent, 0.55);
    p.title(tr("Great! Want to share it?"), ix, y + 18.0, iw);
    for (i, l) in sub_lines.iter().enumerate() {
        p.text(l, ix, y + 46.0 + i as f32 * 18.0, iw, 18.0, 13.0, 400, pal.sub, Align::Left);
    }
    let oy = y + top;
    p.fill(ix, oy, box_w, box_h, 6.0, pal.field, 1.0);
    p.stroke(ix, oy, box_w, box_h, 6.0, 1.0, pal.border, 1.0);
    let mut ly = oy + 12.0;
    for ((what, _), value) in works.rows.iter().zip(&rows) {
        p.text(what, ix + 16.0, ly, what_w, 20.0, 13.0, 400, pal.accent_ink, Align::Left);
        for l in value {
            p.text(l, ix + 16.0 + what_w, ly, value_w, 20.0, 13.0, 400, pal.text, Align::Left);
            ly += 20.0;
        }
        ly += 2.0;
    }
    let (kx, mut ky) = if two { (ix + box_w + 20.0, oy + 6.0) } else { (ix, oy + box_h + 14.0) };
    for l in &check_lines {
        p.icon(Icon::Check, kx, ky + 1.0, 16.0, pal.charging);
        for s in l {
            p.text(s, kx + 26.0, ky, checks_w - 26.0, 18.0, 13.0, 400, pal.text, Align::Left);
            ky += 18.0;
        }
        ky += 8.0;
    }
    let oy = oy + body_h + 16.0;
    for ((label, hit), (dx, dy, bw)) in buttons.into_iter().zip(spots) {
        let (bx, by) = (ix + dx, oy + dy);
        let accent = hit == Hit::ShareGitHub;
        let ink = if accent { pal.on_accent } else { pal.text };
        if hit == Hit::ShareClose {
            button(p, ui, label, bx, by, bw, 36.0, hit, false);
            continue;
        }
        button(p, ui, "", bx, by, bw, 36.0, hit, accent);
        if accent {
            p.icon(Icon::Out, bx + 16.0, by + 10.0, 16.0, ink);
        } else {
            p.discord(bx + 24.0, by + 18.0, 18.0);
        }
        p.text(label, bx + 42.0, by, bw - 46.0, 36.0, 14.0, if accent { 600 } else { 400 }, ink, Align::Left);
    }
    h
}

/// The switch that lets Voltray ask a PlayStation controller on Bluetooth for its
/// level, with what that changes. Returns its height.
fn pad_level(p: &mut P, ui: &Ui, on: bool, x: f32, y: f32, w: f32) -> f32 {
    let sub = tr("Over Bluetooth it has to be asked first. Some older games then stop seeing the controller until you turn it off and on again.");
    let h = switch_h(p, w - 40.0, Some(sub)) + 36.0;
    p.card(x, y, w, h);
    switch_row(p, ui, x + 20.0, y + 18.0, w - 40.0, tr("Show its level"), Some(sub), on, Hit::PadLevel);
    h
}

/// Battery health on a device's page: how long a full charge lasts, month by
/// month, the latest figure against the first. Returns its height.
fn health_card(p: &mut P, d: &Device, hs: &crate::health::Summary, x: f32, y: f32, w: f32) -> f32 {
    let pal = p.pal;
    let t = hm::health_text(hs, d.full_charge(), d.e.kind);
    let (ix, iw) = (x + 20.0, w - 40.0);
    let side = w >= 540.0;
    let left_w = if side { 210.0 } else { iw };
    let compare = p.wrap(&t.compare, 13.0, 400, left_w);
    let note = p.wrap(&t.note, 12.5, 400, iw);
    let left_h = 22.0 + 42.0 + compare.len() as f32 * 19.0 + 14.0 + 28.0;
    let chart_h = 150.0;
    let body_h = if side { left_h.max(chart_h + 46.0) } else { left_h + 20.0 + chart_h + 46.0 };
    let h = 58.0 + body_h + 14.0 + note.len() as f32 * 18.0 + 18.0;
    p.card(x, y, w, h);
    p.title(tr("Battery health"), ix, y + 18.0, iw - 180.0);
    let kept = tr("Kept on this PC only");
    let kw = p.measure(kept, 12.5, 400);
    p.icon(Icon::Shield, ix + iw - kw - 20.0, y + 22.0, 14.0, pal.charging);
    p.text(kept, ix + iw - kw, y + 18.0, kw, 22.0, 12.5, 400, pal.sub, Align::Left);

    // The figure, how it compares, and a word for it.
    let mut ly = y + 58.0;
    p.text(tr("A full charge lasts"), ix, ly, left_w, 20.0, 12.5, 400, pal.sub, Align::Left);
    ly += 22.0;
    p.text(&t.value, ix, ly, left_w, 40.0, if d.full_charge().is_some() { 30.0 } else { 20.0 }, 600, pal.text, Align::Left);
    ly += 42.0;
    for (i, l) in compare.iter().enumerate() {
        p.text(l, ix, ly + i as f32 * 19.0, left_w, 19.0, 13.0, 400, pal.text, Align::Left);
    }
    ly += compare.len() as f32 * 19.0 + 14.0;
    let col = tone_color(pal, t.tone);
    let pw = p.measure(t.label, 12.5, 600) + 24.0;
    p.fill(ix, ly, pw, 26.0, 13.0, col, 0.16);
    p.text(t.label, ix, ly, pw, 26.0, 12.5, 600, col, Align::Center);

    // Month by month: a bar for each month with enough use, a dashed outline for the others.
    let (cx, cy, cw) = if side { (ix + left_w + 30.0, y + 66.0, iw - left_w - 30.0) } else { (ix, ly + 46.0, iw) };
    let top = hs.months.iter().filter_map(|(_, h)| *h).fold(0.0f32, f32::max);
    let scale = if top <= 0.0 { 10.0 } else { ((top * 1.15) / 10.0).ceil() * 10.0 };
    let unit = |frac: f32| trf("{} h", &[&((scale * frac).round() as u32)]);
    let label_w = p.measure(&unit(1.0), 11.5, 400).max(34.0) + 1.0;
    let (gx, gw) = (cx + label_w + 3.0, cw - label_w - 3.0);
    for frac in [0.0f32, 0.5, 1.0] {
        let gy = cy + chart_h - chart_h * frac;
        p.fill(gx, gy - 0.5, gw, 1.0, 0.0, if frac == 0.0 { pal.track } else { pal.grid }, 1.0);
        p.text(&unit(frac), cx, gy - 9.0, label_w, 18.0, 11.5, 400, pal.faint, Align::Left);
    }
    let slot = gw / hs.months.len().max(1) as f32;
    let bw = (slot * 0.56).max(3.0);
    let first_full = hs.months.iter().position(|(_, h)| h.is_some());
    let last = hs.months.len().saturating_sub(1);
    for (i, (m, hours)) in hs.months.iter().enumerate() {
        let bx = gx + slot * i as f32 + (slot - bw) / 2.0;
        let current = i == last;
        match hours {
            Some(hv) => {
                let bh = (chart_h * hv / scale).max(2.0);
                p.fill(bx, cy + chart_h - bh, bw, bh, 3.0, pal.accent, if current { 1.0 } else { 0.5 });
                if current || Some(i) == first_full {
                    let label = hours_label(*hv);
                    let lw = (bw + 28.0).max(p.measure(&label, 11.5, 600) + 1.0);
                    p.text(&label, bx + (bw - lw) / 2.0, cy + chart_h - bh - 20.0, lw, 18.0, 11.5, 600, if current { pal.text } else { pal.sub }, Align::Center);
                }
            }
            None => p.dashed(bx, cy + chart_h - 18.0, bw, 18.0, 3.0, pal.faint, 0.6),
        }
        let label = crate::health::month_label(*m);
        p.text(label, gx + slot * i as f32 - 4.0, cy + chart_h + 8.0, slot + 8.0, 18.0, 11.5, if current { 600 } else { 400 }, if current { pal.text } else { pal.faint }, Align::Center);
    }

    let ny = y + 58.0 + body_h + 14.0;
    p.fill(ix, ny - 8.0, iw, 1.0, 0.0, pal.grid, 1.0);
    for (i, l) in note.iter().enumerate() {
        p.text(l, ix, ny + 4.0 + i as f32 * 18.0, iw, 18.0, 12.5, 400, pal.sub, Align::Left);
    }
    h
}

fn hours_label(h: f32) -> String {
    trf("{} h", &[&(h.round().max(1.0) as u32)])
}

fn yours(p: &mut P, ui: &Ui, d: &Device, x: f32, y: f32, w: f32, f: &mut Frame) -> f32 {
    let pal = p.pal;
    let (ix, iw) = (x + 20.0, w - 40.0);
    let per_row = (((iw + 8.0) / 52.0).floor() as usize).max(1);
    let icon_rows = ICONS.len().div_ceil(per_row);
    let h = 56.0 + 22.0 + 40.0 + 30.0 + 24.0 + icon_rows as f32 * 52.0 + 8.0 + 24.0 + 44.0 + 16.0 + 40.0;
    p.card(x, y, w, h);
    p.title(tr("Make it yours"), ix, y + 20.0, iw);

    let mut yy = y + 56.0;
    p.text(tr("Name"), ix, yy, iw, 18.0, 12.5, 400, pal.sub, Align::Left);
    yy += 22.0;
    p.fill(ix, yy, iw, 36.0, 4.0, pal.field, 1.0);
    p.stroke(ix, yy, iw, 36.0, 4.0, 1.0, pal.border, 1.0);
    if ui.name_focus {
        p.fill(ix + 1.0, yy + 34.0, iw - 2.0, 2.0, 1.0, pal.accent_ink, 1.0);
    } else {
        p.fill(ix + 3.0, yy + 35.0, iw - 6.0, 1.0, 0.0, pal.sub, 0.6);
    }
    if !ui.live_name {
        p.text(&d.e.name, ix + 11.0, yy, iw - 22.0, 36.0, 14.0, 400, pal.text, Align::Left);
    }
    let field = p.r(ix + 11.0, yy + 7.0, iw - 22.0, 22.0);
    if field.y >= p.top && field.y + field.h <= p.pic.h as f32 {
        f.name_field = Some(field);
    }
    p.hit(ix, yy, iw, 36.0, Hit::Name);
    yy += 40.0;
    let detected = if d.e.name == d.model { tr("As the device reports it").to_string() } else { trf("Detected as {}", &[&d.model]) };
    p.text(&detected, ix, yy, iw, 18.0, 12.0, 400, pal.faint, Align::Left);

    yy += 30.0;
    p.text(tr("Icon"), ix, yy, iw, 18.0, 12.5, 400, pal.sub, Align::Left);
    yy += 24.0;
    for (i, k) in ICONS.iter().enumerate() {
        let (tx, ty) = (ix + (i % per_row) as f32 * 52.0, yy + (i / per_row) as f32 * 52.0);
        let selected = d.e.kind == *k;
        let hovered = ui.hover == Some(Hit::Icon(*k));
        p.fill(tx, ty, 44.0, 44.0, 6.0, if hovered { pal.control_hover } else { pal.control }, 1.0);
        if selected {
            p.fill(tx, ty, 44.0, 44.0, 6.0, pal.accent, 0.14);
            p.stroke(tx + 0.5, ty + 0.5, 43.0, 43.0, 6.0, 2.0, pal.accent_ink, 1.0);
        } else {
            p.stroke(tx, ty, 44.0, 44.0, 6.0, 1.0, pal.border, 1.0);
        }
        p.glyph(*k, tx + 22.0, ty + 22.0, 20.0, pal.text);
        p.hit(tx, ty, 44.0, 44.0, Hit::Icon(*k));
    }
    yy += icon_rows as f32 * 52.0 + 8.0;
    p.text(tr("Colour"), ix, yy, iw, 18.0, 12.5, 400, pal.sub, Align::Left);
    yy += 24.0;
    for (i, c) in pal.devices.iter().enumerate() {
        let (cx, cy) = (ix + 16.0 + i as f32 * 42.0, yy + 18.0);
        p.circle(cx, cy, 14.0, *c, 1.0);
        if d.e.color == i {
            p.ring(cx, cy, 14.0, 2.5, pal.text, 1.0);
        } else if ui.hover == Some(Hit::Color(i)) {
            p.ring(cx, cy, 17.0, 2.0, pal.text, 0.35);
        }
        p.hit(cx - 19.0, cy - 19.0, 38.0, 38.0, Hit::Color(i));
    }
    yy += 44.0 + 16.0;
    switch_row(p, ui, ix, yy, iw, tr("Taskbar icon"), None, d.e.tray, Hit::Tray);
    h
}

fn device_alerts(p: &mut P, v: &View, ui: &Ui, d: &Device, x: f32, y: f32, w: f32, f: &mut Frame) -> f32 {
    let pal = p.pal;
    let (ix, iw) = (x + 20.0, w - 40.0);
    let note = if v.look.quiet_games {
        tr("Quiet while a game is full screen. You see it as soon as you're back.")
    } else {
        tr("Alerts also show while you play.")
    };
    let note_lines = p.wrap(note, 12.5, 400, iw);
    let h = 56.0 + 40.0 + 30.0 + 44.0 + 50.0 + 44.0 + note_lines.len() as f32 * 18.0 + 22.0;
    p.card(x, y, w, h);
    p.title(&hm::alerts_title(d.e.kind), ix, y + 20.0, iw);
    let mut yy = y + 60.0;
    switch_row(p, ui, ix, yy, iw, tr("Low battery alert"), None, d.e.low_alert, Hit::LowAlert);
    yy += 40.0;
    p.text(tr("Warn me at"), ix, yy, iw - 60.0, 22.0, 14.0, 400, pal.text, Align::Left);
    p.text(&pct(d.e.warn), ix + iw - 60.0, yy, 60.0, 22.0, 14.0, 600, pal.text, Align::Right);
    yy += 40.0;
    let track = slider(p, ui, ix - 6.0, yy, iw + 12.0, d.e.warn, Hit::Slider);
    f.sliders.push((track, SliderFor::Device));
    yy += 26.0;
    p.text(tr("Sound"), ix, yy, iw - 170.0, 34.0, 14.0, 400, pal.text, Align::Left);
    let sound = crate::prefs::sound_label(d.e.sound);
    dropdown(p, ui, sound, ix + iw - 160.0, yy, 160.0, Hit::Sound);
    yy += 50.0;
    switch_row(p, ui, ix, yy, iw, tr("Tell me when it's charged"), None, d.e.charged_alert, Hit::Charged);
    yy += 38.0;
    for (i, l) in note_lines.iter().enumerate() {
        p.text(l, ix, yy + i as f32 * 18.0, iw, 18.0, 12.5, 400, pal.sub, Align::Left);
    }
    h
}

// ------------------------------------------------------------------ add a device

fn add_page(p: &mut P, v: &View, ui: &Ui, x0: f32, cw: f32) -> f32 {
    let pal = p.pal;
    let a = &v.add;
    let top = page_title(p, tr("Add a device"), Some(tr("Turn the device on, then pick it below.")), x0, cw);
    let two = cw >= 760.0;
    let lw = if two { (cw - GAP) * 0.4 } else { cw };
    let rw = if two { cw - GAP - lw } else { cw };

    // Found on this PC.
    let note = tr("Lighting controllers and devices without a battery are left out.");
    let note_lines = p.wrap(note, 12.5, 400, lw - 40.0);
    let rows = a.found.len().max(1);
    let lh = 60.0 + rows as f32 * 74.0 + note_lines.len() as f32 * 18.0 + 8.0 + 22.0 + 16.0;
    p.card(x0, top, lw, lh);
    p.title(tr("Found on this PC"), x0 + 20.0, top + 18.0, lw - 40.0);
    let mut y = top + 56.0;
    if a.found.is_empty() {
        p.text(tr("Looking\u{2026}"), x0 + 20.0, y, lw - 40.0, 60.0, 13.0, 400, pal.faint, Align::Left);
        y += 74.0;
    }
    for fd in &a.found {
        let hit = Hit::Found(fd.key.clone());
        let selected = a.target.as_deref() == Some(fd.key.as_str());
        let hovered = ui.hover.as_ref() == Some(&hit);
        let (rx, rww) = (x0 + 20.0, lw - 40.0);
        p.fill(rx, y, rww, 62.0, 6.0, if hovered { pal.card_hover } else { pal.control }, 1.0);
        if selected {
            p.fill(rx, y, rww, 62.0, 6.0, pal.accent, 0.12);
            p.stroke(rx, y, rww, 62.0, 6.0, 1.0, pal.accent_ink, 1.0);
        }
        p.fill(rx + 12.0, y + 13.0, 36.0, 36.0, 6.0, pal.text, 0.06);
        p.glyph(fd.kind, rx + 30.0, y + 31.0, 18.0, pal.text);
        let (badge, bc) = if fd.added { (tr("Added"), pal.charging) } else { (tr("Scan it"), pal.accent_ink) };
        let bw = p.measure(badge, 12.0, 400) + 18.0;
        p.text(&fd.name, rx + 60.0, y + 11.0, rww - 80.0 - bw, 20.0, 14.0, 600, pal.text, Align::Left);
        p.text(&fd.sub, rx + 60.0, y + 31.0, rww - 80.0 - bw, 18.0, 12.5, 400, pal.sub, Align::Left);
        p.fill(rx + rww - bw - 12.0, y + 20.0, bw, 22.0, 4.0, bc, 0.2);
        p.text(badge, rx + rww - bw - 12.0, y + 20.0, bw, 22.0, 12.0, 400, bc, Align::Center);
        p.hit(rx, y, rww, 62.0, hit);
        y += 74.0;
    }
    for (i, l) in note_lines.iter().enumerate() {
        p.text(l, x0 + 20.0, y + i as f32 * 18.0, lw - 40.0, 18.0, 12.5, 400, pal.sub, Align::Left);
    }
    link(p, ui, not_recognised(), x0 + 20.0, y + note_lines.len() as f32 * 18.0 + 8.0, Hit::Go(Page::Ask));

    // The three steps.
    let (rx, ry) = if two { (x0 + lw + GAP, top) } else { (x0, top + lh + GAP) };
    let rh = scan_card(p, v, ui, rx, ry, rw, if two { lh } else { 0.0 });
    (top + lh).max(ry + rh) + PAD
}

/// The kind of device being scanned ("keyboard"; Other when it isn't known).
fn scan_kind(v: &View) -> Kind {
    let a = &v.add;
    a.target.as_ref().and_then(|k| a.found.iter().find(|f| &f.key == k)).map_or(Kind::Other, |f| f.kind)
}

fn scan_card(p: &mut P, v: &View, ui: &Ui, x: f32, y: f32, w: f32, min_h: f32) -> f32 {
    let pal = p.pal;
    let a = &v.add;
    // Measure first (the card is drawn under everything), then draw.
    let h = min_h.max(match a.step {
        Step::Ready if a.target.is_none() => 230.0,
        Step::Ready => 392.0,
        Step::Listening { .. } => 250.0,
        Step::Pick => 232.0 + a.candidates.len().max(1) as f32 * 74.0,
        Step::Saved => 270.0,
    } + if a.note.is_some() { 40.0 } else { 0.0 });
    p.card(x, y, w, h);
    let (ix, iw) = (x + 20.0, w - 40.0);

    // 1 Get ready — 2 Listen — 3 Pick.
    let current = match a.step {
        Step::Ready => 0,
        Step::Listening { .. } => 1,
        Step::Pick => 2,
        Step::Saved => 3,
    };
    let mut sx = ix;
    for (i, label) in [tr("Get ready"), tr("Listen"), tr("Pick")].iter().enumerate() {
        let (cx, cy) = (sx + 12.0, y + 30.0);
        if i < current {
            p.circle(cx, cy, 12.0, pal.charging, 1.0);
            p.icon(Icon::Check, cx - 7.0, cy - 7.0, 14.0, pal.bg);
        } else if i == current {
            p.circle(cx, cy, 12.0, pal.accent, 1.0);
            p.text(&(i + 1).to_string(), cx - 12.0, cy - 12.0, 24.0, 24.0, 12.0, 600, pal.on_accent, Align::Center);
        } else {
            p.circle(cx, cy, 12.0, pal.control_hover, 1.0);
            p.text(&(i + 1).to_string(), cx - 12.0, cy - 12.0, 24.0, 24.0, 12.0, 600, pal.sub, Align::Center);
        }
        let lw = p.text(label, sx + 32.0, cy - 11.0, 100.0, 22.0, 13.5, 400, if i <= current { pal.text } else { pal.faint }, Align::Left);
        sx += 32.0 + lw + 10.0;
        if i < 2 {
            p.fill(sx, cy - 0.5, 28.0, 1.0, 0.0, pal.border, 1.0);
            sx += 38.0;
        }
    }

    let kind = scan_kind(v);
    let mut yy = y + 70.0;
    match &a.step {
        Step::Ready if a.target.is_none() => {
            p.text(tr("Pick a device on the left"), ix, yy, iw, 34.0, 22.0, 600, pal.text, Align::Left);
            yy += 44.0;
            p.para(
                tr("Voltray can learn a device it doesn't know yet, by listening to what it reports. Pick one marked \"Scan it\"."),
                ix,
                yy,
                iw.min(560.0),
                14.0,
                400,
                pal.sub,
                22.0,
            );
        }
        Step::Ready => {
            p.text_fit(&trf("Let's find {}'s battery", &[&kind.your()]), ix, yy, iw, 34.0, 22.0, 600, pal.text);
            yy += 44.0;
            yy += p.para(
                &trf(
                    "For half a minute, Voltray watches what the device reports. Turn {} off, then on again: most devices report their level as they wake up.",
                    &[&kind.the()],
                ),
                ix,
                yy,
                iw.min(560.0),
                14.0,
                400,
                pal.sub,
                22.0,
            );
            yy += 12.0;
            for line in [
                trf("Read-only: Voltray never sends anything to {}.", &[&kind.your()]),
                tr("Keys you press are ignored and never kept.").to_string(),
                tr("Everything stays on this PC.").to_string(),
            ] {
                p.icon(Icon::Check, ix, yy + 4.0, 16.0, pal.charging);
                p.text_fit(&line, ix + 26.0, yy, iw - 26.0, 24.0, 14.0, 400, pal.text);
                yy += 28.0;
            }
            yy += 12.0;
            button_fit(p, ui, tr("Start the scan"), ix, yy, 36.0, Hit::StartScan, true);
            link(p, ui, not_recognised(), ix, yy + 46.0, ask_for(a));
        }
        Step::Listening { secs_left, caught } => {
            let (cx, cy) = (ix + 74.0, yy + 74.0);
            p.ring(cx, cy, 62.0, 8.0, pal.track, 1.0);
            p.arc(cx, cy, 62.0, 8.0, *secs_left as f32 / 30.0, pal.accent_ink);
            p.text(&trf("{} s", &[&secs_left]), cx - 60.0, cy - 30.0, 120.0, 40.0, 30.0, 600, pal.text, Align::Center);
            p.text(tr("listening"), cx - 60.0, cy + 8.0, 120.0, 20.0, 13.0, 400, pal.sub, Align::Center);
            let tx = ix + 172.0;
            let tw = iw - 172.0;
            let turn = p.wrap(&trf("Turn {} off, then on again", &[&kind.your()]), 20.0, 600, tw);
            for (i, l) in turn.iter().enumerate() {
                p.text(l, tx, yy + 14.0 + i as f32 * 26.0, tw, 32.0, 20.0, 600, pal.text, Align::Left);
            }
            yy += (turn.len().max(1) - 1) as f32 * 26.0;
            let caught_text = match caught {
                0 => tr("Nothing caught yet.").to_string(),
                1 => tr("1 message caught so far.").to_string(),
                n => trf("{} messages caught so far.", &[&n]),
            };
            p.text(&caught_text, tx, yy + 50.0, tw, 20.0, 13.5, 400, pal.sub, Align::Left);
            let bw = button_fit(p, ui, tr("Show what was caught"), tx, yy + 84.0, 36.0, Hit::ShowCaught, true);
            // Under the other one where the words are too long for both.
            let beside = bw + 8.0 + p.measure(tr("Cancel"), 14.0, 600) + 40.0 <= tw;
            let (bx, by) = if beside { (tx + bw + 8.0, yy + 84.0) } else { (tx, yy + 128.0) };
            button_fit(p, ui, tr("Cancel"), bx, by, 36.0, Hit::CancelScan, false);
        }
        Step::Pick => {
            p.text_fit(tr("Which number looks like your battery?"), ix, yy, iw, 34.0, 22.0, 600, pal.text);
            yy += 40.0;
            p.text_fit(&trf("If you don't know, pick the one that changed when {} woke up.", &[&kind.the()]), ix, yy, iw, 20.0, 13.5, 400, pal.sub);
            yy += 32.0;
            if a.candidates.is_empty() {
                yy += p.para(
                    tr("Nothing looked like a battery level. Scan again, and turn the device off and on while Voltray listens."),
                    ix,
                    yy,
                    iw.min(560.0),
                    14.0,
                    400,
                    pal.text,
                    22.0,
                );
                yy += 16.0;
            }
            for (i, c) in a.candidates.iter().enumerate() {
                let hit = Hit::Candidate(i);
                let selected = ui.pick == i;
                let hovered = ui.hover.as_ref() == Some(&hit);
                p.fill(ix, yy, iw, 62.0, 6.0, if hovered { pal.card_hover } else { pal.control }, 1.0);
                if selected {
                    p.fill(ix, yy, iw, 62.0, 6.0, pal.accent, 0.12);
                    p.stroke(ix, yy, iw, 62.0, 6.0, 1.5, pal.accent_ink, 1.0);
                } else {
                    p.stroke(ix, yy, iw, 62.0, 6.0, 1.0, pal.border, 1.0);
                }
                p.text(&c.value.to_string(), ix + 16.0, yy, 70.0, 62.0, 26.0, 600, pal.text, Align::Left);
                p.text(&c.title, ix + 94.0, yy + 11.0, iw - 110.0, 20.0, 14.0, 400, pal.text, Align::Left);
                p.text(&c.sub, ix + 94.0, yy + 31.0, iw - 110.0, 18.0, 12.5, 400, pal.sub, Align::Left);
                p.hit(ix, yy, iw, 62.0, hit);
                yy += 74.0;
            }
            let mut bx = ix;
            if !a.candidates.is_empty() {
                bx += button_fit(p, ui, tr("Use this"), bx, yy, 36.0, Hit::UseThis, true) + 8.0;
            }
            button_fit(p, ui, tr("Scan again"), bx, yy, 36.0, Hit::ScanAgain, a.candidates.is_empty());
            link(p, ui, not_recognised(), ix, yy + 46.0, ask_for(a));
        }
        Step::Saved => {
            p.text_fit(&trf("Done: {} shows with the others", &[&kind.your()]), ix, yy, iw, 34.0, 22.0, 600, pal.text);
            yy += 44.0;
            yy += p.para(
                tr("Voltray now listens for its level, read-only, like it does for the others. It updates whenever the device reports it."),
                ix,
                yy,
                iw.min(560.0),
                14.0,
                400,
                pal.sub,
                22.0,
            );
            yy += 16.0;
            button_fit(p, ui, tr("Back to devices"), ix, yy, 36.0, Hit::Go(Page::List), true);
        }
    }
    if let Some(n) = &a.note {
        p.para(n, ix, y + h - 44.0, iw, 12.5, 400, pal.sub, 18.0);
    }
    h
}

// ------------------------------------------------------------------ my device isn't recognised

/// The link that opens the page, the same words everywhere.
fn not_recognised() -> &'static str {
    tr("My device isn't recognised\u{2026}")
}

/// Opens the page on the device picked in "Add a device".
fn ask_for(a: &hm::AddView) -> Hit {
    a.target.clone().map_or(Hit::Go(Page::Ask), Hit::AskFor)
}

/// Words that open something; returns their width.
fn link(p: &mut P, ui: &Ui, label: &str, x: f32, y: f32, hit: Hit) -> f32 {
    let c = p.pal.accent_ink;
    let w = p.measure(label, 13.0, 600) + 4.0;
    p.text(label, x, y, w, 22.0, 13.0, if ui.hover.as_ref() == Some(&hit) { 600 } else { 400 }, c, Align::Left);
    p.hit(x, y, w, 22.0, hit);
    w
}

/// Which device, what's wrong, then exactly what GitHub gets.
fn ask_page(p: &mut P, v: &View, ui: &Ui, x0: f32, cw: f32) -> f32 {
    let pal = p.pal;
    let a = &v.ask;
    link(p, ui, tr("\u{2039}  Add a device"), x0, 18.0, Hit::Go(Page::Add));
    p.text_fit(tr("My device isn't recognised"), x0, 42.0, cw, 40.0, 28.0, 600, pal.text);
    let mut y = 84.0;
    y += p.para(tr("Send its details to the project on GitHub, so it can be added for everyone."), x0, y, cw, 13.0, 400, pal.sub, 18.0) + 18.0;
    let w = cw.min(860.0);
    let (ix, iw) = (x0 + 20.0, w - 40.0);

    // Which device?
    let target = a.state.target.as_deref();
    let rows = a.choices.len() + 1;
    p.card(x0, y, w, 56.0 + rows as f32 * 70.0 + 12.0);
    p.title(tr("Which device?"), ix, y + 18.0, iw);
    y += 56.0;
    for c in &a.choices {
        ask_row(p, ui, &c.key, &c.name, &c.sub, Some((c.kind, c.level)), target == Some(&c.key), ix, y, iw);
        y += 70.0;
    }
    ask_row(p, ui, ask::NOT_LISTED, tr("It's not in this list"), tr("Name it on GitHub"), None, target == Some(ask::NOT_LISTED), ix, y, iw);
    y += 70.0 + 12.0 + GAP;
    let Some(key) = target else { return y + PAD - GAP };
    let kind = a.choices.iter().find(|c| c.key == key).map_or(Kind::Other, |c| c.kind);

    // What's wrong?
    let title_w = p.measure(tr("What's wrong?"), 15.0, 600) + 24.0;
    let widths: Vec<f32> = Problem::ALL.iter().map(|q| p.measure(q.label(), 13.5, 600) + 30.0).collect();
    let beside = title_w + widths.iter().sum::<f32>() + 8.0 * 3.0 <= iw;
    let mut chips = Vec::new();
    let (cx0, mut cy) = if beside { (title_w, 14.0) } else { (0.0, 50.0) };
    let mut cx = cx0;
    for w in &widths {
        if cx > cx0 && cx + w > iw {
            cx = cx0;
            cy += 40.0;
        }
        chips.push((cx, cy));
        cx += w + 8.0;
    }
    let scan_text = match a.state.listening {
        Some((left, _)) => trf("Listening: {} s left. Turn {} off, then on again.", &[&left, &kind.the()]),
        None if a.scanned => tr("Add what the scan caught (numbers only): it helps a lot.").to_string(),
        None => tr("Add what a 30-second scan catches (numbers only): it helps a lot.").to_string(),
    };
    let (scan_link, scan_hit) = match a.state.listening {
        Some(_) => (tr("Stop"), Hit::AskStop),
        None if a.scanned => (tr("Scan again"), Hit::AskScan),
        None => (tr("Scan now"), Hit::AskScan),
    };
    let scan_lines = p.wrap(&scan_text, 13.0, 400, iw - 28.0);
    let link_w = p.measure(scan_link, 13.0, 600) + 4.0;
    let last_w = scan_lines.last().map_or(0.0, |l| p.measure(l, 13.0, 400));
    let link_below = 28.0 + last_w + 10.0 + link_w > iw;
    let mut h = cy + 32.0 + 16.0;
    if a.can_scan {
        h += scan_lines.len() as f32 * 20.0 + if link_below { 22.0 } else { 0.0 } + 12.0;
    }
    p.card(x0, y, w, h);
    p.title(tr("What's wrong?"), ix, y + 18.0, iw);
    for ((q, (dx, dy)), cw) in Problem::ALL.iter().zip(&chips).zip(&widths) {
        let (hit, on) = (Hit::AskProblem(*q), a.state.problem == *q);
        let hovered = ui.hover.as_ref() == Some(&hit);
        let (bx, by) = (ix + dx, y + dy);
        if on {
            p.fill(bx, by, *cw, 32.0, 16.0, pal.accent, 1.0);
        } else {
            p.fill(bx, by, *cw, 32.0, 16.0, if hovered { pal.control_hover } else { pal.control }, 1.0);
            p.stroke(bx, by, *cw, 32.0, 16.0, 1.0, pal.border, 1.0);
        }
        p.text(q.label(), bx, by, *cw, 32.0, 13.5, if on { 600 } else { 400 }, if on { pal.on_accent } else { pal.text }, Align::Center);
        p.hit(bx, by, *cw, 32.0, hit);
    }
    if a.can_scan {
        let sy = y + cy + 32.0 + 12.0;
        if a.state.listening.is_none() {
            checkbox(p, ix, sy + 1.0, a.state.with_scan, true);
            p.hit(ix - 4.0, sy - 3.0, 32.0 + last_w.max(if scan_lines.len() > 1 { iw - 28.0 } else { 0.0 }), scan_lines.len() as f32 * 20.0 + 4.0, Hit::AskTick);
        } else {
            let left = a.state.listening.map_or(0, |l| l.0);
            p.ring(ix + 9.0, sy + 10.0, 7.0, 2.4, pal.track, 1.0);
            p.arc(ix + 9.0, sy + 10.0, 7.0, 2.4, left as f32 / crate::scan::SCAN_SECS as f32, pal.accent_ink);
        }
        for (i, l) in scan_lines.iter().enumerate() {
            p.text(l, ix + 28.0, sy + i as f32 * 20.0, iw - 28.0, 20.0, 13.0, 400, pal.sub, Align::Left);
        }
        let ly = sy + scan_lines.len() as f32 * 20.0;
        let (lx, ly) = if link_below { (ix + 28.0, ly) } else { (ix + 28.0 + last_w + 10.0, ly - 21.0) };
        link(p, ui, scan_link, lx, ly, scan_hit);
    }
    y += h + GAP;

    // What GitHub will get: every line of it, and nothing else.
    let checks = [
        tr("No user name or PC name"),
        tr("No folders or file paths"),
        tr("No keys you pressed"),
        tr("Public only once you press Submit on GitHub"),
    ];
    let two = iw >= 640.0;
    let checks_w = if two { 236.0 } else { iw };
    let box_w = if two { iw - checks_w - 20.0 } else { iw };
    let what_w = a.rows.iter().map(|(k, _)| p.measure(k, 13.0, 400)).fold(0.0, f32::max) + 16.0;
    let value_w = box_w - 32.0 - what_w;
    let title_lines = p.wrap(&a.title, 13.0, 600, box_w - 32.0);
    let lines: Vec<Vec<String>> = a.rows.iter().map(|(_, s)| p.wrap(s, 13.0, 400, value_w)).collect();
    let box_h = 14.0 + title_lines.len() as f32 * 20.0 + 6.0 + lines.iter().map(|l| l.len() as f32 * 20.0 + 2.0).sum::<f32>() + 12.0;
    let check_lines: Vec<Vec<String>> = checks.iter().map(|c| p.wrap(c, 13.0, 400, checks_w - 26.0)).collect();
    let checks_h = check_lines.iter().map(|l| l.len() as f32 * 18.0 + 8.0).sum::<f32>();
    let open = tr("Open on GitHub");
    let open_w = p.measure(open, 14.0, 600) + 60.0;
    let note = tr("Opens GitHub in your browser with this text. Needs a free account.");
    let note_w = p.measure(note, 12.5, 400);
    let note_beside = open_w + 12.0 + note_w <= iw;
    let note_lines = if note_beside { vec![note.to_string()] } else { p.wrap(note, 12.5, 400, iw) };
    let body_h = if two { box_h.max(checks_h) } else { box_h + 14.0 + checks_h };
    let h = 54.0 + body_h + 16.0 + 36.0 + if note_beside { 0.0 } else { 8.0 + note_lines.len() as f32 * 18.0 } + 20.0;
    p.card(x0, y, w, h);
    let copy = if a.state.copied { tr("Copied") } else { tr("Copy") };
    let copy_w = p.measure(copy, 13.0, 600) + 4.0;
    p.title(tr("What GitHub will get"), ix, y + 18.0, iw - copy_w - 12.0);
    link(p, ui, copy, ix + iw - copy_w, y + 19.0, Hit::AskCopy);
    let by = y + 54.0;
    p.fill(ix, by, box_w, box_h, 6.0, pal.field, 1.0);
    p.stroke(ix, by, box_w, box_h, 6.0, 1.0, pal.border, 1.0);
    let mut ly = by + 14.0;
    for l in &title_lines {
        p.text(l, ix + 16.0, ly, box_w - 32.0, 20.0, 13.0, 600, pal.text, Align::Left);
        ly += 20.0;
    }
    ly += 6.0;
    for ((what, _), value) in a.rows.iter().zip(&lines) {
        p.text(what, ix + 16.0, ly, what_w, 20.0, 13.0, 400, pal.accent_ink, Align::Left);
        for l in value {
            p.text(l, ix + 16.0 + what_w, ly, value_w, 20.0, 13.0, 400, pal.text, Align::Left);
            ly += 20.0;
        }
        ly += 2.0;
    }
    let (kx, mut ky) = if two { (ix + box_w + 20.0, by + 6.0) } else { (ix, by + box_h + 14.0) };
    for l in &check_lines {
        p.icon(Icon::Check, kx, ky + 1.0, 16.0, pal.charging);
        for s in l {
            p.text(s, kx + 26.0, ky, checks_w - 26.0, 18.0, 13.0, 400, pal.text, Align::Left);
            ky += 18.0;
        }
        ky += 8.0;
    }
    let oy = by + body_h + 16.0;
    button(p, ui, "", ix, oy, open_w, 36.0, Hit::AskOpen, true);
    p.icon(Icon::Out, ix + 16.0, oy + 10.0, 16.0, pal.on_accent);
    p.text(open, ix + 40.0, oy, open_w - 48.0, 36.0, 14.0, 600, pal.on_accent, Align::Left);
    for (i, l) in note_lines.iter().enumerate() {
        let (nx, ny) = if note_beside { (ix + open_w + 12.0, oy + 9.0) } else { (ix, oy + 44.0 + i as f32 * 18.0) };
        p.text(l, nx, ny, iw, 18.0, 12.5, 400, pal.sub, Align::Left);
    }
    y + h + PAD
}

/// "Help add this device": what it is, typed by its owner, then the text to
/// post, every line of it.
fn help_page(p: &mut P, a: &ask::Help, ui: &Ui, x0: f32, cw: f32, f: &mut Frame) -> f32 {
    let pal = p.pal;
    link(p, ui, tr("\u{2039}  Devices"), x0, 18.0, Hit::Back);
    p.text_fit(tr("Help add this device"), x0, 42.0, cw, 40.0, 28.0, 600, pal.text);
    let mut y = 84.0;
    y += p.para(tr("Voltray sees it but can't read its battery yet. These details show how it could."), x0, y, cw, 13.0, 400, pal.sub, 18.0) + 18.0;
    let w = cw.min(860.0);
    let (ix, iw) = (x0 + 20.0, w - 40.0);

    // The device, and what it's called on its box.
    let note = if a.device.bluetooth() { tr("Type it: the Bluetooth name can hold yours, so it's left out.") } else { tr("Correct it if you know better.") };
    let field_w = 340.0f32.min(iw);
    let beside = iw - field_w - 16.0 >= 220.0;
    let note_w = if beside { iw - field_w - 16.0 } else { iw };
    let note_lines = p.wrap(note, 12.5, 400, note_w);
    let note_h = note_lines.len() as f32 * 17.0;
    let h = 150.0 + if beside { 0.0 } else { note_h + 6.0 };
    p.card(x0, y, w, h);
    p.fill(ix, y + 18.0, 40.0, 40.0, 8.0, pal.off, 0.18);
    p.glyph(a.device.kind, ix + 20.0, y + 38.0, 20.0, pal.sub);
    p.text(&a.device.name, ix + 54.0, y + 19.0, iw - 54.0, 20.0, 14.5, 600, pal.text, Align::Left);
    p.text(a.device.sub(), ix + 54.0, y + 39.0, iw - 54.0, 18.0, 12.5, 400, pal.sub, Align::Left);
    p.text(tr("Brand and model, as on the box"), ix, y + 70.0, iw, 18.0, 12.5, 400, pal.sub, Align::Left);
    let fy = y + 92.0;
    p.fill(ix, fy, field_w, 36.0, 4.0, pal.field, 1.0);
    p.stroke(ix, fy, field_w, 36.0, 4.0, 1.0, pal.border, 1.0);
    if ui.name_focus {
        p.fill(ix + 1.0, fy + 34.0, field_w - 2.0, 2.0, 1.0, pal.accent_ink, 1.0);
    } else {
        p.fill(ix + 3.0, fy + 35.0, field_w - 6.0, 1.0, 0.0, pal.sub, 0.6);
    }
    if !ui.live_name {
        p.text(&a.typed, ix + 11.0, fy, field_w - 22.0, 36.0, 14.0, 400, pal.text, Align::Left);
    }
    let field = p.r(ix + 11.0, fy + 7.0, field_w - 22.0, 22.0);
    if field.y >= p.top && field.y + field.h <= p.pic.h as f32 {
        f.name_field = Some(field);
    }
    p.hit(ix, fy, field_w, 36.0, Hit::Name);
    let (nx, ny) = if beside { (ix + field_w + 16.0, fy + 18.0 - note_h / 2.0) } else { (ix, fy + 42.0) };
    for (i, l) in note_lines.iter().enumerate() {
        p.text(l, nx, ny + i as f32 * 17.0, note_w, 17.0, 12.5, 400, pal.sub, Align::Left);
    }
    y += h + GAP;

    // What a scan heard, for USB.
    if a.can_scan {
        let text = match a.listening {
            Some((left, _)) => trf("Listening: {} s left. Turn {} off, then on again.", &[&left, &a.device.kind.the()]),
            None if a.scanned => tr("Add what the scan caught (numbers only): it helps a lot.").to_string(),
            None => tr("Add what a 30-second scan catches (numbers only): it helps a lot.").to_string(),
        };
        let (label, hit) = match a.listening {
            Some(_) => (tr("Stop"), Hit::AskStop),
            None if a.scanned => (tr("Scan again"), Hit::AskScan),
            None => (tr("Scan now"), Hit::AskScan),
        };
        let bw = p.measure(label, 14.0, 400) + 36.0;
        let ticks = a.scanned && a.listening.is_none();
        let tx = ix + if ticks { 28.0 } else { 0.0 };
        let tw = ix + iw - bw - 16.0 - tx;
        let lines = p.wrap(&text, 13.0, 400, tw);
        let h = (lines.len() as f32 * 20.0 + 28.0).max(58.0);
        p.card(x0, y, w, h);
        let ty = y + (h - lines.len() as f32 * 20.0) / 2.0;
        if ticks {
            checkbox(p, ix, ty + 1.0, a.with_scan, true);
            p.hit(ix - 4.0, ty - 3.0, 32.0 + tw, lines.len() as f32 * 20.0 + 6.0, Hit::AskTick);
        }
        for (i, l) in lines.iter().enumerate() {
            p.text(l, tx, ty + i as f32 * 20.0, tw, 20.0, 13.0, 400, pal.sub, Align::Left);
        }
        button(p, ui, label, ix + iw - bw, y + (h - 34.0) / 2.0, bw, 34.0, hit, false);
        y += h + GAP;
    }

    // The text: every line of it, and nothing else.
    let mut checks = vec![tr("No user name or PC name"), tr("No folders or file paths"), tr("You post it, not Voltray")];
    if a.device.bluetooth() {
        checks.insert(1, tr("No Bluetooth name or address"));
    }
    let two = iw >= 640.0;
    let checks_w = if two { 236.0 } else { iw };
    let box_w = if two { iw - checks_w - 20.0 } else { iw };
    let what_w = a.rows.iter().map(|(k, _)| p.measure(k, 13.0, 400)).fold(0.0, f32::max) + 16.0;
    let value_w = box_w - 32.0 - what_w;
    let title_lines = p.wrap(&a.title, 13.0, 600, box_w - 32.0);
    let rows: Vec<Vec<String>> = a.rows.iter().map(|(_, s)| p.wrap(s, 13.0, 400, value_w)).collect();
    let box_h = 14.0 + title_lines.len() as f32 * 20.0 + 6.0 + rows.iter().map(|l| l.len() as f32 * 20.0 + 2.0).sum::<f32>() + 12.0;
    let check_lines: Vec<Vec<String>> = checks.iter().map(|c| p.wrap(c, 13.0, 400, checks_w - 26.0)).collect();
    let checks_h = check_lines.iter().map(|l| l.len() as f32 * 18.0 + 8.0).sum::<f32>();
    let body_h = if two { box_h.max(checks_h) } else { box_h + 14.0 + checks_h };
    let buttons = [(tr("Open on GitHub"), Hit::HelpGitHub), (tr("Copy and open Discord"), Hit::HelpDiscord)];
    let widths = buttons.each_ref().map(|(l, _)| p.measure(l, 14.0, 600) + 60.0);
    let stacked = widths[0] + 8.0 + widths[1] > iw;
    let said = if a.copied { p.wrap(tr("Copied. Paste it in #my-device on Discord. Thank you!"), 12.5, 400, iw) } else { Vec::new() };
    let h = 54.0 + body_h + 16.0 + 36.0 + if stacked { 42.0 } else { 0.0 } + if said.is_empty() { 0.0 } else { 8.0 + said.len() as f32 * 18.0 } + 20.0;
    p.card(x0, y, w, h);
    p.title(tr("What you'll post"), ix, y + 18.0, iw);
    let by = y + 54.0;
    p.fill(ix, by, box_w, box_h, 6.0, pal.field, 1.0);
    p.stroke(ix, by, box_w, box_h, 6.0, 1.0, pal.border, 1.0);
    let mut ly = by + 14.0;
    for l in &title_lines {
        p.text(l, ix + 16.0, ly, box_w - 32.0, 20.0, 13.0, 600, pal.text, Align::Left);
        ly += 20.0;
    }
    ly += 6.0;
    for ((what, _), value) in a.rows.iter().zip(&rows) {
        p.text(what, ix + 16.0, ly, what_w, 20.0, 13.0, 400, pal.accent_ink, Align::Left);
        for l in value {
            p.text(l, ix + 16.0 + what_w, ly, value_w, 20.0, 13.0, 400, pal.text, Align::Left);
            ly += 20.0;
        }
        ly += 2.0;
    }
    let (kx, mut ky) = if two { (ix + box_w + 20.0, by + 6.0) } else { (ix, by + box_h + 14.0) };
    for l in &check_lines {
        p.icon(Icon::Check, kx, ky + 1.0, 16.0, pal.charging);
        for s in l {
            p.text(s, kx + 26.0, ky, checks_w - 26.0, 18.0, 13.0, 400, pal.text, Align::Left);
            ky += 18.0;
        }
        ky += 8.0;
    }
    let mut oy = by + body_h + 16.0;
    let mut bx = ix;
    for ((label, hit), bw) in buttons.into_iter().zip(widths) {
        let accent = hit == Hit::HelpGitHub;
        let ink = if accent { pal.on_accent } else { pal.text };
        button(p, ui, "", bx, oy, bw, 36.0, hit, accent);
        if accent {
            p.icon(Icon::Out, bx + 16.0, oy + 10.0, 16.0, ink);
        } else {
            p.discord(bx + 24.0, oy + 18.0, 18.0);
        }
        p.text(label, bx + 42.0, oy, bw - 46.0, 36.0, 14.0, if accent { 600 } else { 400 }, ink, Align::Left);
        if stacked && accent {
            oy += 42.0;
        } else {
            bx += bw + 8.0;
        }
    }
    for (i, l) in said.iter().enumerate() {
        p.text(l, ix, oy + 44.0 + i as f32 * 18.0, iw, 18.0, 12.5, 400, pal.sub, Align::Left);
    }
    y + h + PAD
}

/// A device to pick: a round tick, its level around its icon, its name.
fn ask_row(p: &mut P, ui: &Ui, key: &str, name: &str, sub: &str, device: Option<(Kind, Option<(u8, bool)>)>, on: bool, x: f32, y: f32, w: f32) {
    let pal = p.pal;
    let hit = Hit::AskPick(key.to_string());
    let hovered = ui.hover.as_ref() == Some(&hit);
    p.fill(x, y, w, 62.0, 6.0, if hovered { pal.card_hover } else { pal.control }, 1.0);
    if on {
        p.fill(x, y, w, 62.0, 6.0, pal.accent, 0.12);
    }
    p.stroke(x, y, w, 62.0, 6.0, 1.0, if on { pal.accent_ink } else { pal.border }, 1.0);
    p.ring(x + 24.0, y + 31.0, 8.0, 1.2, if on { pal.accent_ink } else { pal.sub }, 1.0);
    if on {
        p.circle(x + 24.0, y + 31.0, 4.5, pal.accent_ink, 1.0);
    }
    let mut tx = x + 48.0;
    if let Some((kind, level)) = device {
        let (cx, cy) = (x + 64.0, y + 31.0);
        p.ring(cx, cy, 14.0, 2.4, pal.track, 1.0);
        if let Some((l, charging)) = level {
            p.arc(cx, cy, 14.0, 2.4, l as f32 / 100.0, if charging { pal.charging } else { pal.text });
        }
        p.glyph(kind, cx, cy, 14.7, if level.is_some() { pal.text } else { pal.sub });
        tx = x + 92.0;
    }
    p.text(name, tx, y + 11.0, x + w - 16.0 - tx, 20.0, 14.0, 600, pal.text, Align::Left);
    p.text(sub, tx, y + 31.0, x + w - 16.0 - tx, 18.0, 12.5, 400, pal.sub, Align::Left);
    p.hit(x, y, w, 62.0, hit);
}

// ------------------------------------------------------------------ alerts, make it yours, settings

/// A device on the Alerts page: which alerts it has; a click opens its page.
fn alert_row(p: &mut P, ui: &Ui, d: &Device, follows: bool, x: f32, y: f32, w: f32) {
    let pal = p.pal;
    let hit = Hit::Open(d.key.clone());
    if ui.hover.as_ref() == Some(&hit) {
        p.fill(x - 8.0, y + 2.0, w + 16.0, 52.0, 4.0, pal.card_hover, 1.0);
    }
    p.circle(x + 18.0, y + 28.0, 18.0, pal.control, 1.0);
    p.glyph(d.e.kind, x + 18.0, y + 28.0, 18.0, pal.text);
    let state = hm::alerts_text(&d.e);
    let on = d.e.low_alert || d.e.charged_alert;
    let sw = p.measure(&state, 14.0, 400).min(w * 0.5);
    let tw = w - 52.0 - sw - 40.0;
    if follows {
        p.text(&d.e.name, x + 52.0, y, tw, 56.0, 14.0, 400, pal.text, Align::Left);
    } else {
        p.text(&d.e.name, x + 52.0, y + 8.0, tw, 22.0, 14.0, 400, pal.text, Align::Left);
        p.text(tr("Its own choices"), x + 52.0, y + 29.0, tw, 18.0, 12.5, 400, pal.sub, Align::Left);
    }
    p.text(&state, x + w - sw - 24.0, y, sw + 1.0, 56.0, 14.0, 400, if on { pal.text } else { pal.sub }, Align::Right);
    p.into(x + w - 14.0, y + 28.0, pal.sub);
    p.hit(x - 8.0, y + 2.0, w + 16.0, 52.0, hit);
}

fn alerts_page(p: &mut P, v: &View, ui: &Ui, x0: f32, cw: f32, f: &mut Frame) -> f32 {
    let pal = p.pal;
    let mut y = page_title(p, tr("Alerts"), Some(tr("New alerts start off. A device's own choices, on its page, win over the ones here.")), x0, cw);
    let w = cw.min(760.0);
    let (ix, iw) = (x0 + 20.0, w - 40.0);

    let shown: Vec<&Device> = v.shown().collect();
    if !shown.is_empty() {
        let h = 52.0 + shown.len() as f32 * 56.0 + 10.0;
        p.card(x0, y, w, h);
        p.title(tr("Your devices"), ix, y + 18.0, iw);
        for (i, d) in shown.iter().enumerate() {
            alert_row(p, ui, d, d.e.follows(v.defaults), ix, y + 52.0 + i as f32 * 56.0, iw);
        }
        y += h + GAP;
    }

    let low_sub = tr("A Windows notification when a device gets low.");
    let full_sub = tr("When a device is full.");
    let h = 176.0 + switch_h(p, iw, Some(low_sub)) + switch_h(p, iw, Some(full_sub));
    p.card(x0, y, w, h);
    p.title(tr("For every device"), ix, y + 18.0, iw);
    let mut yy = y + 60.0;
    yy += switch_row(p, ui, ix, yy, iw, tr("Low battery alerts"), Some(low_sub), v.defaults.low_alerts, Hit::DefaultLow);
    yy += 22.0;
    p.text(tr("Warn me at"), ix, yy, iw - 60.0, 22.0, 14.0, 400, pal.text, Align::Left);
    p.text(&pct(v.defaults.warn), ix + iw - 60.0, yy, 60.0, 22.0, 14.0, 600, pal.text, Align::Right);
    yy += 40.0;
    let track = slider(p, ui, ix - 6.0, yy, iw + 12.0, v.defaults.warn, Hit::DefaultSlider);
    f.sliders.push((track, SliderFor::Default));
    yy += 30.0;
    switch_row(p, ui, ix, yy, iw, tr("Tell me when it's charged"), Some(full_sub), v.defaults.charged_alerts, Hit::DefaultCharged);
    y += h + GAP;

    let start_on = v.look.start_reminder;
    let quiet_sub = tr("Alerts wait until you leave the game, unless something is about to die.");
    let start_sub = tr("One card for 10 seconds, listing what to plug in. Works with the in-game overlay off.");
    let overlay_sub = tr("A small battery over the game, when one gets low.");
    let h = 60.0
        + switch_h(p, iw, Some(quiet_sub))
        + 22.0
        + switch_h(p, iw, Some(start_sub))
        + 22.0
        + if start_on { 80.0 } else { 0.0 }
        + switch_h(p, iw, Some(overlay_sub))
        + 82.0;
    p.card(x0, y, w, h);
    p.title(tr("Games"), ix, y + 18.0, iw);
    let mut yy = y + 60.0;
    yy += switch_row(
        p,
        ui,
        ix,
        yy,
        iw,
        tr("Quiet while a game is full screen"),
        Some(quiet_sub),
        v.look.quiet_games,
        Hit::QuietGames,
    );
    yy += 22.0;
    yy += switch_row(
        p,
        ui,
        ix,
        yy,
        iw,
        tr("Charge reminder when a game starts"),
        Some(start_sub),
        start_on,
        Hit::StartReminder,
    );
    yy += 22.0;
    if start_on {
        p.text(tr("Devices under"), ix, yy, iw - 60.0, 22.0, 14.0, 400, pal.text, Align::Left);
        p.text(&pct(v.look.start_below), ix + iw - 60.0, yy, 60.0, 22.0, 14.0, 600, pal.text, Align::Right);
        yy += 40.0;
        let track = slider(p, ui, ix - 6.0, yy, iw + 12.0, v.look.start_below, Hit::StartSlider);
        f.sliders.push((track, SliderFor::Start));
        yy += 40.0;
    }
    yy += switch_row(p, ui, ix, yy, iw, tr("In-game overlay"), Some(overlay_sub), v.overlay.on, Hit::Overlay);
    button_fit(p, ui, tr("Overlay settings"), ix, yy + 30.0, 34.0, Hit::Go(Page::Overlay), false);
    y += h + GAP;

    let reminder = v.look.remind_at.filter(|&t| t > v.now);
    let evening_sub = tr("One reminder for anything that won't last tomorrow.");
    let sh = switch_h(p, iw, Some(evening_sub));
    let h = 60.0 + sh + 14.0 + if reminder.is_some() { 44.0 } else { 0.0 };
    p.card(x0, y, w, h);
    p.title(tr("Reminders"), ix, y + 18.0, iw);
    switch_row(p, ui, ix, y + 60.0, iw, tr("Evening check at 22:00"), Some(evening_sub), v.look.evening, Hit::Evening);
    if let Some(t) = reminder {
        let ry = y + 60.0 + sh + 10.0;
        let cancel_w = p.measure(tr("Cancel it"), 14.0, 400) + 32.0;
        p.text(&trf("Reminder set for {}", &[&hm::clock(t, v.tz)]), ix, ry, iw - cancel_w - 10.0, 34.0, 14.0, 400, pal.text, Align::Left);
        button(p, ui, tr("Cancel it"), ix + iw - cancel_w, ry, cancel_w, 34.0, Hit::CancelRemind, false);
    }
    y + h + PAD
}

// ------------------------------------------------------------------ in-game overlay

/// The made-up game behind the overlay previews: a sunset over mountains.
const SKY: [(f32, [u8; 3]); 6] =
    [(0.0, [20, 32, 61]), (0.36, [43, 61, 107]), (0.43, [63, 70, 113]), (0.57, [118, 91, 124]), (0.64, [168, 117, 111]), (0.725, [228, 146, 94])];
const HORIZON: f32 = 0.73;
const FAR: [(f32, f32); 12] = [
    (0.0, 0.765),
    (0.05, 0.748),
    (0.14, 0.80),
    (0.237, 0.69),
    (0.335, 0.79),
    (0.424, 0.732),
    (0.52, 0.815),
    (0.62, 0.705),
    (0.72, 0.788),
    (0.818, 0.718),
    (0.915, 0.80),
    (1.0, 0.768),
];
const NEAR: [(f32, f32); 8] = [(0.0, 0.865), (0.08, 0.838), (0.325, 0.826), (0.465, 0.905), (0.61, 0.847), (0.74, 0.913), (0.885, 0.856), (1.0, 0.88)];
const GROUND: [(f32, f32); 6] = [(0.0, 0.94), (0.17, 0.925), (0.41, 0.945), (0.65, 0.93), (0.85, 0.95), (1.0, 0.94)];
/// The sky of the small previews (the style tiles, the corner picker).
const DUSK: (Rgb, Rgb) = (rgbf([22, 34, 66]), rgbf([74, 64, 112]));
/// Real screens are wider than the preview: the overlay is drawn this much
/// bigger than true scale, so it can be read.
const OV_PREVIEW_W: f32 = 700.0;

fn mix(a: Rgb, b: Rgb, k: f32) -> Rgb {
    [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k, a[2] + (b[2] - a[2]) * k]
}

fn ridge(pts: &[(f32, f32)], u: f32) -> f32 {
    let i = pts.windows(2).position(|w| u <= w[1].0).unwrap_or(pts.len() - 2);
    let ((u0, v0), (u1, v1)) = (pts[i], pts[i + 1]);
    v0 + (v1 - v0) * ((u - u0) / (u1 - u0)).clamp(0.0, 1.0)
}

fn sky(v: f32) -> Rgb {
    let i = SKY.windows(2).position(|w| v <= w[1].0).unwrap_or(SKY.len() - 2);
    let ((v0, c0), (v1, c1)) = (SKY[i], SKY[i + 1]);
    mix(rgbf(c0), rgbf(c1), ((v - v0) / (v1 - v0)).clamp(0.0, 1.0))
}

impl P<'_> {
    /// A top-to-bottom gradient in a rounded box; `round_bottom` false keeps
    /// the bottom corners square (the top of a tile).
    fn gradient(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, top: Rgb, bottom: Rgb, round_bottom: bool) {
        let Rect { x, y, w, h } = self.snapped(x, y, w, h);
        let r = r * self.s;
        let shape_h = if round_bottom { h } else { h + r };
        let (pw, ph) = self.pic.dims();
        for py in (y.floor().max(0.0) as usize)..((y + h).ceil().max(0.0) as usize).min(ph) {
            let fy = py as f32 + 0.5;
            let c = mix(top, bottom, ((fy - y) / h).clamp(0.0, 1.0));
            let edge = (fy - y).min(y + h - fy).clamp(0.0, 1.0);
            for px in (x.floor().max(0.0) as usize)..((x + w).ceil().max(0.0) as usize).min(pw) {
                let cov = coverage(rrect(px as f32 + 0.5, fy, x, y, w, shape_h, r)) * if round_bottom { 1.0 } else { edge.max(0.5) };
                if cov > 0.0 {
                    self.pic.blend(px, py, c, cov.min(1.0));
                }
            }
        }
    }

    /// The made-up game, in the box (DIPs): sunset, mountains and, with
    /// `hud`, a crosshair, health, ammo and a minimap like a real game has.
    fn game(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, hud: bool, map_left: bool) {
        let Rect { x: bx, y: by, w: bw, h: bh } = self.snapped(x, y, w, h);
        let rr = r * self.s;
        let (pw, ph) = self.pic.dims();
        let (sun_x, sun_y, sun_r) = (bx + 0.73 * bw, by + 0.672 * bh, 0.125 * bw);
        let plain = rgbf([42, 34, 56]);
        let glow = rgbf([250, 205, 145]);
        let line = rgbf([240, 162, 102]);
        let layers = [(&FAR[..], rgbf([59, 51, 82])), (&NEAR[..], rgbf([33, 28, 49])), (&GROUND[..], rgbf([16, 13, 25]))];
        for py in (by.floor().max(0.0) as usize)..((by + bh).ceil().max(0.0) as usize).min(ph) {
            let fy = py as f32 + 0.5;
            let v = (fy - by) / bh;
            let base = if v < HORIZON { sky(v) } else { plain };
            let base = mix(base, line, (1.0 - (v - HORIZON + 0.004).abs() / 0.01).max(0.0) * 0.85);
            for px in (bx.floor().max(0.0) as usize)..((bx + bw).ceil().max(0.0) as usize).min(pw) {
                let fx = px as f32 + 0.5;
                let cov = coverage(rrect(fx, fy, bx, by, bw, bh, rr));
                if cov <= 0.0 {
                    continue;
                }
                let u = (fx - bx) / bw;
                let d = (fx - sun_x).hypot(fy - sun_y) / sun_r;
                let g = (1.0 - d).clamp(0.0, 1.0);
                let g = g * g * (3.0 - 2.0 * g) * if v < HORIZON { 0.97 } else { 0.55 };
                let mut c = mix(base, glow, g);
                for (pts, col) in &layers {
                    let k = ((v - ridge(pts, u)) * bh + 0.5).clamp(0.0, 1.0);
                    if k > 0.0 {
                        c = mix(c, *col, k);
                    }
                }
                self.pic.blend(px, py, c, cov);
            }
        }
        if !hud {
            return;
        }
        let white = rgbf([236, 236, 242]);
        // Crosshair.
        let (cx, cy, arm, th) = (x + w / 2.0, y + h / 2.0, (w * 0.017).max(5.0), (w * 0.0019).max(1.2));
        self.fill(cx - arm, cy - th / 2.0, arm * 2.0, th, 0.0, white, 0.9);
        self.fill(cx - th / 2.0, cy - arm, th, arm * 2.0, 0.0, white, 0.9);
        // Minimap, on the side the overlay leaves free.
        let (mx, my, mr) = (x + if map_left { 0.08 } else { 0.92 } * w, y + 0.146 * h, 0.05 * w);
        self.circle(mx, my, mr, rgbf([16, 22, 44]), 0.75);
        self.ring(mx, my, mr, (w * 0.0028).max(1.0), rgbf([92, 96, 114]), 1.0);
        // Health.
        let (hx, hy, hw, hh) = (x + 0.032 * w, y + 0.874 * h, 0.178 * w, (w * 0.0075).max(2.0));
        self.fill(hx, hy, hw, hh, hh / 2.0, white, 0.3);
        self.fill(hx, hy, hw * 0.7, hh, hh / 2.0, white, 0.92);
        let small = (w * 0.0135).max(7.0);
        self.text("HP 72", hx, hy + hh + 2.0, hw, small * 1.6, small, 600, white, Align::Left);
        // Ammo.
        let big = (w * 0.024).max(10.0);
        let right = x + 0.968 * w;
        let rest = self.measure("/ 90", small, 600);
        let base = hy + hh + 2.0 + small * 1.6;
        self.text("/ 90", right - rest, base - small * 1.5, rest + 2.0, small * 1.4, small, 600, rgbf([168, 168, 184]), Align::Left);
        let n = self.measure("24", big, 700);
        self.text("24", right - rest - 4.0 - n, base - big * 1.42, n + 2.0, big * 1.4, big, 700, white, Align::Left);
    }

    /// A premultiplied picture with its top-left at pixel (x, y), drawn
    /// only inside `clip` (pixels: left, top, right, bottom).
    fn blit(&mut self, src: &Picture, x: i32, y: i32, clip: (i32, i32, i32, i32)) {
        let (pw, ph) = self.pic.dims();
        let (cx0, cy0, cx1, cy1) = (clip.0.max(0), clip.1.max(0), clip.2.min(pw as i32), clip.3.min(ph as i32));
        for sy in 0..src.h {
            let ty = y + sy as i32;
            if ty < cy0 || ty >= cy1 {
                continue;
            }
            for sx in 0..src.w {
                let tx = x + sx as i32;
                if tx < cx0 || tx >= cx1 {
                    continue;
                }
                let s = &src.bgra[(sy * src.w + sx) * 4..][..4];
                if s[3] == 0 {
                    continue;
                }
                let k = 1.0 - s[3] as f32 / 255.0;
                let d = &mut self.pic.bgra[(ty as usize * pw + tx as usize) * 4..][..4];
                for i in 0..3 {
                    d[i] = (s[i] as f32 + d[i] as f32 * k + 0.5).min(255.0) as u8;
                }
            }
        }
    }

    /// The overlay drawn as in a game, its content (cards without shadow)
    /// placed by `corner` in the box (DIPs), `margin` DIPs from the edges.
    /// Returns the content's place, in DIPs.
    fn overlay_in(&mut self, frame: &od::Frame, corner: om::Corner, x: f32, y: f32, w: f32, h: f32, margin: f32) -> (f32, f32, f32, f32) {
        let b = self.r(x, y, w, h);
        let screen = om::Rect { l: b.x.round() as i32, t: b.y.round() as i32, r: (b.x + b.w).round() as i32, b: (b.y + b.h).round() as i32 };
        let (cx, cy, cw, ch) = frame.content;
        let (px, py) = om::place(corner, screen, cw, ch, (margin * self.s).round() as i32);
        self.blit(&frame.picture, px - cx, py - cy, (screen.l, screen.t, screen.r, screen.b));
        (px as f32 / self.s, py as f32 / self.s - self.dy, cw as f32 / self.s, ch as f32 / self.s)
    }
}

/// Would this device be on the overlay now? Ticked, and it answers.
fn on_overlay(v: &View, d: &Device) -> bool {
    d.online && d.level.is_some() && v.overlay.ticked(&d.key)
}

/// What the overlay shows for these devices: in alert mode one example (the
/// lowest ticked device, at most at its warning level), always on screen
/// every ticked device that answers. Made-up devices when none answers.
fn overlay_items(v: &View, when: om::When) -> Vec<om::Item> {
    let mut devs: Vec<om::Device> = v
        .shown()
        .filter(|d| on_overlay(v, d))
        .map(|d| om::Device {
            key: d.key.clone(),
            kind: d.e.kind,
            name: d.e.name.clone(),
            level: d.level,
            charging: d.charging,
            left: d.hours_left.filter(|_| !d.charging).map(crate::estimate::left_text),
            low: d.e.warn,
        })
        .collect();
    if devs.is_empty() {
        devs = om::sample_devices();
    }
    match when {
        om::When::Always => om::always_items(&devs, &om::Settings::default(), |_| None),
        om::When::Alert => {
            let mut d = devs.iter().filter(|d| !d.charging).min_by_key(|d| d.level).unwrap_or(&devs[0]).clone();
            d.charging = false;
            d.level = d.level.map(|l| l.min(d.low));
            let alert = if d.level.unwrap_or(0) <= om::RED_AT { om::Alert::Red } else { om::Alert::Orange };
            vec![om::alert_item(&d, alert, 4.0, d.low)]
        }
    }
}

fn screen_label(s: om::Screen) -> String {
    match s {
        om::Screen::WithGame => tr("With the game").into(),
        om::Screen::Main => tr("Main screen").into(),
        om::Screen::Number(n) => trf("Screen {}", &[&n]),
    }
}

fn checkbox(p: &mut P, x: f32, y: f32, on: bool, enabled: bool) {
    let pal = p.pal;
    let (x, y) = p.on_pixel(x, y);
    if on {
        // Ticked but off: greyed, so it doesn't look unticked.
        let (box_c, tick_c) = if enabled { (pal.accent, pal.on_accent) } else { (pal.track, pal.sub) };
        p.fill(x, y, 18.0, 18.0, 4.0, box_c, 1.0);
        p.icon(Icon::Check, x + 1.0, y + 1.0, 16.0, tick_c);
    } else {
        p.stroke(x, y, 18.0, 18.0, 4.0, 1.0, if enabled { pal.sub } else { pal.faint }, 1.0);
    }
}

/// A settings row's name, and maybe a line under it, centred in the row.
fn row_label(p: &mut P, x: f32, y: f32, w: f32, h: f32, title: &str, sub: Option<&str>) {
    let pal = p.pal;
    match sub {
        Some(s) => {
            p.text(title, x, y + h / 2.0 - 21.0, w, 22.0, 14.0, 400, pal.text, Align::Left);
            p.text(s, x, y + h / 2.0 + 1.0, w, 18.0, 12.5, 400, pal.sub, Align::Left);
        }
        None => {
            p.text(title, x, y, w, h, 14.0, 400, pal.text, Align::Left);
        }
    }
}

fn divider(p: &mut P, x: f32, y: f32, w: f32) {
    let c = p.pal.border;
    p.fill(x, y, w, 1.0, 0.0, c, 0.8);
}

/// A dropdown as wide as its label; returns its width.
fn dropdown_fit(p: &mut P, ui: &Ui, label: &str, right: f32, y: f32, hit: Hit) -> f32 {
    let w = p.measure(label, 14.0, 400) + 52.0;
    dropdown(p, ui, label, right - w, y, w, hit);
    w
}

/// Minimal or Detailed, as a picture of what it looks like in a game.
fn ov_style_tile(p: &mut P, ui: &Ui, v: &View, style: om::Style, x: f32, y: f32, w: f32, h: f32) {
    let pal = p.pal;
    let hit = Hit::OvStyle(style);
    let chosen = v.overlay.style == style;
    let hovered = ui.hover.as_ref() == Some(&hit);
    let strip = h - 54.0;
    p.fill(x, y, w, h, 8.0, if hovered { pal.control_hover } else { pal.field }, 1.0);
    p.gradient(x, y, w, strip, 8.0, DUSK.0, DUSK.1, false);
    let k = 0.52 * p.s;
    let alert = overlay_items(v, om::When::Alert);
    let (sx, sy) = (x + 4.0, y + 2.0);
    if let Some(f) = od::render(style, om::When::Alert, &alert, om::Corner::TopLeft, k, p.t) {
        p.overlay_in(&f, om::Corner::TopLeft, sx, sy, w - 8.0, strip - 4.0, 6.0);
    }
    if style == om::Style::Minimal {
        let always = overlay_items(v, om::When::Always);
        if let Some(f) = od::render(style, om::When::Always, &always, om::Corner::TopRight, k, p.t) {
            p.overlay_in(&f, om::Corner::TopRight, sx, sy, w - 8.0, strip - 4.0, 6.0);
        }
    }
    let (title, sub) = match style {
        om::Style::Minimal => (tr("Minimal"), tr("Icon and percentage")),
        om::Style::Detailed => (tr("Detailed"), tr("Name, percentage, time left")),
    };
    p.text(title, x + 12.0, y + strip + 8.0, w - 24.0, 20.0, 14.0, 600, pal.text, Align::Left);
    p.text(sub, x + 12.0, y + strip + 28.0, w - 24.0, 18.0, 12.5, 400, pal.sub, Align::Left);
    if chosen {
        p.stroke(x, y, w, h, 8.0, 2.0, pal.accent_ink, 1.0);
    } else {
        p.stroke(x, y, w, h, 8.0, 1.0, if hovered { pal.sub } else { pal.border }, 1.0);
    }
    p.hit(x, y, w, h, hit);
}

/// A small screen with a spot in each corner; the chosen one is filled.
fn corner_picker(p: &mut P, ui: &Ui, chosen: om::Corner, x: f32, y: f32, w: f32, h: f32) {
    let pal = p.pal;
    p.gradient(x, y, w, h, 6.0, DUSK.0, DUSK.1, true);
    p.stroke(x, y, w, h, 6.0, 1.0, pal.border, 1.0);
    let (pw, ph, m) = (24.0, 9.0, 8.0);
    for c in om::Corner::ALL {
        let hit = Hit::OvCorner(c);
        let px = if c.left() { x + m } else { x + w - m - pw };
        let py = if c.top() { y + m } else { y + h - m - ph };
        let col = if c == chosen {
            DARK.accent
        } else if ui.hover.as_ref() == Some(&hit) {
            rgbf([170, 170, 186])
        } else {
            rgbf([110, 110, 128])
        };
        p.fill(px, py, pw, ph, ph / 2.0, col, 1.0);
        let (qx, qy) = (if c.left() { x } else { x + w / 2.0 }, if c.top() { y } else { y + h / 2.0 });
        p.hit(qx, qy, w / 2.0, h / 2.0, hit);
    }
}

/// A device's level as a small ring around its icon, as in the overlay.
fn small_ring(p: &mut P, d: &Device, cx: f32, cy: f32, rad: f32) {
    let pal = p.pal;
    let c = tone_color(pal, d.tone());
    p.ring(cx, cy, rad, 2.4, pal.track, 1.0);
    if let (true, Some(l)) = (d.online, d.level) {
        p.arc(cx, cy, rad, 2.4, l as f32 / 100.0, c);
    }
    p.glyph(d.e.kind, cx, cy, rad * 1.05, if d.online { pal.text } else { pal.faint });
    if d.online && d.charging {
        let (bx, by) = (cx + rad * 0.72, cy + rad * 0.72);
        p.circle(bx, by, 5.5, pal.card, 1.0);
        p.circle(bx, by, 4.5, pal.charging, 1.0);
        p.bolt(bx - 2.1, by - 3.5, 7.0, pal.card);
    }
}

fn overlay_page(p: &mut P, v: &View, ui: &Ui, x0: f32, cw: f32) -> f32 {
    let pal = p.pal;
    let s = &v.overlay;
    let top = page_title(p, tr("In-game overlay"), Some(tr("Your batteries over the game, only while it fills the screen. Off until you turn it on.")), x0, cw);
    let two = cw >= 900.0;
    let lw = if two { (cw * 0.47).clamp(420.0, 520.0) } else { cw };
    let (rx, rw) = if two { (x0 + lw + 20.0, cw - lw - 20.0) } else { (x0, cw.min(720.0)) };

    // The screen: the made-up game with the overlay where it would be.
    let sh = (rw * 9.0 / 16.0).round();
    let sy = top;
    p.game(rx, sy, rw, sh, 10.0, true, s.corner == om::Corner::TopRight);
    p.stroke(rx, sy, rw, sh, 10.0, 1.0, pal.border, 1.0);
    let k = rw / OV_PREVIEW_W;
    let items = overlay_items(v, s.when);
    let mut placed = None;
    if let Some(f) = od::render(s.style, s.when, &items, s.corner, p.s * k * s.size.factor(), p.t) {
        placed = Some(p.overlay_in(&f, s.corner, rx, sy, rw, sh, om::MARGIN * k));
    }
    // Click a corner of the screen to move it there; hovering shows where.
    for c in om::Corner::ALL {
        let hit = Hit::OvCorner(c);
        if c != s.corner && ui.hover.as_ref() == Some(&hit) {
            if let Some((_, _, ow, oh)) = placed {
                let m = om::MARGIN * k;
                let gx = if c.left() { rx + m } else { rx + rw - m - ow };
                let gy = if c.top() { sy + m } else { sy + sh - m - oh };
                p.fill(gx, gy, ow, oh, 10.0, rgbf([255, 255, 255]), 0.08);
                p.dashed(gx, gy, ow, oh, 10.0, rgbf([255, 255, 255]), 0.85);
                p.text(tr("Move here"), gx, gy, ow, oh, 13.0, 600, rgbf([255, 255, 255]), Align::Center);
            }
        }
        if c != s.corner {
            let (qx, qy) = (if c.left() { rx } else { rx + rw / 2.0 }, if c.top() { sy } else { sy + sh / 2.0 });
            p.hit(qx, qy, rw / 2.0, sh / 2.0, hit);
        }
    }
    // Two lines and the button beside them; the button goes under them when
    // they wouldn't fit.
    let cap_y = sy + sh + 12.0;
    let bw = p.measure(tr("Try it on my screen"), 14.0, 400) + 36.0;
    let what = match s.when {
        om::When::Alert => tr("Example: an alert slides in for 10 seconds."),
        om::When::Always if v.shown().any(|d| on_overlay(v, d)) => tr("Your devices as they are now."),
        om::When::Always => tr("An example: no ticked device is on right now."),
    };
    let click = tr("Click a corner of the screen to move it.");
    let cap_w = p.measure(what, 12.5, 400).max(p.measure(click, 12.5, 400));
    let beside = cap_w <= rw - bw - 12.0;
    let (cap_tw, bx, by) = if beside { (rw - bw - 12.0, rx + rw - bw, cap_y) } else { (rw, rx, cap_y + 44.0) };
    button(p, ui, tr("Try it on my screen"), bx, by, bw, 34.0, Hit::OvTry, false);
    p.text(what, rx, cap_y - 2.0, cap_tw, 20.0, 12.5, 400, pal.sub, Align::Left);
    p.text(click, rx, cap_y + 17.0, cap_tw, 20.0, 12.5, 400, pal.faint, Align::Left);
    let right_y = by + 34.0 + GAP;

    // The choices.
    let (cx, mut y) = if two { (x0, top) } else { (x0, right_y) };
    let (ix, iw) = (cx + 20.0, lw - 40.0);
    let card_y = y;
    let gb = p.measure(tr("Skip a game\u{2026}"), 14.0, 400) + 36.0;
    let found = match s.games.len() {
        0 => tr("None found yet. A video isn't a game.").to_string(),
        1 => tr("1 found by itself. A video isn't a game.").to_string(),
        n => trf("{} found by themselves. A video isn't a game.", &[&n]),
    };
    let found_lines = p.wrap(&found, 12.5, 400, iw - gb - 12.0);
    let games_h = 64.0 + (found_lines.len().max(1) - 1) as f32 * 18.0;
    let rows_h = 8.0 + 52.0 + 196.0 + 56.0 + 96.0 + 64.0 + 56.0 + 56.0 + games_h + 64.0 + 56.0;
    let note = tr("Works in borderless and windowed games. Some games in true full screen hide it.");
    let note_lines = p.wrap(note, 12.5, 400, iw).len() as f32;
    let card_h = rows_h + 14.0 + note_lines * 18.0 + 18.0;
    p.card(cx, card_y, lw, card_h);
    y += 8.0;
    switch_row(p, ui, ix, y + 14.0, iw, tr("Show batteries in games"), None, s.on, Hit::Overlay);
    y += 52.0;

    divider(p, ix, y, iw);
    p.text(tr("Style"), ix, y + 12.0, iw, 22.0, 14.0, 400, pal.text, Align::Left);
    let tw = (iw - 12.0) / 2.0;
    ov_style_tile(p, ui, v, om::Style::Minimal, ix, y + 44.0, tw, 136.0);
    ov_style_tile(p, ui, v, om::Style::Detailed, ix + tw + 12.0, y + 44.0, tw, 136.0);
    y += 196.0;

    divider(p, ix, y, iw);
    row_label(p, ix, y, 80.0, 56.0, tr("When"), None);
    segmented(
        p,
        ui,
        ix + iw,
        y + 11.0,
        &[
            (tr("Only when low, for 10 s"), Hit::OvWhen(om::When::Alert), s.when == om::When::Alert),
            (tr("Always on screen"), Hit::OvWhen(om::When::Always), s.when == om::When::Always),
        ],
    );
    y += 56.0;

    divider(p, ix, y, iw);
    row_label(p, ix, y, iw - 150.0, 96.0, tr("Corner"), Some(tr("Pick the one your game leaves free.")));
    corner_picker(p, ui, s.corner, ix + iw - 128.0, y + 12.0, 128.0, 72.0);
    y += 96.0;

    divider(p, ix, y, iw);
    let dw = p.measure(&screen_label(s.screen), 14.0, 400) + 52.0;
    row_label(p, ix, y, iw - dw - 12.0, 64.0, tr("Screen"), Some(tr("Follows the game to any screen.")));
    dropdown_fit(p, ui, &screen_label(s.screen), ix + iw, y + 15.0, Hit::OvScreen);
    y += 64.0;

    divider(p, ix, y, iw);
    row_label(p, ix, y, 80.0, 56.0, tr("Size"), None);
    let sizes: Vec<(&str, Hit, bool)> = om::Size::ALL.iter().map(|&z| (z.label(), Hit::OvSize(z), s.size == z)).collect();
    segmented(p, ui, ix + iw, y + 11.0, &sizes);
    y += 56.0;

    divider(p, ix, y, iw);
    row_label(p, ix, y, 80.0, 56.0, tr("Levels"), None);
    let red = trf("Red at {}", &[&pct(om::RED_AT)]);
    let orange = trf("Orange at {}", &[&pct(v.defaults.warn)]);
    let red_w = p.measure(&red, 14.0, 600);
    let orange_w = p.measure(&orange, 14.0, 600);
    let mut lx = ix + iw - red_w;
    p.text(&red, lx, y, red_w + 2.0, 56.0, 14.0, 600, pal.critical, Align::Left);
    p.circle(lx - 10.0, y + 28.0, 4.5, pal.critical, 1.0);
    lx -= 28.0 + orange_w;
    p.text(&orange, lx, y, orange_w + 2.0, 56.0, 14.0, 600, pal.low, Align::Left);
    p.circle(lx - 10.0, y + 28.0, 4.5, pal.low, 1.0);
    y += 56.0;

    divider(p, ix, y, iw);
    if found_lines.len() > 1 {
        p.text(tr("Games"), ix, y + 11.0, iw - gb - 12.0, 22.0, 14.0, 400, pal.text, Align::Left);
        for (i, line) in found_lines.iter().enumerate() {
            p.text(line, ix, y + 33.0 + i as f32 * 18.0, iw - gb - 12.0, 18.0, 12.5, 400, pal.sub, Align::Left);
        }
    } else {
        row_label(p, ix, y, iw - gb - 12.0, 64.0, tr("Games"), Some(&found));
    }
    button(p, ui, tr("Skip a game\u{2026}"), ix + iw - gb, y + (games_h - 34.0) / 2.0, gb, 34.0, Hit::OvGames, false);
    y += games_h;

    divider(p, ix, y, iw);
    switch_row(p, ui, ix, y + 11.0, iw, tr("Hide from streams and recordings"), Some(tr("You see it; your viewers don't.")), s.hide_from_capture, Hit::OvHide);
    y += 64.0;

    divider(p, ix, y, iw);
    switch_row(p, ui, ix, y + 16.0, iw, tr("Sound with the red alert"), None, s.sound, Hit::OvSound);
    y += 56.0;

    divider(p, ix, y, iw);
    p.para(note, ix, y + 14.0, iw, 12.5, 400, pal.sub, 18.0);
    let left_end = card_y + card_h;

    // Devices, under the screen (or under the choices).
    let (dx, mut dy, dw) = if two { (rx, right_y, rw) } else { (x0, left_end + GAP, cw) };
    let devs: Vec<&Device> = v.shown().collect();
    let foot = tr("A device that connects for the first time starts ticked.");
    let dh = 74.0 + devs.len() as f32 * 56.0 + 50.0;
    p.card(dx, dy, dw, dh);
    let (gx, gw) = (dx + 20.0, dw - 40.0);
    p.title(tr("Devices"), gx, dy + 16.0, gw);
    p.text_fit(tr("Shown in games. Untick the ones you don't need."), gx, dy + 40.0, gw, 18.0, 12.5, 400, pal.sub);
    dy += 70.0;
    for d in &devs {
        divider(p, gx, dy, gw);
        let ticked = s.ticked(&d.key);
        let hit = Hit::OvDevice(d.key.clone());
        if ui.hover.as_ref() == Some(&hit) {
            p.fill(gx - 8.0, dy + 3.0, gw + 16.0, 50.0, 4.0, pal.card_hover, 1.0);
        }
        checkbox(p, gx, dy + 19.0, ticked, d.online);
        small_ring(p, d, gx + 50.0, dy + 28.0, 14.0);
        let (name_c, sub_c) = if d.online { (pal.text, pal.sub) } else { (pal.faint, pal.faint) };
        let status = match (d.online, d.charging) {
            (false, _) => tr("Not connected"),
            (true, true) => tr("Connected \u{b7} charging"),
            (true, false) => tr("Connected"),
        };
        p.text(&d.e.name, gx + 76.0, dy + 9.0, gw - 140.0, 20.0, 14.0, 400, name_c, Align::Left);
        p.text(status, gx + 76.0, dy + 29.0, gw - 140.0, 18.0, 12.5, 400, sub_c, Align::Left);
        let pct = if d.online { d.pct() } else { "\u{2013}".to_string() };
        let pc = if d.online { tone_color(pal, d.tone()) } else { pal.faint };
        p.text(&pct, gx + gw - 60.0, dy, 60.0, 56.0, 14.0, 600, pc, Align::Right);
        p.hit(gx - 8.0, dy + 3.0, gw + 16.0, 50.0, hit);
        dy += 56.0;
    }
    divider(p, gx, dy, gw);
    p.text(foot, gx, dy + 14.0, gw, 18.0, 12.5, 400, pal.sub, Align::Left);
    let right_end = dy + 50.0;
    left_end.max(right_end) + PAD
}

fn style_tile(p: &mut P, ui: &Ui, v: &View, style: TrayStyle, x: f32, y: f32, w: f32, h: f32) {
    let pal = p.pal;
    let hit = Hit::TrayStyle(style);
    let selected = v.look.tray == style;
    let hovered = ui.hover.as_ref() == Some(&hit);
    p.fill(x, y, w, h, 8.0, if hovered { pal.card_hover } else { pal.control }, 1.0);
    if selected {
        p.fill(x, y, w, h, 8.0, pal.accent, 0.1);
        p.stroke(x + 0.5, y + 0.5, w - 1.0, h - 1.0, 8.0, 2.0, pal.accent_ink, 1.0);
    } else {
        p.stroke(x, y, w, h, 8.0, 1.0, pal.border, 1.0);
    }
    // A bit of taskbar with three devices: headset 80, mouse 18 (low), controller 61 (charging).
    let (bx, by, bw, bh) = (x + 12.0, y + 12.0, w - 24.0, 44.0);
    p.fill(bx, by, bw, bh, 4.0, pal.taskbar, 1.0);
    let light = pal.taskbar[0] > 0.5;
    let size = (20.0 * p.s).round() as usize;
    let own = v.look.colours == Colours::Device;
    let devs: Vec<(Kind, u8, bool, usize)> = match style {
        TrayStyle::One => vec![(Kind::Mouse, 18, false, 2)],
        _ => vec![(Kind::Headset, 80, false, 0), (Kind::Mouse, 18, false, 2), (Kind::Controller, 61, true, 4)],
    };
    let step = 32.0;
    let mut ix = bx + (bw - step * devs.len() as f32 + (step - 20.0)) / 2.0;
    for (kind, level, charging, ci) in devs {
        let own = own.then(|| icon::device_rgb(ci, light));
        let color = icon::color_with(Some(level), charging, 20, light, own);
        let device = icon::device_color(color, charging, light, own);
        let isz = v.look.icon_size;
        let spec = icon::Spec { style, kind, text: level.to_string(), level: Some(level), sides: None, color, device, charging, light, more: 2, icon_size: isz };
        let px = match style {
            TrayStyle::Ring => icon::ring(size, &spec),
            TrayStyle::Bar => icon::bar(size, &spec),
            TrayStyle::Number => {
                let (_, dh) = icon::layout_for(size, isz);
                let d = p.digits(&spec.text, dh, size);
                icon::compose(size, kind, &d, color, isz)
            }
            TrayStyle::One => {
                let (gh, dh) = icon::layout_for(size, isz);
                let d = p.digits(&spec.text, dh, size);
                let plus = p.digits("+2", (gh * 3 / 5).max(4), size / 2);
                icon::compose_one(size, kind, &d, &plus, color, isz)
            }
        };
        p.rgba(&px, size, ix, by + 12.0);
        ix += step;
    }
    p.text(style.title(), x + 14.0, y + 66.0, w - 28.0, 22.0, 14.0, 600, pal.text, Align::Left);
    let lines = p.wrap(style.about(), 12.5, 400, w - 28.0);
    for (i, l) in lines.iter().enumerate() {
        p.text(l, x + 14.0, y + 92.0 + i as f32 * 17.0, w - 28.0, 17.0, 12.5, 400, pal.sub, Align::Left);
    }
    p.hit(x, y, w, h, hit);
}

fn look_page(p: &mut P, v: &View, ui: &Ui, x0: f32, cw: f32) -> f32 {
    let mut y = page_title(p, tr("Make it yours"), None, x0, cw);
    let (ix, iw) = (x0 + 20.0, cw - 40.0);

    // Taskbar icons: four looks, then the colours.
    let cols = if iw >= 760.0 { 4 } else { 2 };
    let tw = (iw - 12.0 * (cols - 1) as f32) / cols as f32;
    let about_lines = TRAY_STYLES.iter().map(|s| p.wrap(s.about(), 12.5, 400, tw - 28.0).len()).max().unwrap_or(2);
    let th = 136.0f32.max(92.0 + about_lines as f32 * 17.0 + 10.0);
    let rows = 4usize.div_ceil(cols);
    let sizes: Vec<(&str, Hit, bool)> = ICON_SIZES.iter().map(|&z| (z.label(), Hit::IconSize(z), v.look.icon_size == z)).collect();
    let c = v.look.colours;
    let colours = [
        (tr("Battery colours"), Hit::Colours(Colours::Battery), c == Colours::Battery),
        (tr("Each device's own colour"), Hit::Colours(Colours::Device), c == Colours::Device),
    ];
    let extra = choices_extra(p, tr("Icon size"), iw, &sizes) + choices_extra(p, tr("Colours"), iw, &colours);
    let h = 56.0 + rows as f32 * (th + 12.0) + 52.0 + 44.0 + extra;
    p.card(x0, y, cw, h);
    p.title(tr("Taskbar icons"), ix, y + 18.0, iw);
    for (i, style) in TRAY_STYLES.iter().enumerate() {
        let (tx, ty) = (ix + (i % cols) as f32 * (tw + 12.0), y + 54.0 + (i / cols) as f32 * (th + 12.0));
        style_tile(p, ui, v, *style, tx, ty, tw, th);
    }
    let sy = y + 54.0 + rows as f32 * (th + 12.0) + 4.0;
    let cy = sy + labeled_choices(p, ui, tr("Icon size"), ix, sy, iw, &sizes) + 10.0;
    labeled_choices(p, ui, tr("Colours"), ix, cy, iw, &colours);
    y += h + GAP;

    // Theme and panel.
    let t = v.look.theme;
    let themes = [
        (tr("Same as Windows"), Hit::Theme(Theme::System), t == Theme::System),
        (tr("Light"), Hit::Theme(Theme::Light), t == Theme::Light),
        (tr("Dark"), Hit::Theme(Theme::Dark), t == Theme::Dark),
    ];
    let ps = v.look.panel;
    let panels =
        [(tr("Compact"), Hit::Panel(PanelStyle::Compact), ps == PanelStyle::Compact), (tr("Detailed"), Hit::Panel(PanelStyle::Detailed), ps == PanelStyle::Detailed)];
    let h = 150.0 + choices_extra(p, tr("Theme"), iw, &themes) + choices_extra(p, tr("Panel"), iw, &panels);
    p.card(x0, y, cw, h);
    p.title(tr("Look"), ix, y + 18.0, iw);
    let py = y + 58.0 + labeled_choices(p, ui, tr("Theme"), ix, y + 58.0, iw, &themes) + 10.0;
    labeled_choices(p, ui, tr("Panel"), ix, py, iw, &panels);
    y + h + PAD
}

fn updates_card(p: &mut P, v: &View, ui: &Ui, x: f32, y: f32, w: f32) -> f32 {
    let pal = p.pal;
    let (ix, iw) = (x + 20.0, w - 40.0);
    if crate::store::packaged() {
        // Nothing to choose: the Store does it.
        let line = p.wrap(tr("The Microsoft Store keeps Voltray up to date."), 14.0, 400, iw);
        let end = y + 52.0 + line.len() as f32 * 22.0;
        let h = end - y + 46.0;
        p.card(x, y, w, h);
        p.title(tr("Updates"), ix, y + 18.0, iw);
        for (i, l) in line.iter().enumerate() {
            p.text(l, ix, y + 52.0 + i as f32 * 22.0, iw, 24.0, 14.0, 400, pal.text, Align::Left);
        }
        p.text(&trf("You're on {}", &[&env!("CARGO_PKG_VERSION")]), ix, end + 6.0, iw, 20.0, 12.5, 400, pal.faint, Align::Left);
        return h;
    }
    let status = v.update.banner();
    let status_lines = status.as_ref().map(|(t, _)| p.wrap(t, 13.0, 400, iw - 140.0)).unwrap_or_default();
    let status_h = if status.is_some() { (status_lines.len() as f32 * 19.0).max(34.0) + 14.0 } else { 0.0 };
    let line = if v.look.updates.on() { tr("Nothing is sent. Only asks GitHub for new versions.") } else { tr("Offline: nothing is sent") };
    let line_lines = p.wrap(line, 14.0, 400, iw - 26.0);
    let modes: Vec<(&str, Hit, bool)> = crate::look::UPDATES.iter().map(|&u| (u.label(), Hit::Updates(u), v.look.updates == u)).collect();
    let seg_w = segmented_w(p, &modes);
    // The choices beside the text when there's room for both, else under it.
    let stacked = iw - seg_w - 24.0 < 220.0;
    let text_w = if stacked { iw } else { iw - seg_w - 24.0 };
    let about = p.wrap(v.look.updates.about(), 12.5, 400, text_w);
    let text_h = 26.0 + about.len() as f32 * 18.0;
    let block_h = if stacked { text_h + 46.0 } else { text_h.max(62.0) };
    let ry = y + 92.0 + (line_lines.len().max(1) - 1) as f32 * 22.0;
    let h = ry - y + block_h + 42.0 + status_h;
    p.card(x, y, w, h);
    p.title(tr("Updates"), ix, y + 18.0, iw);
    p.icon(Icon::Shield, ix, y + 56.0, 16.0, pal.charging);
    for (i, l) in line_lines.iter().enumerate() {
        p.text(l, ix + 26.0, y + 52.0 + i as f32 * 22.0, iw - 26.0, 24.0, 14.0, 400, pal.text, Align::Left);
    }

    p.fill(ix, ry - 6.0, iw, 1.0, 0.0, pal.grid, 1.0);
    if stacked {
        segmented(p, ui, ix + seg_w.min(iw), ry + text_h + 4.0, &modes);
    } else {
        segmented(p, ui, ix + iw, ry + 6.0, &modes);
    }
    p.text(tr("Updates"), ix, ry + 4.0, text_w, 22.0, 14.0, 400, pal.text, Align::Left);
    for (i, l) in about.iter().enumerate() {
        p.text(l, ix, ry + 26.0 + i as f32 * 18.0, text_w, 18.0, 12.5, 400, pal.sub, Align::Left);
    }
    let mut yy = ry + block_h + 6.0;
    p.text(&trf("You're on {}", &[&env!("CARGO_PKG_VERSION")]), ix, yy, iw, 20.0, 12.5, 400, pal.faint, Align::Left);
    yy += 30.0;
    if let Some((_, action)) = &status {
        let th = status_h - 14.0;
        for (i, l) in status_lines.iter().enumerate() {
            p.text(l, ix, yy + (th - status_lines.len() as f32 * 19.0) / 2.0 + i as f32 * 19.0, iw - 140.0, 19.0, 13.0, 400, pal.text, Align::Left);
        }
        if let Some(a) = action {
            let bw = p.measure(a, 14.0, 600) + 36.0;
            button(p, ui, a, ix + iw - bw, yy + (th - 34.0) / 2.0, bw, 34.0, Hit::UpdateNow, true);
        }
    }
    h
}

fn settings_page(p: &mut P, v: &View, ui: &Ui, x0: f32, cw: f32) -> f32 {
    let pal = p.pal;
    let mut y = page_title(p, tr("Settings"), None, x0, cw);
    let w = cw.min(760.0);
    let (ix, iw) = (x0 + 20.0, w - 40.0);

    let off_sub = tr("Their icons leave the taskbar and come back when they wake up.");
    let off_h = switch_h(p, iw, Some(off_sub)) + 28.0;
    p.card(x0, y, w, 160.0 + off_h);
    p.title(tr("Start and language"), ix, y + 18.0, iw);
    switch_row(p, ui, ix, y + 58.0, iw, tr("Start with Windows"), None, v.autostart, Hit::Autostart);
    p.fill(ix, y + 98.0, iw, 1.0, 0.0, pal.grid, 1.0);
    switch_row(p, ui, ix, y + 112.0, iw, tr("Hide devices that are off"), Some(off_sub), v.hide_offline, Hit::HideOff);
    p.fill(ix, y + 98.0 + off_h, iw, 1.0, 0.0, pal.grid, 1.0);
    y += off_h;
    p.text(tr("Language"), ix, y + 110.0, iw - 280.0, 34.0, 14.0, 400, pal.text, Align::Left);
    dropdown_fit(p, ui, &v.look.language.label(), ix + iw, y + 110.0, Hit::Language);
    y += 160.0 + GAP;

    y += updates_card(p, v, ui, x0, y, w) + GAP;

    let about = p.wrap(tr("Something not showing right? Voltray can look into it without sending anything."), 13.0, 400, iw);
    let buttons = [
        (tr("Fix a problem\u{2026}"), Hit::Go(Page::Fix)),
        (not_recognised(), Hit::Go(Page::Ask)),
        (tr("Diagnostics report\u{2026}"), Hit::Report),
        (tr("Report a problem on GitHub"), Hit::Issues),
    ];
    let by = y + 50.0 + about.len() as f32 * 19.0 + 17.0;
    let h = by - y + button_flow_h(p, &buttons, iw) + 20.0;
    p.card(x0, y, w, h);
    p.title(tr("Help"), ix, y + 18.0, iw);
    for (i, l) in about.iter().enumerate() {
        p.text(l, ix, y + 50.0 + i as f32 * 19.0, iw, 20.0, 13.0, 400, pal.sub, Align::Left);
    }
    button_flow(p, ui, &buttons, ix, by, iw);
    y += h + GAP;
    p.text(&format!("Voltray {}", env!("CARGO_PKG_VERSION")), x0, y, w, 20.0, 12.5, 400, pal.faint, Align::Left);
    y + 20.0 + PAD
}

/// One thing on "Fix a problem": a picture, what and why, its button.
struct FixRow<'a> {
    kind: Option<Kind>,
    icon: Icon,
    title: &'a str,
    body: &'a str,
    button: &'a str,
    hit: Hit,
}

/// Rows of `FixRow` in a card under a title. Returns the card's height.
fn fix_card(p: &mut P, ui: &Ui, title: Option<&str>, rows: &[FixRow], x: f32, y: f32, w: f32) -> f32 {
    let pal = p.pal;
    let (ix, iw) = (x + 20.0, w - 40.0);
    let widest = rows.iter().map(|r| p.measure(r.button, 14.0, 400) + 36.0).fold(0.0, f32::max);
    // The buttons beside the text when there's room for both, else under it.
    let beside = iw - 52.0 - widest - 24.0 >= 260.0;
    let text_w = if beside { iw - 52.0 - widest - 24.0 } else { iw - 52.0 };
    let top = if title.is_some() { 52.0 } else { 8.0 };
    let texts: Vec<(Vec<String>, Vec<String>, f32)> = rows
        .iter()
        .map(|r| {
            let (t, b) = (p.wrap(r.title, 14.0, 600, text_w), p.wrap(r.body, 12.5, 400, text_w));
            let h = t.len() as f32 * 20.0 + 2.0 + b.len() as f32 * 18.0;
            (t, b, if beside { h.max(36.0) } else { h + 44.0 })
        })
        .collect();
    let h = top + texts.iter().map(|t| t.2 + 28.0).sum::<f32>() + 6.0;
    p.card(x, y, w, h);
    if let Some(t) = title {
        p.title(t, ix, y + 18.0, iw);
    }
    let mut ry = y + top;
    for (i, (r, (t, b, rh))) in rows.iter().zip(&texts).enumerate() {
        if i > 0 {
            divider(p, ix, ry, iw);
        }
        let mid = if beside { ry + 14.0 + rh / 2.0 } else { ry + 14.0 + 18.0 };
        p.circle(ix + 18.0, mid, 18.0, pal.control, 1.0);
        match r.kind {
            Some(k) => p.glyph(k, ix + 18.0, mid, 18.0, pal.text),
            None => p.icon(r.icon, ix + 10.0, mid - 8.0, 16.0, pal.text),
        }
        let text_h = t.len() as f32 * 20.0 + 2.0 + b.len() as f32 * 18.0;
        let mut ty = if beside { mid - text_h / 2.0 } else { ry + 14.0 };
        for l in t {
            p.text(l, ix + 52.0, ty, text_w, 20.0, 14.0, 600, pal.text, Align::Left);
            ty += 20.0;
        }
        ty += 2.0;
        for l in b {
            p.text(l, ix + 52.0, ty, text_w, 18.0, 12.5, 400, pal.sub, Align::Left);
            ty += 18.0;
        }
        if beside {
            button(p, ui, r.button, ix + iw - widest, mid - 17.0, widest, 34.0, r.hit.clone(), false);
        } else {
            button_fit(p, ui, r.button, ix + 52.0, ty + 10.0, 34.0, r.hit.clone(), false);
        }
        ry += rh + 28.0;
    }
    h
}

/// "Fix a problem": what the check found, one button each, then what helps
/// when nothing here did.
fn fix_page(p: &mut P, v: &View, ui: &Ui, x0: f32, cw: f32) -> f32 {
    let pal = p.pal;
    let f = &v.fix;
    link(p, ui, tr("\u{2039}  Settings"), x0, 18.0, Hit::Go(Page::Settings));
    p.text(tr("Fix a problem"), x0, 42.0, cw, 40.0, 28.0, 600, pal.text, Align::Left);
    let mut y = 84.0;
    y += p.para(tr("Voltray checks this PC. Nothing is sent."), x0, y, cw, 13.0, 400, pal.sub, 18.0) + 18.0;
    let w = cw.min(860.0);
    let (ix, iw) = (x0 + 20.0, w - 40.0);

    // How it looks overall, and "Check again".
    let again = if f.checking { tr("Checking\u{2026}") } else { tr("Check again") };
    let bw = p.measure(tr("Check again"), 14.0, 400).max(p.measure(tr("Checking\u{2026}"), 14.0, 400)) + 36.0;
    let tw = iw - 52.0 - bw - 16.0;
    let sub = match f.answering.len() {
        _ if f.first => tr("This takes a few seconds.").to_string(),
        0 => tr("No device answers right now.").to_string(),
        _ => trf("Working: {}", &[&f.answering.join(", ")]),
    };
    let lines = p.wrap(&sub, 12.5, 400, tw);
    let h = (46.0 + lines.len() as f32 * 18.0 + 18.0).max(78.0);
    p.card(x0, y, w, h);
    let mid = y + h / 2.0;
    let (c, ic) = if f.first {
        (pal.sub, Icon::Refresh)
    } else if f.rows.is_empty() {
        (pal.charging, Icon::Check)
    } else {
        (pal.low, Icon::Bulb)
    };
    p.circle(ix + 18.0, mid, 18.0, c, 0.16);
    p.icon(ic, ix + 10.0, mid - 8.0, 16.0, c);
    let ty = mid - (22.0 + lines.len() as f32 * 18.0) / 2.0;
    p.text_fit(&fix::headline(f), ix + 52.0, ty, tw, 22.0, 15.0, 600, pal.text);
    for (i, l) in lines.iter().enumerate() {
        p.text(l, ix + 52.0, ty + 22.0 + i as f32 * 18.0, tw, 18.0, 12.5, 400, pal.sub, Align::Left);
    }
    button(p, ui, again, ix + iw - bw, mid - 17.0, bw, 34.0, Hit::Fix(Fix::Check(String::new())), false);
    y += h + GAP;

    let rows: Vec<FixRow> = f
        .rows
        .iter()
        .map(|r| FixRow {
            kind: (r.kind != Kind::Other).then_some(r.kind),
            icon: if matches!(r.fix, Fix::ShowOff) { Icon::Screen } else { Icon::Bulb },
            title: &r.title,
            body: &r.body,
            button: r.button,
            hit: Hit::Fix(r.fix.clone()),
        })
        .collect();
    if !rows.is_empty() {
        y += fix_card(p, ui, None, &rows, x0, y, w) + GAP;
    }

    let help = |icon, title, body, button, hit| FixRow { kind: None, icon, title, body, button, hit };
    let rows = [
        help(
            Icon::Screen,
            tr("An icon is missing from the taskbar"),
            tr("It may be under the ^ arrow. In Windows' settings, turn it on under Other system tray icons."),
            tr("Taskbar settings"),
            Hit::Fix(Fix::Taskbar),
        ),
        help(
            Icon::Plus,
            tr("My device isn't recognised"),
            tr("Ask for it to be added, for you and everyone who has one."),
            tr("Ask for support"),
            Hit::Go(Page::Ask),
        ),
        help(
            Icon::Shield,
            tr("Diagnostics report"),
            tr("Everything Voltray sees, in Notepad. Your name, your PC's name and folders are taken out."),
            tr("Open the report"),
            Hit::Report,
        ),
        help(Icon::Out, tr("Something else"), tr("Tell the project on GitHub. Needs a free account."), tr("Open GitHub"), Hit::Issues),
    ];
    y += fix_card(p, ui, Some(tr("Still stuck?")), &rows, x0, y, w);
    y + PAD
}

// ------------------------------------------------------------------ the click panel

/// Something on the panel that reacts to the mouse.
#[derive(Clone, Debug, PartialEq)]
pub enum PanelHit {
    Row(String),
    Open,
    Settings,
}

pub struct PanelOut {
    pub picture: Picture,
    pub hits: Vec<(Rect, PanelHit)>,
    pub nodes: Vec<Node<PanelHit>>,
}

pub const PANEL_W: f32 = 384.0;

/// The panel above the taskbar: the devices, one tip, the main window and
/// settings. `updated` is "Updated just now". Its height follows what it shows.
/// `focus`: the one the keyboard is on.
pub fn panel(v: &View, hover: Option<&PanelHit>, focus: Option<&PanelHit>, updated: &str, s: f32, dark: bool, t: &mut dyn Text) -> PanelOut {
    let pal = pal(dark);
    let compact = v.look.panel == PanelStyle::Compact;
    let devices: Vec<&Device> = v.shown().collect();
    // Earbuds with a level each have their names over the bars.
    let row = |d: &Device| match compact {
        true => 52.0,
        false if d.gauges().is_empty() => 76.0,
        false => 96.0,
    };
    let tip = hm::tip(v);
    // Measure the tip to size the panel.
    let tip_lines = {
        let mut probe = Picture::new(1, 1);
        let mut p = P::new(&mut probe, s, pal, &mut *t);
        tip.as_ref().map(|tp| p.wrap(&tp.short, 13.0, 400, PANEL_W - 16.0 - 60.0)).unwrap_or_default()
    };
    let tip_h = if tip_lines.is_empty() { 0.0 } else { tip_lines.len() as f32 * 19.0 + 22.0 + 10.0 };
    let rows_h = if devices.is_empty() { 64.0 } else { devices.iter().map(|d| row(d)).sum() };
    let h = 52.0 + tip_h + rows_h + 14.0 + 60.0;
    let (pw, ph) = ((PANEL_W * s).round() as usize, (h * s).round() as usize);
    let mut pic = Picture::new(pw, ph);
    let bg = if dark { hex(0x2b2b2b) } else { hex(0xf9f9f9) };
    let b = [(bg[2] * 255.0) as u8, (bg[1] * 255.0) as u8, (bg[0] * 255.0) as u8, 255];
    for px in pic.bgra.chunks_exact_mut(4) {
        px.copy_from_slice(&b);
    }
    let mut p = P::new(&mut pic, s, pal, t);
    p.focus = focus.map(|f| match f {
        PanelHit::Row(k) => Hit::More(k.clone()),
        PanelHit::Open => Hit::Go(Page::List),
        PanelHit::Settings => Hit::Go(Page::Settings),
    });
    let (x, w) = (8.0, PANEL_W - 16.0);

    // Header.
    p.logo(20.0, 18.0, 18.0);
    p.text("Voltray", 46.0, 12.0, 200.0, 30.0, 14.0, 600, pal.text, Align::Left);
    p.text(updated, PANEL_W - 220.0, 12.0, 200.0, 30.0, 12.5, 400, pal.sub, Align::Right);
    let mut y = 52.0;

    if let Some(_tp) = &tip {
        let th = tip_h - 10.0;
        p.fill(x + 6.0, y, w - 12.0, th, 6.0, pal.low, if dark { 0.13 } else { 0.1 });
        p.stroke(x + 6.0, y, w - 12.0, th, 6.0, 1.0, pal.low, 0.45);
        p.icon(Icon::Bulb, x + 18.0, y + 12.0, 15.0, pal.low);
        for (i, l) in tip_lines.iter().enumerate() {
            p.text(l, x + 44.0, y + 11.0 + i as f32 * 19.0, w - 60.0, 19.0, 13.0, 400, pal.text, Align::Left);
        }
        y += tip_h;
    }

    if devices.is_empty() {
        p.text(tr("No device found yet. Turn one on, or open Voltray to add one."), x + 14.0, y, w - 28.0, 64.0, 13.0, 400, pal.sub, Align::Left);
    }
    for d in &devices {
        let row_h = row(d);
        let hit = PanelHit::Row(d.key.clone());
        if hover == Some(&hit) {
            p.fill(x, y + 2.0, w, row_h - 4.0, 6.0, if dark { hex(0x383838) } else { hex(0xeeeeee) }, 1.0);
        }
        let tone = d.tone();
        let col = device_color(pal, d);
        let ink = if tone == Tone::Off { pal.off } else { col };
        let tile = if compact { 32.0 } else { 40.0 };
        let ty = y + (row_h.min(76.0) - tile) / 2.0;
        p.fill(x + 14.0, ty, tile, tile, 8.0, ink, 0.2);
        p.glyph(d.e.kind, x + 14.0 + tile / 2.0, ty + tile / 2.0, if compact { 16.0 } else { 19.0 }, ink);
        let tx = x + 14.0 + tile + 14.0;
        let pct_col = tone_color(pal, tone);
        let pw = p.measure(&d.pct(), if compact { 16.0 } else { 20.0 }, 600);
        let right = x + w - 14.0;
        let name_w = right - pw - 30.0 - tx;
        if compact {
            p.text(&d.e.name, tx, y, name_w, row_h, 14.0, 600, pal.text, Align::Left);
            p.text(&d.pct(), right - pw - 4.0, y, pw + 4.0, row_h, 16.0, 600, pct_col, Align::Right);
            if tone == Tone::Charging {
                p.bolt(right - pw - 17.0, y + row_h / 2.0 - 7.0, 13.0, pal.charging);
            }
        } else {
            p.text(&d.e.name, tx, y + 13.0, name_w, 22.0, 14.5, 600, pal.text, Align::Left);
            p.text(&panel_sub(v, d), tx, y + 34.0, right - tx, 18.0, 12.5, 400, pal.sub, Align::Left);
            p.text(&d.pct(), right - pw - 4.0, y + 8.0, pw + 4.0, 30.0, 20.0, 600, pct_col, Align::Right);
            if tone == Tone::Charging {
                p.bolt(right - pw - 18.5, y + 15.0, 15.0, pal.charging);
            }
            let bar = |p: &mut P, bx: f32, by: f32, bw: f32, level: Option<u8>, c: Rgb| {
                p.fill(bx, by, bw, 4.0, 2.0, pal.track, 1.0);
                if let Some(l) = level.filter(|&l| l > 0) {
                    p.fill(bx, by, (bw * l as f32 / 100.0).max(4.0), 4.0, 2.0, c, 1.0);
                }
            };
            let gauges = d.gauges();
            if gauges.is_empty() {
                bar(&mut p, tx, y + 58.0, right - tx, d.level, pct_col);
            }
            // Left, right and, when it's known, the case.
            let gw = (right - tx - 14.0 * gauges.len().saturating_sub(1) as f32) / gauges.len().max(1) as f32;
            for (i, g) in gauges.iter().enumerate() {
                let gx = tx + i as f32 * (gw + 14.0);
                let c = tone_color(pal, g.tone);
                let value = g.level.map_or_else(|| tr("away").to_string(), crate::i18n::pct);
                p.text(g.label, gx, y + 56.0, gw, 18.0, 12.5, 400, pal.sub, Align::Left);
                p.text(&value, gx, y + 56.0, gw, 18.0, 12.5, 600, c, Align::Right);
                bar(&mut p, gx, y + 78.0, gw, g.level, c);
            }
        }
        p.hit(x, y + 2.0, w, row_h - 4.0, Hit::More(d.key.clone()));
        y += row_h;
    }
    y += 6.0;
    p.fill(x, y, w, 1.0, 0.0, pal.border, 1.0);
    y += 12.0;
    let ow = (w - 12.0 - 8.0) * 0.62;
    let (ox, sw) = (x + 6.0, w - 12.0 - 8.0 - ow);
    let open_hovered = hover == Some(&PanelHit::Open);
    p.fill(ox, y, ow, 38.0, 5.0, if open_hovered { pal.accent_hover } else { pal.accent }, 1.0);
    p.text(tr("Open Voltray"), ox, y, ow, 38.0, 14.0, 600, pal.on_accent, Align::Center);
    p.hit(ox, y, ow, 38.0, Hit::Go(Page::List));
    let sx = ox + ow + 8.0;
    let set_hovered = hover == Some(&PanelHit::Settings);
    p.fill(sx, y, sw, 38.0, 5.0, if set_hovered { pal.control_hover } else { pal.control }, 1.0);
    p.stroke(sx, y, sw, 38.0, 5.0, 1.0, pal.border, 1.0);
    p.text(tr("Settings"), sx, y, sw, 38.0, 14.0, 400, pal.text, Align::Center);
    p.hit(sx, y, sw, 38.0, Hit::Go(Page::Settings));
    let hits = std::mem::take(&mut p.hits).into_iter().filter_map(|(r, h)| panel_hit(h).map(|ph| (r, ph))).collect();
    p.focus_ring();
    let nodes = panel_nodes(std::mem::take(&mut p.said), v);
    PanelOut { picture: pic, hits, nodes }
}

/// The panel for the keyboard and screen readers. A row says its name, its
/// level, then how it's doing.
fn panel_nodes(said: Vec<Said>, v: &View) -> Vec<Node<PanelHit>> {
    nodes(said, false, v, &Ui::default())
        .into_iter()
        .map(|n| {
            let hit = n.hit.and_then(panel_hit);
            let name = match &hit {
                Some(PanelHit::Row(k)) => v.devices.iter().find(|d| &d.key == k).map_or(n.name, |d| device_words(v, d)),
                _ => n.name,
            };
            Node { rect: n.rect, role: if hit.is_some() { Role::Button } else { n.role }, name, on: false, value: String::new(), nav: false, hit }
        })
        .collect()
}

/// The panel's hits ride through the main window's `Hit` (Open = row, Go = buttons).
fn panel_hit(h: Hit) -> Option<PanelHit> {
    match h {
        Hit::More(k) => Some(PanelHit::Row(k)),
        Hit::Go(Page::List) => Some(PanelHit::Open),
        Hit::Go(Page::Settings) => Some(PanelHit::Settings),
        _ => None,
    }
}

/// The second line of a panel row: time left, or what's going on.
pub fn panel_sub(v: &View, d: &Device) -> String {
    match d.tone() {
        Tone::Off => format!("{} \u{b7} {}", if d.silent { tr("Connected") } else { tr("Asleep") }, d.footer(v.now, v.tz)),
        Tone::Charging => match d.footer(v.now, v.tz) {
            f if d.level != Some(100) && d.minutes_to_full(v.now).is_some() => format!("{} \u{b7} {}", tr("Charging"), lower_first(&f)),
            f => f,
        },
        Tone::Low | Tone::Critical => match d.hours_left {
            Some(h) => format!("{} \u{b7} {}", d.status(), lower_first(&crate::estimate::left_text(h))),
            None => d.status().to_string(),
        },
        Tone::Normal => d.hours_left.map_or_else(|| hm::source_label(&d.source), crate::estimate::left_text),
    }
}

/// Where a panel hit is.
pub fn panel_hit_at(hits: &[(Rect, PanelHit)], x: f32, y: f32) -> Option<PanelHit> {
    hits.iter().rev().find(|(r, _)| r.contains(x, y)).map(|(_, h)| h.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::Sample;
    use crate::hub_model::tests::{device, view, NOW};
    use crate::hub_model::{Candidate, Found};
    use crate::overlay_draw::tests::Blocks;

    /// How well two colours stand apart: 4.5 is readable text, 21 black on white.
    fn contrast(a: Rgb, b: Rgb) -> f32 {
        let light = |c: Rgb| {
            let l = c.map(|v| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) });
            0.2126 * l[0] + 0.7152 * l[1] + 0.0722 * l[2] + 0.05
        };
        let (a, b) = (light(a), light(b));
        a.max(b) / a.min(b)
    }

    #[test]
    fn yellow_reads_well_and_low_is_more_orange() {
        for pal in [&DARK, &LIGHT] {
            assert!(contrast(pal.on_accent, pal.accent) > 10.0 && contrast(pal.on_accent, pal.accent_hover) > 10.0);
            for back in [pal.bg, pal.card] {
                assert!(contrast(pal.accent_ink, back) > 4.5 && contrast(pal.low, back) > 4.5);
            }
            // Green against red: 1 is yellow, 0.5 orange, 0 red.
            let hue = |c: Rgb| (c[1] - c[2]) / (c[0] - c[2]);
            assert!(hue(pal.accent) - hue(pal.low) > 0.2, "{} {}", hue(pal.accent), hue(pal.low));
            assert!(hue(pal.accent_ink) - hue(pal.low) > 0.2);
            assert!(hue(pal.low) - hue(pal.critical) > 0.2, "and not red either");
        }
    }

    pub fn sample_view() -> View {
        let mut m = device("m", Kind::Mouse, "PRO Wireless", Some(18), true, false);
        m.hours_left = Some(0.7);
        m.history = (0..140).map(|i| Sample { t: NOW - 1400 + i * 10, level: Some((60 - i * 42 / 140) as u8), charging: false }).collect();
        let mut h = device("h", Kind::Headset, "Arctis Nova 5", Some(80), true, false);
        h.source = "SteelSeries dongle".into();
        h.hours_left = Some(14.0);
        let c = device("c", Kind::Controller, "Xbox Wireless Controller", Some(61), true, true);
        let k = device("k", Kind::Keyboard, "G-LAB", Some(64), false, false);
        let mut v = view(vec![k, h, c, m]);
        hm::arrange(&mut v.devices, &v.look);
        v
    }

    fn has(out: &Out, want: &Hit) -> bool {
        out.hits.iter().any(|(_, h)| h == want)
    }

    /// Straight sides are sharp and both sides of a shape match, at every
    /// scale and scroll position: nothing falls between two pixels.
    #[test]
    fn shapes_sit_on_whole_pixels() {
        let mut t = Blocks;
        for s in [1.0f32, 1.25, 1.5, 1.75, 2.0] {
            for y in [10.0f32, 10.3, 10.5, 10.8] {
                let mut pic = Picture::new(240, 120);
                let mut p = P::new(&mut pic, s, pal(true), &mut t);
                p.fill(10.4, y, 80.3, 32.0, 16.0, [1.0; 3], 1.0);
                // Down the middle of the pill: all or nothing.
                let mid = (50.0 * s) as usize;
                let col: Vec<u8> = (0..120).map(|y| pic.rgb_at(mid, y)[0]).collect();
                assert!(col.iter().all(|v| *v == 0 || *v == 255), "blurred edge at {s} x, y {y}: {col:?}");
                // Upside down it's the same pill.
                let (a, b) = (col.iter().position(|v| *v > 0).unwrap(), col.iter().rposition(|v| *v > 0).unwrap());
                for k in 0..=(b - a) / 2 {
                    for x in 0..240 {
                        assert!(pic.rgb_at(x, a + k)[0].abs_diff(pic.rgb_at(x, b - k)[0]) <= 1, "uneven at {s} x, y {y}");
                    }
                }
                let mut pic = Picture::new(240, 120);
                let mut p = P::new(&mut pic, s, pal(true), &mut t);
                p.fill(10.0, y, 60.0, 1.0, 0.0, [1.0; 3], 1.0);
                let lit = (0..120).filter(|y| pic.rgb_at(mid, *y)[0] > 0).count();
                assert_eq!(lit, s.round() as usize, "a divider is as thick everywhere, at {s} x, y {y}");
            }
        }
    }

    #[test]
    fn list_page_has_a_card_per_device_and_the_add_card() {
        let v = sample_view();
        let out = render(&v, &Ui::default(), 1280, 820, 1.0, true, &mut Blocks);
        let opens: Vec<&Hit> = out.hits.iter().map(|(_, h)| h).filter(|h| matches!(h, Hit::Open(_))).collect();
        assert_eq!(opens.len(), 4);
        for want in [Hit::Go(Page::Add), Hit::Sort, Hit::Refresh, Hit::Remind, Hit::More("m".into()), Hit::Go(Page::Look)] {
            assert!(has(&out, &want), "{want:?}");
        }
        assert!(out.name_field.is_none());
        // The first card is the lowest device, under the tip; its ⋯ is on top of it.
        let r = rect_of(&out.hits, &Hit::Open("m".into())).unwrap();
        assert_eq!(hit_at(&out.hits, r.x + 10.0, r.y + 10.0), Some(Hit::Open("m".into())));
        assert_eq!(hit_at(&out.hits, r.x + r.w - 30.0, r.y + 26.0), Some(Hit::More("m".into())));
        assert_eq!(hit_at(&out.hits, 30.0, 86.0), Some(Hit::Go(Page::List)));
        assert!(out.content_h > 110.0 + 58.0 + 2.0 * CARD_H && out.content_h < 820.0, "{}", out.content_h);
        assert!(out.picture.bgra.chunks_exact(4).all(|p| p[3] == 255));
    }

    #[test]
    fn dragging_a_card_says_where_it_goes() {
        let v = sample_view();
        let out = render(&v, &Ui::default(), 1280, 820, 1.0, true, &mut Blocks);
        let first = rect_of(&out.hits, &Hit::Open("m".into())).unwrap();
        let third = rect_of(&out.hits, &Hit::Open(v.devices[2].key.clone())).unwrap();
        // The first card dropped on the third's place: before the fourth.
        let ui = Ui { drag: Some(Drag { key: "m".into(), grab: (10.0, 10.0), at: (third.x + 20.0, third.y + 20.0) }), ..Ui::default() };
        let out = render(&v, &ui, 1280, 820, 1.0, true, &mut Blocks);
        assert_eq!(out.drop, Some(Some(v.devices[3].key.clone())));
        assert!(!has(&out, &Hit::Open("m".into())), "the dragged card isn't clickable");
        // Past the last card: last.
        let ui = Ui { drag: Some(Drag { key: "m".into(), grab: (0.0, 0.0), at: (first.x + 5.0, first.y + 2.0 * (CARD_H + GAP) + 5.0) }), ..Ui::default() };
        assert_eq!(render(&v, &ui, 1280, 820, 1.0, true, &mut Blocks).drop, Some(None));
    }

    #[test]
    fn hidden_devices_wait_below() {
        let mut v = sample_view();
        v.devices[1].e.hidden = true;
        hm::arrange(&mut v.devices, &v.look);
        let out = render(&v, &Ui::default(), 1280, 820, 1.0, true, &mut Blocks);
        assert_eq!(out.hits.iter().filter(|(_, h)| matches!(h, Hit::Open(_))).count(), 3);
        assert!(has(&out, &Hit::ShowHidden));
        let out = render(&v, &Ui { show_hidden: true, ..Ui::default() }, 1280, 820, 1.0, true, &mut Blocks);
        assert_eq!(out.hits.iter().filter(|(_, h)| matches!(h, Hit::Open(_))).count(), 4);
    }

    #[test]
    fn device_page_controls() {
        let v = sample_view();
        let ui = Ui { page: Page::Device("m".into()), ..Ui::default() };
        let out = render(&v, &ui, 1600, 1400, 1.25, false, &mut Blocks);
        for want in [Hit::Back, Hit::Range(Range::Week), Hit::Icon(Kind::Earbuds), Hit::Icon(Kind::Speaker), Hit::Color(5), Hit::Tray, Hit::Slider, Hit::Sound, Hit::LowAlert] {
            assert!(has(&out, &want), "{want:?}");
        }
        let f = out.name_field.expect("name box on screen");
        assert!(f.w > 100.0 && f.h > 20.0);
        let (track, which) = out.sliders[0];
        assert_eq!(which, SliderFor::Device);
        assert_eq!(slider_value(track, track.0 - 50.0), WARN_MIN);
        assert_eq!(slider_value(track, track.1 + 5.0), WARN_MAX);
        assert_eq!(slider_value(track, track.0 + (track.1 - track.0) * 0.44), 25);
        // Two columns: the name box is to the right of the chart.
        let back = rect_of(&out.hits, &Hit::Back).unwrap();
        assert!(f.x > back.x + 500.0, "{f:?}");
        // Scrolled down, the name box is off screen and the hits are too.
        let scrolled = Ui { scroll: 900.0, ..ui };
        let out = render(&v, &scrolled, 1280, 500, 1.0, true, &mut Blocks);
        assert!(out.name_field.is_none());
        assert!(!has(&out, &Hit::Back));
        // A device that went away: back to the list.
        let gone = Ui { page: Page::Device("nope".into()), ..Ui::default() };
        let out = render(&v, &gone, 1280, 820, 1.0, true, &mut Blocks);
        assert!(out.hits.iter().any(|(_, h)| matches!(h, Hit::Open(_))));
    }

    /// The sample controller as a DualSense on Bluetooth that doesn't say its level.
    pub(super) fn silent_pad(asks: bool) -> View {
        let mut v = sample_view();
        let d = v.devices.iter_mut().find(|d| d.key == "c").unwrap();
        (d.model, d.e.name) = ("DualSense".into(), "DualSense".into());
        (d.level, d.online, d.charging, d.hours_left, d.silent, d.asks) = (None, false, false, None, true, Some(asks));
        d.history.clear();
        v
    }

    #[test]
    fn a_silent_controller_has_a_switch() {
        for asks in [false, true] {
            let v = silent_pad(asks);
            let d = v.devices.iter().find(|d| d.key == "c").unwrap();
            assert_eq!((d.status(), d.pct().as_str()), ("Connected", "\u{2014}"));
            assert_eq!(panel_sub(&v, d), "Connected \u{b7} Level not shown yet");
            for w in [1280, 760] {
                let ui = Ui { page: Page::Device("c".into()), ..Ui::default() };
                assert!(has(&render(&v, &ui, w, 820, 1.0, true, &mut Blocks), &Hit::PadLevel));
            }
        }
        // Nobody else has it.
        let ui = Ui { page: Page::Device("m".into()), ..Ui::default() };
        assert!(!has(&render(&sample_view(), &ui, 1280, 820, 1.0, true, &mut Blocks), &Hit::PadLevel));
    }

    #[test]
    fn narrow_window_stacks_everything() {
        let v = sample_view();
        let ui = Ui { page: Page::Device("h".into()), ..Ui::default() };
        let out = render(&v, &ui, 760, 600, 1.0, true, &mut Blocks);
        assert!(out.content_h > 112.0 + 340.0 + 2.0 * 84.0 + 150.0 + 400.0, "{}", out.content_h);
        let list = render(&v, &Ui::default(), 760, 600, 1.0, true, &mut Blocks);
        assert!(list.content_h > 5.0 * CARD_H);
    }

    /// The Microsoft Store's version: its updates come from the Store, so
    /// Settings has nothing to choose there, and everything else stays.
    #[test]
    #[cfg(not(windows))]
    fn the_store_version_has_no_update_choices() {
        crate::store::PRETEND.with(|p| p.set(true));
        let v = sample_view();
        let out = render(&v, &Ui { page: Page::Settings, ..Ui::default() }, 1280, 900, 1.0, true, &mut Blocks);
        crate::store::PRETEND.with(|p| p.set(false));
        let has = |h: &Hit| out.hits.iter().any(|(_, x)| x == h);
        assert!(crate::look::UPDATES.iter().all(|&u| !has(&Hit::Updates(u))) && !has(&Hit::UpdateNow));
        for want in [Hit::Autostart, Hit::HideOff, Hit::Report, Hit::Issues] {
            assert!(has(&want), "{want:?}");
        }
    }

    #[test]
    fn other_pages() {
        let mut v = sample_view();
        let look = render(&v, &Ui { page: Page::Look, ..Ui::default() }, 1280, 1000, 1.0, true, &mut Blocks);
        for want in [Hit::TrayStyle(TrayStyle::Ring), Hit::TrayStyle(TrayStyle::One), Hit::IconSize(IconSize::Large), Hit::Colours(Colours::Device), Hit::Theme(Theme::Dark), Hit::Panel(PanelStyle::Compact)] {
            assert!(has(&look, &want), "{want:?}");
        }
        // Each setting has one place: quiet hours on Alerts, updates on Settings.
        for other in [Hit::QuietGames, Hit::Evening, Hit::Updates(crate::look::Updates::Ask)] {
            assert!(!has(&look, &other), "{other:?}");
        }
        let alerts = render(&v, &Ui { page: Page::Alerts, ..Ui::default() }, 1280, 1500, 1.0, false, &mut Blocks);
        for want in [Hit::DefaultLow, Hit::DefaultSlider, Hit::DefaultCharged, Hit::Overlay, Hit::Go(Page::Overlay), Hit::QuietGames, Hit::Evening, Hit::StartReminder] {
            assert!(has(&alerts, &want), "{want:?}");
        }
        assert_eq!(alerts.sliders[0].1, SliderFor::Default);
        // Its level only while the reminder is on.
        assert!(!has(&alerts, &Hit::StartSlider));
        v.look.start_reminder = true;
        let alerts = render(&v, &Ui { page: Page::Alerts, ..Ui::default() }, 1280, 1500, 1.0, false, &mut Blocks);
        assert!(has(&alerts, &Hit::StartSlider));
        assert!(alerts.sliders.iter().any(|(_, f)| *f == SliderFor::Start));
        v.look.start_reminder = false;
        let settings = render(&v, &Ui { page: Page::Settings, ..Ui::default() }, 1280, 900, 1.0, true, &mut Blocks);
        for want in [Hit::Autostart, Hit::HideOff, Hit::Go(Page::Fix), Hit::Go(Page::Ask), Hit::Report, Hit::Issues, Hit::Updates(crate::look::Updates::Off), Hit::Updates(crate::look::Updates::Auto)] {
            assert!(has(&settings, &want), "{want:?}");
        }
        assert!(!has(&settings, &Hit::UpdateNow));
        // A new version: Update now on Settings and on the devices page; none while it installs.
        v.update = hm::UpdateView::Ready("0.18.1".into());
        let settings = render(&v, &Ui { page: Page::Settings, ..Ui::default() }, 1280, 900, 1.0, true, &mut Blocks);
        assert!(has(&settings, &Hit::UpdateNow));
        assert!(has(&render(&v, &Ui::default(), 1280, 900, 1.0, true, &mut Blocks), &Hit::UpdateNow));
        v.update = hm::UpdateView::Working("0.18.1".into(), "Downloading");
        assert!(!has(&render(&v, &Ui::default(), 1280, 900, 1.0, true, &mut Blocks), &Hit::UpdateNow));
        v.update = hm::UpdateView::None;

        // Add a device, step by step.
        v.add.found = vec![
            Found { key: "lg:pro".into(), name: "PRO Wireless".into(), sub: "Logitech receiver".into(), kind: Kind::Mouse, added: true },
            Found { key: "hid:258a:0150".into(), name: "Gaming KB".into(), sub: "2.4 GHz dongle \u{b7} not known yet".into(), kind: Kind::Keyboard, added: false },
        ];
        let add = |v: &View| render(v, &Ui { page: Page::Add, ..Ui::default() }, 1280, 820, 1.0, true, &mut Blocks);
        let out = add(&v);
        assert!(has(&out, &Hit::Found("hid:258a:0150".into())) && !has(&out, &Hit::StartScan));
        v.add.target = Some("hid:258a:0150".into());
        assert!(has(&add(&v), &Hit::StartScan));
        v.add.step = Step::Listening { secs_left: 12, caught: 3 };
        let out = add(&v);
        assert!(has(&out, &Hit::ShowCaught) && has(&out, &Hit::CancelScan));
        v.add.step = Step::Pick;
        v.add.candidates = vec![Candidate { value: 72, title: "Changed when it woke up".into(), sub: "Seen 3 times, between 1 and 100".into() }];
        let out = add(&v);
        assert!(has(&out, &Hit::Candidate(0)) && has(&out, &Hit::UseThis) && has(&out, &Hit::ScanAgain));
        v.add.candidates.clear();
        let out = add(&v);
        assert!(!has(&out, &Hit::UseThis) && has(&out, &Hit::ScanAgain));
        // Nothing found: the page to ask for it is one click away, on this device.
        assert!(has(&out, &Hit::AskFor("hid:258a:0150".into())));
    }

    /// Everything that reacts to the mouse has a name to say and a frame to
    /// show, on every page, also when it's scrolled out of sight.
    #[test]
    fn every_control_works_without_a_mouse() {
        let mut v = sample_view();
        v.look.start_reminder = true;
        v.overlay.on = true;
        v.update = hm::UpdateView::Ready("0.20.0".into());
        v.add.found = vec![Found { key: "hid:258a:0150".into(), name: "Gaming KB".into(), sub: "USB receiver".into(), kind: Kind::Keyboard, added: false }];
        v.add.target = Some("hid:258a:0150".into());
        v.add.step = Step::Pick;
        v.add.candidates = vec![Candidate { value: 72, title: "Changed".into(), sub: "Seen 3 times".into() }];
        v.ask = ask::sample(&v.devices);
        for page in [Page::List, Page::Device("m".into()), Page::Add, Page::Ask, Page::Alerts, Page::Overlay, Page::Look, Page::Settings, Page::Fix] {
            let ui = Ui { page: page.clone(), ..Ui::default() };
            let out = render(&v, &ui, 900, 520, 1.0, true, &mut Blocks);
            let controls: Vec<&Node<Hit>> = out.nodes.iter().filter(|n| n.hit.is_some()).collect();
            assert!(out.hits.iter().all(|(_, h)| controls.iter().any(|n| n.hit.as_ref() == Some(h))));
            assert!(controls[0].nav && controls.iter().any(|n| !n.nav));
            let mut names: Vec<&str> = Vec::new();
            for n in &controls {
                assert!(!n.name.trim().is_empty(), "{page:?}: {:?} says nothing", n.hit);
                assert!(!names.contains(&n.name.as_str()) || n.nav || matches!(n.hit, Some(Hit::AskFor(_))), "{page:?}: two controls say {:?}", n.name);
                if !n.nav {
                    names.push(&n.name);
                }
                // The keyboard stays on one control.
                assert_eq!(controls.iter().filter(|m| (m.nav, &m.hit) == (n.nav, &n.hit)).count(), 1, "{page:?}: {:?} twice", n.hit);
            }
            assert!(out.nodes.iter().any(|n| n.role == Role::Text && !n.nav), "{page:?} has no text");
            // The frame shows only once a key was pressed.
            let last = controls.last().unwrap();
            let focus = Some((last.nav, last.hit.clone().unwrap()));
            let scroll = (last.rect.y - 200.0).max(0.0);
            let plain = render(&v, &Ui { focus: focus.clone(), scroll, ..ui.clone() }, 900, 520, 1.0, true, &mut Blocks);
            let ring = render(&v, &Ui { focus, scroll, ring: true, ..ui.clone() }, 900, 520, 1.0, true, &mut Blocks);
            assert!(plain.picture.bgra != ring.picture.bgra, "{page:?}: no frame around {:?}", last.hit);
        }
    }

    #[test]
    fn controls_say_their_state() {
        let mut v = sample_view();
        let node = |v: &View, page: Page, hit: Hit| render(v, &Ui { page, ..Ui::default() }, 1280, 820, 1.0, true, &mut Blocks).nodes.into_iter().find(|n| n.hit.as_ref() == Some(&hit)).unwrap();
        let n = node(&v, Page::Alerts, Hit::DefaultSlider);
        assert_eq!((n.role, n.name.as_str(), n.value.as_str()), (Role::Slider, "Warn me at", "20%"));
        v.look.quiet_games = true;
        let n = node(&v, Page::Alerts, Hit::QuietGames);
        assert!(n.role == Role::Check && n.on && n.name.starts_with("Quiet while a game is full screen, Alerts wait"), "{n:?}");
        let n = node(&v, Page::Look, Hit::Theme(Theme::Light));
        assert_eq!((n.role, n.name.as_str(), n.on), (Role::Radio, "Theme, Light", false));
        let n = node(&v, Page::List, Hit::More("m".into()));
        assert_eq!((n.role, n.name.as_str()), (Role::Menu, "More for PRO Wireless"));
        assert!(node(&v, Page::List, Hit::Open("m".into())).name.contains("18%"));
        assert_eq!(node(&v, Page::Device("m".into()), Hit::Color(1)).name, "Colour, Teal");
    }

    /// On every page, and whole in the lowest window, in every language.
    #[test]
    fn the_discord_is_always_there() {
        let v = previews::sample(crate::look::Look::default());
        for l in crate::langs::LANGS.iter() {
            crate::i18n::speak(l.code);
            for page in [Page::List, Page::Alerts, Page::Settings, Page::Fix] {
                for h in [520, 820] {
                    let out = render(&v, &Ui { page: page.clone(), ..Ui::default() }, 760, h, 1.0, true, &mut Blocks);
                    let r = rect_of(&out.hits, &Hit::Discord).unwrap();
                    assert!(r.y + r.h <= h as f32, "{} {h}: {r:?}", l.code);
                }
            }
        }
        assert!(crate::discord::INVITE.starts_with("https://discord.gg/"));
    }

    #[test]
    fn is_this_level_right() {
        let (mut v, page) = previews::unconfirmed(sample_view());
        let at = |v: &View, works: Option<ask::Works>, w: usize| render(v, &Ui { page: page.clone(), works, ..Ui::default() }, w, 1800, 1.0, true, &mut Blocks);
        let answers = [Answer::Yes, Answer::No, Answer::Closed].map(Hit::Right);
        let share = [Hit::ShareGitHub, Hit::ShareDiscord, Hit::ShareClose];
        let works = ask::works(v.devices.iter().find(|d| page == Page::Device(d.key.clone())).unwrap(), &ask::Pc::default());
        for w in [1280, 760] {
            let out = at(&v, None, w);
            assert!(answers.iter().all(|h| has(&out, h)) && !share.iter().any(|h| has(&out, h)), "{w}");
            let out = at(&v, Some(works.clone()), w);
            assert!(share.iter().all(|h| has(&out, h)) && !answers.iter().any(|h| has(&out, h)), "{w}");
        }
        // Answered, or about another device: nothing left on the page.
        v.devices.iter_mut().for_each(|d| d.e.right = Some(Answer::Closed));
        let other = ask::Works { key: "other".into(), ..works };
        let out = at(&v, Some(other), 1280);
        assert!(!answers.iter().chain(&share).any(|h| has(&out, h)));
    }

    /// Connected without a level: a card each, never silently missing.
    #[test]
    fn connected_without_a_level() {
        let mut v = sample_view();
        let (unread, help) = ask::sample_unread();
        (v.unread, v.help) = (unread, Some(help));
        let list = |v: &View, show_hidden: bool| render(v, &Ui { show_hidden, ..Ui::default() }, 1280, 1600, 1.0, true, &mut Blocks);
        let to = |v: &View, i: usize| Hit::Go(Page::Help(v.unread[i].key.clone()));
        let out = list(&v, false);
        assert!((0..4).all(|i| has(&out, &to(&v, i)) && has(&out, &Hit::More(v.unread[i].key.clone()))));
        // Only the one that may be on a cable has a Hide button.
        let wide = render(&v, &Ui::default(), 760, 3000, 1.0, true, &mut Blocks);
        assert!((0..4).all(|i| has(&wide, &Hit::HideUnread(v.unread[i].key.clone())) == (i == 1)));
        v.unread[1].hidden = true;
        let out = list(&v, false);
        assert!(!has(&out, &to(&v, 1)) && has(&out, &Hit::ShowHidden) && has(&list(&v, true), &to(&v, 1)));
        // A kind that's left out at first has its card. Nothing answered yet: no card.
        v.show = [false; 7];
        v.polled = false;
        assert!(!has(&list(&v, true), &to(&v, 0)));
        v.polled = true;
        assert!([0, 2, 3].iter().all(|i| has(&list(&v, false), &to(&v, *i))));
        for w in [1280, 760] {
            let out = render(&v, &Ui { page: Page::Help(v.unread[0].key.clone()), ..Ui::default() }, w, 1600, 1.0, true, &mut Blocks);
            assert!(out.name_field.is_some() && [Hit::Name, Hit::HelpGitHub, Hit::HelpDiscord, Hit::Back].iter().all(|h| has(&out, h)));
            assert!(!has(&out, &Hit::AskScan));
        }
    }

    #[test]
    fn my_device_isnt_recognised() {
        let mut v = sample_view();
        let page = |v: &View, w: usize| render(v, &Ui { page: Page::Ask, ..Ui::default() }, w, 1600, 1.0, true, &mut Blocks);
        // Reached from the devices page too.
        assert!(has(&render(&v, &Ui::default(), 1280, 1600, 1.0, true, &mut Blocks), &Hit::Go(Page::Ask)));
        // Nothing picked: only the list, no button to send anything.
        v.ask = ask::view(&ask::State::default(), &[], &v.devices, &ask::Pc::default());
        let out = page(&v, 1280);
        assert!(has(&out, &Hit::AskPick(v.devices[0].key.clone())) && has(&out, &Hit::AskPick(ask::NOT_LISTED.into())));
        assert!(!has(&out, &Hit::AskOpen) && !has(&out, &Hit::AskProblem(Problem::Level)));
        v.ask = ask::sample(&v.devices);
        for w in [1280, 760] {
            let out = page(&v, w);
            for want in [Hit::AskScan, Hit::AskTick, Hit::AskCopy, Hit::AskOpen, Hit::Go(Page::Add)] {
                assert!(has(&out, &want), "{want:?} at {w}");
            }
            assert!(Problem::ALL.iter().all(|p| has(&out, &Hit::AskProblem(*p))));
        }
        v.ask.state.listening = Some((12, 40));
        let out = page(&v, 1280);
        assert!(has(&out, &Hit::AskStop) && !has(&out, &Hit::AskScan) && !has(&out, &Hit::AskTick));
        // Nothing to listen to (Bluetooth): no scan offered.
        v.ask.can_scan = false;
        v.ask.state.listening = None;
        assert!(!has(&page(&v, 1280), &Hit::AskScan));
    }

    #[test]
    fn overlay_page_has_every_choice_wide_or_narrow() {
        let mut v = sample_view();
        v.overlay.corner = om::Corner::TopRight;
        for width in [1280usize, 1000] {
            let out = render(&v, &Ui { page: Page::Overlay, ..Ui::default() }, width, 1800, 1.0, true, &mut Blocks);
            let mut want = vec![Hit::Overlay, Hit::OvScreen, Hit::OvGames, Hit::OvHide, Hit::OvSound, Hit::OvTry, Hit::Go(Page::Overlay)];
            want.extend([om::Style::Minimal, om::Style::Detailed].map(Hit::OvStyle));
            want.extend([om::When::Alert, om::When::Always].map(Hit::OvWhen));
            want.extend(om::Size::ALL.map(Hit::OvSize));
            want.extend(om::Corner::ALL.map(Hit::OvCorner));
            for w in &want {
                assert!(has(&out, w), "{w:?} at {width}");
            }
            // A tick for every device, on or off.
            for d in &v.devices {
                assert_eq!(has(&out, &Hit::OvDevice(d.key.clone())), !d.e.hidden, "{}", d.key);
            }
            // The screen preview moves it: three corners of the screen (the
            // chosen one isn't a target there), four on the small picker.
            let corners = out.hits.iter().filter(|(_, h)| matches!(h, Hit::OvCorner(_))).count();
            assert_eq!(corners, 7);
        }
    }

    #[test]
    fn overlay_preview_example_is_the_lowest_device_at_most_at_its_level() {
        let v = sample_view();
        let alert = overlay_items(&v, om::When::Alert);
        assert_eq!(alert.len(), 1);
        let lowest = v.devices.iter().filter(|d| d.online && !d.charging).filter_map(|d| d.level.map(|l| l.min(d.e.warn))).min().unwrap();
        assert_eq!(alert[0].level, lowest);
        assert!(alert[0].progress.is_some());
        let always = overlay_items(&v, om::When::Always);
        assert_eq!(always.len(), v.devices.iter().filter(|d| d.online && d.level.is_some() && !d.e.hidden).count());
        // Nothing answers: made-up devices, so the preview is never empty.
        let mut none = sample_view();
        none.devices.iter_mut().for_each(|d| d.online = false);
        assert_eq!(overlay_items(&none, om::When::Always).len(), om::sample_devices().len());
    }

    #[test]
    fn panel_lists_devices_and_grows() {
        let v = sample_view();
        let out = panel(&v, None, None, "Updated just now", 1.0, true, &mut Blocks);
        let rows = out.hits.iter().filter(|(_, h)| matches!(h, PanelHit::Row(_))).count();
        assert_eq!(rows, 4);
        assert!(out.hits.iter().any(|(_, h)| *h == PanelHit::Open) && out.hits.iter().any(|(_, h)| *h == PanelHit::Settings));
        let detailed_h = out.picture.h;
        let mut c = v.clone();
        c.look.panel = PanelStyle::Compact;
        let compact = panel(&c, None, None, "Updated just now", 1.0, false, &mut Blocks);
        assert!(compact.picture.h < detailed_h);
        assert_eq!(out.picture.w, PANEL_W as usize);
        let r = out.hits.iter().find(|(_, h)| *h == PanelHit::Row("m".into())).unwrap().0;
        assert_eq!(panel_hit_at(&out.hits, r.x + 5.0, r.y + 5.0), Some(PanelHit::Row("m".into())));
        assert_eq!(panel_sub(&v, &v.devices[0]), "Low \u{b7} about 40 min left");
    }
}

/// Design previews without Windows: `cargo test previews -- --ignored` draws
/// the main window and the panel with Inter (a stand-in for Segoe UI) into
/// target/previews/*.png. Only Windows' --snapshot shows the real fonts.
#[cfg(test)]
pub mod previews {
    use super::*;
    use crate::hub_model::AddView;
    use crate::look::Look;
    use crate::model::{Buds, Side};
    use crate::prefs::{Defaults, Pref};
    use ab_glyph::{Font, FontVec, PxScale, ScaleFont};

    thread_local! {
        /// Every line of text drawn: whole, as cut to fit, and where.
        pub static DRAWN: std::cell::RefCell<Vec<(String, String, Rect)>> = const { std::cell::RefCell::new(Vec::new()) };
    }

    pub struct FontText {
        fonts: Vec<(u16, FontVec)>,
        /// Noto Sans CJK (stands in for Microsoft YaHei), regular and bold.
        han: Vec<FontVec>,
    }

    impl FontText {
        pub fn new() -> Option<FontText> {
            let dir = std::env::var("BT_PREVIEW_FONTS").unwrap_or_else(|_| "/usr/share/fonts/opentype/inter".into());
            let mut fonts = Vec::new();
            for (w, f) in [(400u16, "Inter-Regular.otf"), (600, "Inter-SemiBold.otf"), (700, "Inter-Bold.otf")] {
                let bytes = std::fs::read(std::path::Path::new(&dir).join(f)).ok()?;
                fonts.push((w, FontVec::try_from_vec(bytes).ok()?));
            }
            let han = std::env::var("BT_PREVIEW_HAN").unwrap_or_else(|_| "/usr/share/fonts/opentype/noto".into());
            let han = ["NotoSansCJK-Regular.ttc", "NotoSansCJK-Bold.ttc"]
                .iter()
                .filter_map(|f| FontVec::try_from_vec_and_index(std::fs::read(std::path::Path::new(&han).join(f)).ok()?, 2).ok())
                .collect();
            Some(FontText { fonts, han })
        }
    }

    impl Text for FontText {
        fn text(&mut self, s: &str, px: f32, weight: u16) -> Mask {
            let font = &self.fonts.iter().min_by_key(|(w, _)| w.abs_diff(weight)).unwrap().1;
            let upem = font.units_per_em().unwrap_or(1000.0);
            let scale = PxScale::from(px * font.height_unscaled() / upem);
            let sf = font.as_scaled(scale);
            let (asc, h) = (sf.ascent(), (sf.ascent() - sf.descent()).ceil() as usize + 1);
            let mut x = 0.0f32;
            let mut placed = Vec::new();
            let mut prev = None;
            let han = self.han.get((weight >= 600) as usize);
            for ch in s.chars() {
                let id = font.glyph_id(ch);
                if let Some(h) = han.filter(|_| id.0 == 0) {
                    let hs = PxScale::from(px * h.height_unscaled() / h.units_per_em().unwrap_or(1000.0));
                    let id = h.glyph_id(ch);
                    placed.push((h, id.with_scale_and_position(hs, ab_glyph::point(x, asc))));
                    x += h.as_scaled(hs).h_advance(id);
                    prev = None;
                    continue;
                }
                if let Some(p) = prev {
                    x += sf.kern(p, id);
                }
                placed.push((font, id.with_scale_and_position(scale, ab_glyph::point(x, asc))));
                x += sf.h_advance(id);
                prev = Some(id);
            }
            let w = x.ceil() as usize + 1;
            let mut a = vec![0u8; w * h];
            for (font, g) in placed {
                if let Some(o) = font.outline_glyph(g) {
                    let b = o.px_bounds();
                    o.draw(|gx, gy, c| {
                        let (px, py) = (b.min.x as i32 + gx as i32, b.min.y as i32 + gy as i32);
                        if px >= 0 && py >= 0 && (px as usize) < w && (py as usize) < h {
                            let i = py as usize * w + px as usize;
                            a[i] = a[i].max((c.min(1.0) * 255.0) as u8);
                        }
                    });
                }
            }
            Mask { w, h, a }
        }
    }

    pub fn png(path: &std::path::Path, w: usize, h: usize, bgra: &[u8]) {
        let rgb: Vec<u8> = bgra.chunks(4).flat_map(|p| [p[2], p[1], p[0]]).collect();
        let file = std::fs::File::create(path).unwrap();
        let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w as u32, h as u32);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().unwrap().write_image_data(&rgb).unwrap();
    }

    /// The same sample devices as --snapshot.
    pub fn sample(look: Look) -> View {
        let now = 29_000_000u32;
        let defaults = Defaults { warn: 20, low_alerts: true, charged_alerts: false };
        let devices = hm::sample_devices(now);
        let mut v = View { devices, now, tz: 60, updated_secs: 5, look, defaults, autostart: true, overlay: Default::default(), add: AddView::default(), ask: Default::default(), unread: Vec::new(), polled: true, help: None, update: Default::default(), show: [true; 7], hide_offline: true, fix: Default::default() };
        v.fix = fix::sample(&v.devices);
        crate::hub_model::arrange(&mut v.devices, &v.look);
        v
    }

    /// With a mouse nobody has confirmed, and its page.
    pub fn unconfirmed(mut v: View) -> (View, Page) {
        let d = v.devices.iter_mut().find(|d| d.key == "m").unwrap();
        (d.key, d.model, d.source, d.level) = ("rz:razer viper v3 pro".into(), "Razer Viper V3 Pro".into(), "Razer (dongle)".into(), Some(62));
        d.e.name = "Viper V3 Pro".into();
        let page = Page::Device(d.key.clone());
        (v, page)
    }

    /// The report after Yes, for that mouse.
    fn works(v: &View, shared: Option<ask::Shared>) -> Option<ask::Works> {
        let hid = crate::found::HidInfo { vid: crate::razer::VID, pid: 0x00c1, usage_page: 1, usage: 2, product: "Razer Viper V3 Pro".into() };
        let pc = ask::Pc { hid: vec![hid], windows: "Windows 11 24H2".into(), ..ask::Pc::default() };
        Some(ask::Works { shared, ..ask::works(v.devices.iter().find(|d| d.key.starts_with("rz:")).unwrap(), &pc) })
    }

    /// "Is this level right?": asked, answered Yes, shared. Dark, light and narrow.
    #[test]
    #[ignore]
    fn right_previews() {
        let Some(mut t) = FontText::new() else {
            eprintln!("no Inter fonts: set BT_PREVIEW_FONTS");
            return;
        };
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/previews");
        std::fs::create_dir_all(&dir).unwrap();
        let (v, page) = unconfirmed(sample(Look::default()));
        for (name, works, w, dark) in [
            ("right-dark", None, 1280, true),
            ("right-light", None, 1280, false),
            ("right-narrow", None, 760, true),
            ("right-yes-dark", works(&v, None), 1280, true),
            ("right-yes-light", works(&v, Some(ask::Shared::GitHub)), 1280, false),
            ("right-yes-narrow", works(&v, Some(ask::Shared::Discord)), 760, true),
        ] {
            let out = render(&v, &Ui { page: page.clone(), works, ..Ui::default() }, w, 820, 1.0, dark, &mut t);
            png(&dir.join(format!("{name}.png")), w, 820, &out.picture.bgra);
        }
    }

    #[test]
    #[ignore]
    fn previews() {
        let Some(mut t) = FontText::new() else {
            eprintln!("no Inter fonts: set BT_PREVIEW_FONTS");
            return;
        };
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/previews");
        std::fs::create_dir_all(&dir).unwrap();
        let v = sample(Look { tray: TrayStyle::Ring, ..Look::default() });
        for (name, page, dark, s, h) in [
            ("hub-dark-100", Page::List, true, 1.0f32, 720.0f32),
            ("hub-light-125", Page::List, false, 1.25, 720.0),
            ("hub-look-dark-100", Page::Look, true, 1.0, 1000.0),
            ("hub-look-light-100", Page::Look, false, 1.0, 1000.0),
            ("hub-alerts-light-100", Page::Alerts, false, 1.0, 1000.0),
        ] {
            let ui = Ui { page, ..Ui::default() };
            let (w, hh) = ((1280.0 * s) as usize, (h * s) as usize);
            let out = render(&v, &ui, w, hh, s, dark, &mut t);
            png(&dir.join(format!("{name}.png")), w, hh, &out.picture.bgra);
        }
        // The overlay page, whole: a few choices, light and dark, one with the pointer on a corner.
        let mut ov = v.clone();
        ov.overlay.on = true;
        ov.overlay.games = vec!["cs2.exe".into(), "eldenring.exe".into(), "rocketleague.exe".into()];
        let scenes = [
            ("overlay-page-dark-100", om::Style::Detailed, om::When::Alert, om::Corner::TopLeft, om::Size::Medium, true, 1.0f32, None::<Hit>),
            ("overlay-page-always-detailed", om::Style::Detailed, om::When::Always, om::Corner::TopLeft, om::Size::Medium, true, 1.0, Some(Hit::OvCorner(om::Corner::BottomRight))),
            ("overlay-page-minimal-topright", om::Style::Minimal, om::When::Always, om::Corner::TopRight, om::Size::Large, true, 1.0, None),
            ("overlay-page-light-125", om::Style::Minimal, om::When::Alert, om::Corner::BottomLeft, om::Size::Medium, false, 1.25, None),
        ];
        for (name, style, when, corner, size, dark, s, hover) in scenes {
            ov.overlay.style = style;
            ov.overlay.when = when;
            ov.overlay.corner = corner;
            ov.overlay.size = size;
            let ui = Ui { page: Page::Overlay, hover, ..Ui::default() };
            let w = (1280.0 * s) as usize;
            let first = render(&ov, &ui, w, (820.0 * s) as usize, s, dark, &mut t);
            let hh = ((first.content_h.max(820.0)) * s) as usize;
            let out = render(&ov, &ui, w, hh, s, dark, &mut t);
            png(&dir.join(format!("{name}.png")), w, hh, &out.picture.bgra);
        }
        let ui = Ui { page: Page::Overlay, ..Ui::default() };
        let out = render(&ov, &ui, 1000, 1700, 1.0, true, &mut t);
        png(&dir.join("overlay-page-narrow.png"), 1000, 1700, &out.picture.bgra);
        let p = panel(&v, None, None, "Updated just now", 1.25, true, &mut t);
        png(&dir.join("panel-dark-125.png"), p.picture.w, p.picture.h, &p.picture.bgra);
        // Earbuds with a level each: left low, right in its case, the case known or not.
        let side = |level, charging| Some(Side { level, charging });
        let headset = v.devices.iter().find(|d| d.key == hm::SAMPLE_HEADSET).unwrap();
        let buds = |key: &str, name: &str, level, buds| {
            let e = Pref::default().effective(name, Kind::Earbuds, v.defaults);
            Device { key: key.into(), e, level: Some(level), buds: Some(buds), ..headset.clone() }
        };
        let mut ev = v.clone();
        ev.devices.truncate(2);
        ev.devices.push(buds("b1", "AirPods Pro", 15, Buds { left: side(70, false), right: side(15, false), case: side(40, false) }));
        ev.devices.push(buds("b2", "Arctis GameBuds", 64, Buds { left: None, right: side(64, false), case: None }));
        for (name, dark) in [("panel-earbuds-dark-125", true), ("panel-earbuds-light-125", false)] {
            let p = panel(&ev, None, None, "Updated just now", 1.25, dark, &mut t);
            png(&dir.join(format!("{name}.png")), p.picture.w, p.picture.h, &p.picture.bgra);
        }
    }

    /// Every small line picture, a row per Windows scale (100 to 200%), dark then
    /// light: `cargo test icon_sheet -- --ignored`, in target/previews/icons-*.png.
    #[test]
    #[ignore]
    fn icon_sheet() {
        use Icon::*;
        let all = [Grid, Plus, Bell, Contrast, Sliders, Shield, Bulb, Refresh, Dots, Chevron, Check, Screen, Download, Out];
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/previews");
        std::fs::create_dir_all(&dir).unwrap();
        for dark in [true, false] {
            for s in [1.0f32, 1.25, 1.5, 2.0] {
                let pal = pal(dark);
                let (w, h) = ((all.len() as f32 * 24.0 * s) as usize, (24.0 * s) as usize);
                let mut pic = Picture::new(w, h);
                let mut t = NoText;
                let mut p = P::new(&mut pic, s, pal, &mut t);
                p.fill(0.0, 0.0, w as f32 / s, h as f32 / s, 0.0, pal.bg, 1.0);
                for (i, icon) in all.into_iter().enumerate() {
                    p.icon(icon, i as f32 * 24.0 + 4.0, 4.0, 16.0, pal.text);
                }
                let name = format!("icons-{}-{}.png", if dark { "dark" } else { "light" }, (s * 100.0) as u32);
                png(&dir.join(name), w, h, &pic.bgra);
            }
        }
    }

    struct NoText;
    impl Text for NoText {
        fn text(&mut self, _: &str, _: f32, _: u16) -> Mask {
            Mask::default()
        }
    }

    /// "My device isn't recognised", and the pages that lead to it.
    #[test]
    #[ignore]
    fn ask_previews() {
        let Some(mut t) = FontText::new() else {
            eprintln!("no Inter fonts: set BT_PREVIEW_FONTS");
            return;
        };
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/previews");
        std::fs::create_dir_all(&dir).unwrap();
        let mut v = sample(Look { tray: TrayStyle::Ring, ..Look::default() });
        v.ask = ask::sample(&v.devices);
        v.add.found = vec![hm::Found { key: "hid:1b1c:0aff".into(), name: "Corsair HS75 XB Wireless".into(), sub: "Corsair \u{b7} not known yet".into(), kind: Kind::Headset, added: false }];
        v.add.target = Some("hid:1b1c:0aff".into());
        let mut shot = |v: &View, name: &str, page: Page, w: usize, dark: bool, hover: Option<Hit>| {
            let ui = Ui { page, hover, ..Ui::default() };
            let first = render(v, &ui, w, 820, 1.0, dark, &mut t);
            let h = first.content_h.max(820.0) as usize;
            let out = render(v, &ui, w, h, 1.0, dark, &mut t);
            png(&dir.join(format!("{name}.png")), w, h, &out.picture.bgra);
        };
        shot(&v, "ask-dark", Page::Ask, 1280, true, None);
        shot(&v, "ask-light", Page::Ask, 1280, false, Some(Hit::AskProblem(Problem::Level)));
        shot(&v, "ask-narrow", Page::Ask, 760, true, None);
        shot(&v, "ask-from-list", Page::List, 1280, true, None);
        shot(&v, "ask-from-settings", Page::Settings, 1280, true, None);
        shot(&v, "ask-from-add", Page::Add, 1280, true, None);
        let mut none = v.clone();
        none.add.step = Step::Pick;
        none.add.candidates.clear();
        shot(&none, "ask-from-add-nothing", Page::Add, 1280, true, None);
        v.ask.state.listening = Some((18, 40));
        shot(&v, "ask-listening", Page::Ask, 1280, true, None);
        v.ask = ask::view(&ask::State::default(), &[], &v.devices, &ask::Pc::default());
        shot(&v, "ask-nothing-picked", Page::Ask, 1280, true, None);
    }

    #[test]
    #[ignore]
    fn unread_previews() {
        let Some(mut t) = FontText::new() else { return };
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/previews");
        std::fs::create_dir_all(&dir).unwrap();
        for lang in ["en", "de"] {
            crate::i18n::speak(lang);
            for (name, v, page) in every_state().into_iter().filter(|s| s.0.starts_with("help") || s.0 == "devices, unread") {
                for (w, dark) in [(1280, true), (760, false)] {
                    let ui = Ui { page: page.clone(), ..Ui::default() };
                    let h = render(&v, &ui, w, 820, 1.0, dark, &mut t).content_h.max(820.0) as usize;
                    let out = render(&v, &ui, w, h, 1.0, dark, &mut t);
                    png(&dir.join(format!("un-{lang}-{}-{w}.png", name.replace(", ", "-"))), w, h, &out.picture.bgra);
                }
            }
        }
    }

    /// The Store version's Settings, in every language.
    #[test]
    #[ignore]
    #[cfg(not(windows))]
    fn store_previews() {
        let Some(mut t) = FontText::new() else {
            eprintln!("no Inter fonts: set BT_PREVIEW_FONTS");
            return;
        };
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/previews");
        std::fs::create_dir_all(&dir).unwrap();
        crate::store::PRETEND.with(|p| p.set(true));
        for lang in ["en", "fr", "de", "es", "pt-br", "pl"] {
            crate::i18n::speak(lang);
            let v = sample(Look::default());
            let out = render(&v, &Ui { page: Page::Settings, ..Ui::default() }, 1000, 860, 1.0, true, &mut t);
            png(&dir.join(format!("store-settings-{lang}.png")), 1000, 860, &out.picture.bgra);
        }
        crate::store::PRETEND.with(|p| p.set(false));
        crate::i18n::speak("en");
    }

    /// 0.18: battery health on the device page, the charge reminder setting,
    /// updates on Settings and the banner on the devices page.
    #[test]
    #[ignore]
    fn v018_previews() {
        let Some(mut t) = FontText::new() else {
            eprintln!("no Inter fonts: set BT_PREVIEW_FONTS");
            return;
        };
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/previews");
        std::fs::create_dir_all(&dir).unwrap();
        let mut v = sample(Look { tray: TrayStyle::Ring, ..Look::default() });
        v.look.start_reminder = true;
        v.look.updates = crate::look::Updates::Ask;
        let shot = |v: &View, name: &str, page: Page, dark: bool, s: f32, t: &mut FontText| {
            let ui = Ui { page, ..Ui::default() };
            let w = (1280.0 * s) as usize;
            let first = render(v, &ui, w, (820.0 * s) as usize, s, dark, t);
            let hh = ((first.content_h.max(820.0)) * s) as usize;
            let out = render(v, &ui, w, hh, s, dark, t);
            png(&dir.join(format!("{name}.png")), w, hh, &out.picture.bgra);
        };
        shot(&v, "v018-device-health-dark", Page::Device(hm::SAMPLE_HEADSET.into()), true, 1.0, &mut t);
        shot(&v, "v018-device-health-light", Page::Device(hm::SAMPLE_HEADSET.into()), false, 1.0, &mut t);
        let mut fresh = v.clone();
        for d in &mut fresh.devices {
            if let Some(h) = &mut d.health {
                *h = crate::health::Health::default().summary(&d.key, &d.source, v.now, v.tz);
            }
        }
        shot(&fresh, "v018-device-health-learning", Page::Device(hm::SAMPLE_HEADSET.into()), true, 1.0, &mut t);
        shot(&v, "v018-alerts", Page::Alerts, true, 1.0, &mut t);
        v.update = hm::UpdateView::Ready("0.18.1".into());
        shot(&v, "v018-settings-update-ready", Page::Settings, true, 1.0, &mut t);
        shot(&v, "v018-devices-update-ready", Page::List, true, 1.0, &mut t);
        v.update = hm::UpdateView::Working("0.18.1".into(), "Downloading");
        shot(&v, "v018-devices-updating-light", Page::List, false, 1.0, &mut t);
        v.update = hm::UpdateView::Failed("0.18.1".into(), crate::update::Failure::Mismatch.text());
        shot(&v, "v018-settings-update-failed", Page::Settings, true, 1.0, &mut t);

        // The charge reminder over a game-like sky, alone and above two alerts.
        let mut devices = om::sample_devices();
        devices[0].level = Some(28);
        devices[0].left = Some("About 9 h left".into());
        devices[1].level = Some(24);
        devices[1].left = Some("About 1 h 30 left".into());
        let list = om::reminder_devices(&devices, &om::Settings::default(), 30);
        let note = om::reminder_item(&list, 6.2).unwrap();
        let alert = om::alert_item(&devices[1], om::Alert::Orange, 3.0, 20);
        for (name, items, when, scale) in [
            ("v018-overlay-reminder", vec![note.clone()], om::When::Alert, 1.0f32),
            ("v018-overlay-reminder-150", vec![note.clone()], om::When::Alert, 1.5),
            ("v018-overlay-reminder-and-alert", vec![note.clone(), alert], om::When::Alert, 1.0),
            ("v018-overlay-reminder-always", [vec![note], om::always_items(&devices, &om::Settings::default(), |_| None)].concat(), om::When::Always, 1.0),
        ] {
            let f = od::render(om::Style::Detailed, when, &items, om::Corner::TopLeft, scale, &mut t).unwrap();
            let (w, h) = (f.picture.w + 40, f.picture.h + 40);
            let mut bg = Picture::new(w, h);
            for y in 0..h {
                let k = y as f32 / h as f32;
                let c = [0.12 + 0.55 * k * k, 0.16 + 0.25 * k * k, 0.32 - 0.1 * k];
                for x in 0..w {
                    bg.blend(x, y, c, 1.0);
                }
            }
            for y in 0..f.picture.h {
                for x in 0..f.picture.w {
                    let p = &f.picture.bgra[(y * f.picture.w + x) * 4..][..4];
                    let d = &mut bg.bgra[((y + 20) * w + x + 20) * 4..][..4];
                    let a = p[3] as u32;
                    for i in 0..3 {
                        d[i] = (p[i] as u32 + d[i] as u32 * (255 - a) / 255).min(255) as u8;
                    }
                }
            }
            png(&dir.join(format!("{name}.png")), w, h, &bg.bgra);
        }
    }

    /// The list and the page of a controller that doesn't say its level.
    #[test]
    #[ignore]
    fn pad_previews() {
        let Some(mut t) = FontText::new() else {
            eprintln!("no Inter fonts: set BT_PREVIEW_FONTS");
            return;
        };
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/previews");
        std::fs::create_dir_all(&dir).unwrap();
        for (name, page, dark) in [("pad-list-dark", Page::List, true), ("pad-page-dark", Page::Device("c".into()), true), ("pad-page-light", Page::Device("c".into()), false)] {
            let out = render(&super::tests::silent_pad(false), &Ui { page, ..Ui::default() }, 1280, 820, 1.0, dark, &mut t);
            png(&dir.join(format!("{name}.png")), 1280, 820, &out.picture.bgra);
        }
    }

    /// "Fix a problem": things found, all well, dark and light.
    #[test]
    #[ignore]
    fn fix_previews() {
        let Some(mut t) = FontText::new() else {
            eprintln!("no Inter fonts: set BT_PREVIEW_FONTS");
            return;
        };
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/previews");
        std::fs::create_dir_all(&dir).unwrap();
        let v = sample(Look { tray: TrayStyle::Ring, ..Look::default() });
        let mut fine = v.clone();
        fine.fix.rows.clear();
        fine.fix.answering = vec!["Arctis Nova 5".into(), "PRO Wireless".into(), "Xbox Wireless Controller".into()];
        for (v, name, dark) in [(&v, "fix-dark", true), (&v, "fix-light", false), (&fine, "fix-fine", true)] {
            let ui = Ui { page: Page::Fix, ..Ui::default() };
            let first = render(v, &ui, 1280, 820, 1.0, dark, &mut t);
            let hh = first.content_h.max(820.0) as usize;
            let out = render(v, &ui, 1280, hh, 1.0, dark, &mut t);
            png(&dir.join(format!("{name}.png")), 1280, hh, &out.picture.bgra);
        }
    }

    /// Every page in each other language, wide and at the narrowest window, to see that
    /// the longer words fit (target/previews/fr-*.png…).
    #[test]
    #[ignore]
    fn translated_previews() {
        std::thread::scope(|all| {
            for l in crate::langs::LANGS.iter().skip(1) {
                all.spawn(|| pages_in(l.code));
            }
        });
    }

    /// No text is cut or covers another, in any language, wide or at the
    /// narrowest window, in every state of every page. Inter is a little wider
    /// than Segoe UI: what fits here fits in Windows.
    #[test]
    #[ignore]
    fn translated_texts_fit() {
        if FontText::new().is_none() {
            eprintln!("no Inter fonts: set BT_PREVIEW_FONTS");
            return;
        }
        // A thread for each language: it takes a while.
        let bad: Vec<String> = std::thread::scope(|all| {
            let each: Vec<_> = crate::langs::LANGS.iter().map(|l| all.spawn(|| misfits(l.code))).collect();
            each.into_iter().flat_map(|t| t.join().unwrap()).collect()
        });
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }

    fn misfits(lang: &str) -> std::collections::BTreeSet<String> {
        let mut t = FontText::new().unwrap();
        crate::i18n::speak(lang);
        let mut bad = std::collections::BTreeSet::new();
        for (name, v, page) in every_state() {
            // After Yes too, before and after sharing.
            let mut shares = vec![None];
            if name == "is this level right" {
                shares.extend([None, Some(ask::Shared::GitHub), Some(ask::Shared::Discord)].map(|shared| works(&v, shared)));
            }
            for (share, (w, h)) in shares.iter().flat_map(|s| [(1280, 820), (760, 820), (760, 520)].map(|size| (s, size))) {
                DRAWN.take();
                let ui = Ui { page: page.clone(), works: share.clone(), ..Ui::default() };
                render(&v, &ui, w, h, 1.0, true, &mut t);
                let d = DRAWN.take();
                for (i, (whole, kept, r)) in d.iter().enumerate() {
                    // A device's own name may be cut in its box.
                    if whole != kept && whole != "Xbox Wireless Controller" {
                        bad.insert(format!("{lang} {name} {w}: cut to {kept:?}: {whole:?}"));
                    }
                    if r.x + r.w > w as f32 {
                        bad.insert(format!("{lang} {name} {w}: off the window: {whole:?}"));
                    }
                    if r.x < NAV_W && r.y + r.h > h as f32 {
                        bad.insert(format!("{lang} {name} {w}x{h}: under the window: {whole:?}"));
                    }
                    if r.x + r.w > NAV_W && r.x < NAV_W + PAD - 1.0 {
                        bad.insert(format!("{lang} {name} {w}: over the menu: {whole:?}"));
                    }
                    for (other, _, o) in &d[i + 1..] {
                        let (x, y) = ((r.x + r.w).min(o.x + o.w) - r.x.max(o.x), (r.y + r.h).min(o.y + o.h) - r.y.max(o.y));
                        if x > 3.0 && y > 6.0 {
                            bad.insert(format!("{lang} {name} {w}: {whole:?} is on {other:?}"));
                        }
                    }
                }
            }
        }
        bad
    }

    fn every_state() -> Vec<(&'static str, View, Page)> {
        let mut v = sample(Look { tray: TrayStyle::Ring, ..Look::default() });
        v.look.start_reminder = true;
        v.look.updates = crate::look::Updates::Ask;
        v.overlay.on = true;
        v.overlay.games = vec!["cs2.exe".into(), "eldenring.exe".into()];
        v.ask = ask::sample(&v.devices);
        v.add.found = vec![hm::Found { key: "hid:1b1c:0aff".into(), name: "Gaming KB".into(), sub: trf("{} \u{b7} not known yet", &[&tr("USB receiver")]), kind: Kind::Keyboard, added: false }];
        let mut out = vec![("devices", v.clone(), Page::List), ("ask", v.clone(), Page::Ask), ("alerts", v.clone(), Page::Alerts), ("overlay", v.clone(), Page::Overlay), ("look", v.clone(), Page::Look), ("fix", v.clone(), Page::Fix), ("add", v.clone(), Page::Add)];
        for sort in [crate::look::SortBy::Name, crate::look::SortBy::Mine] {
            let mut s = v.clone();
            s.look.sort = sort;
            out.push(("devices, sorted", s, Page::List));
        }
        for d in &v.devices {
            out.push(("device", v.clone(), Page::Device(d.key.clone())));
        }
        for (name, step) in [("add ready", Step::Ready), ("add listening", Step::Listening { secs_left: 28, caught: 12 }), ("add pick", Step::Pick), ("add saved", Step::Saved)] {
            let mut a = v.clone();
            a.add.target = Some("hid:1b1c:0aff".into());
            a.add.candidates = vec![hm::Candidate { value: 72, title: tr("Changed when it woke up").into(), sub: trf("Seen {}, between {} and {}", &[&trf("{} times", &[&3]), &70, &72]) }];
            a.add.step = step;
            out.push((name, a, Page::Add));
        }
        let mut fresh = v.clone();
        for d in &mut fresh.devices {
            d.health = d.health.as_ref().map(|_| crate::health::Health::default().summary(&d.key, &d.source, v.now, v.tz));
        }
        out.push(("device, new", fresh, Page::Device(hm::SAMPLE_HEADSET.into())));
        for updates in [crate::look::Updates::Off, crate::look::Updates::Ask, crate::look::Updates::Auto] {
            let mut s = v.clone();
            s.look.updates = updates;
            out.push(("settings", s, Page::Settings));
        }
        for update in [hm::UpdateView::Ready("0.18.1".into()), hm::UpdateView::Working("0.18.1".into(), tr("Downloading")), hm::UpdateView::Failed("0.18.1".into(), crate::update::Failure::Mismatch.text())] {
            let mut u = v.clone();
            u.update = update;
            out.push(("devices, update", u.clone(), Page::List));
            out.push(("settings, update", u, Page::Settings));
        }
        let mut listening = v.clone();
        listening.ask.state.listening = Some((18, 40));
        out.push(("ask, listening", listening, Page::Ask));
        let mut un = v.clone();
        let (unread, help) = ask::sample_unread();
        let key = unread[0].key.clone();
        (un.unread, un.help) = (unread, Some(help.clone()));
        out.push(("devices, unread", un.clone(), Page::List));
        out.push(("help", un.clone(), Page::Help(key.clone())));
        un.help = Some(ask::Help { can_scan: true, copied: true, device: un.unread[1].clone(), ..help.clone() });
        out.push(("help, usb", un.clone(), Page::Help(key.clone())));
        un.help = Some(ask::Help { can_scan: true, scanned: true, ..help.clone() });
        out.push(("help, scanned", un.clone(), Page::Help(key.clone())));
        un.help = Some(ask::Help { can_scan: true, listening: Some((18, 40)), ..help });
        out.push(("help, listening", un, Page::Help(key)));
        let (right, page) = unconfirmed(v.clone());
        out.push(("is this level right", right, page));
        for page in [Page::List, Page::Device("c".into())] {
            out.push(("silent controller", super::tests::silent_pad(false), page));
        }
        out
    }

    fn pages_in(lang: &str) {
        let Some(mut t) = FontText::new() else {
            eprintln!("no Inter fonts: set BT_PREVIEW_FONTS");
            return;
        };
        crate::i18n::speak(lang);
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/previews");
        std::fs::create_dir_all(&dir).unwrap();
        let mut v = sample(Look { tray: TrayStyle::Ring, ..Look::default() });
        v.look.start_reminder = true;
        v.look.updates = crate::look::Updates::Ask;
        v.look.language = crate::i18n::Language::Windows;
        v.overlay.on = true;
        v.overlay.games = vec!["cs2.exe".into(), "eldenring.exe".into()];
        v.ask = ask::sample(&v.devices);
        for (page, name) in [
            (Page::List, "devices"),
            (Page::Device(hm::SAMPLE_HEADSET.into()), "device"),
            (Page::Add, "add"),
            (Page::Ask, "ask"),
            (Page::Alerts, "alerts"),
            (Page::Overlay, "overlay"),
            (Page::Look, "look"),
            (Page::Settings, "settings"),
            (Page::Fix, "fix"),
        ] {
            for (w, tag) in [(1280usize, "wide"), (760, "narrow")] {
                let ui = Ui { page: page.clone(), ..Ui::default() };
                let first = render(&v, &ui, w, 820, 1.0, true, &mut t);
                let hh = first.content_h.max(820.0) as usize;
                let out = render(&v, &ui, w, hh, 1.0, true, &mut t);
                png(&dir.join(format!("{lang}-{name}-{tag}.png")), w, hh, &out.picture.bgra);
            }
        }
        let p = panel(&v, None, None, crate::i18n::tr("Updated just now"), 1.0, true, &mut t);
        png(&dir.join(format!("{lang}-panel.png")), p.picture.w, p.picture.h, &p.picture.bgra);
        let mut devices = om::sample_devices();
        devices[0].level = Some(28);
        devices[1].level = Some(9);
        let list = om::reminder_devices(&devices, &om::Settings::default(), 30);
        let mut items = vec![om::reminder_item(&list, 6.2).unwrap(), om::alert_item(&devices[1], om::Alert::Red, 3.0, 20)];
        items.extend(om::always_items(&devices, &om::Settings::default(), |_| None));
        for (style, name) in [(om::Style::Detailed, "detailed"), (om::Style::Minimal, "minimal")] {
            let f = od::render(style, om::When::Always, &items, om::Corner::TopLeft, 1.0, &mut t).unwrap();
            let mut bg = Picture::new(f.picture.w, f.picture.h);
            for y in 0..f.picture.h {
                for x in 0..f.picture.w {
                    bg.blend(x, y, [0.25, 0.3, 0.45], 1.0);
                }
            }
            for i in 0..f.picture.w * f.picture.h {
                let p = &f.picture.bgra[i * 4..][..4];
                let d = &mut bg.bgra[i * 4..][..4];
                let a = p[3] as u32;
                for c in 0..3 {
                    d[c] = (p[c] as u32 + d[c] as u32 * (255 - a) / 255).min(255) as u8;
                }
            }
            png(&dir.join(format!("{lang}-overlay-{name}.png")), f.picture.w, f.picture.h, &bg.bgra);
        }
    }

    /// The headset's page with GG and the dongle compared: same, different, GG closed.
    #[test]
    #[ignore]
    fn check_previews() {
        let Some(mut t) = FontText::new() else {
            eprintln!("no Inter fonts: set BT_PREVIEW_FONTS");
            return;
        };
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/previews");
        std::fs::create_dir_all(&dir).unwrap();
        let base = sample(Look { tray: TrayStyle::Ring, ..Look::default() });
        let gg = |dongle: Option<u8>| Some(crate::hub_model::Check { from: "SteelSeries dongle", level: dongle });
        for (name, source, level, check, dark) in [
            ("check-same-dark", "SteelSeries GG", 68u8, gg(Some(68)), true),
            ("check-differs-dark", "SteelSeries GG", 68, gg(Some(66)), true),
            ("check-gg-closed-dark", "SteelSeries dongle", 68, None, true),
            ("check-same-light", "SteelSeries GG", 68, gg(Some(68)), false),
        ] {
            let mut v = base.clone();
            for d in v.devices.iter_mut().filter(|d| d.key == hm::SAMPLE_HEADSET) {
                d.source = source.into();
                d.level = Some(level);
                d.check = check;
            }
            let ui = Ui { page: Page::Device(hm::SAMPLE_HEADSET.into()), ..Ui::default() };
            let first = render(&v, &ui, 1280, 820, 1.0, dark, &mut t);
            let hh = first.content_h.max(820.0) as usize;
            let out = render(&v, &ui, 1280, hh, 1.0, dark, &mut t);
            png(&dir.join(format!("{name}.png")), 1280, hh, &out.picture.bgra);
        }
    }
}
