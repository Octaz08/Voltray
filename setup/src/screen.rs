//! The setup's screens (Ready, Installing, Done, Up to date, and the ones that
//! say what went wrong), laid out as shapes and lines of text for one scale and
//! theme. Plain Rust, tested on any OS: Windows draws the text, `paint` the shapes.

use crate::i18n::{tr, trf};
use crate::logo;
use crate::release::{progress_text, Version};

/// Client area, in pixels at 100%.
pub const W: f32 = 540.0;
pub const H: f32 = 292.0;
const PAD: f32 = 28.0;
const FOOTER: f32 = 68.0;

#[derive(Debug, Clone, PartialEq)]
pub enum Screen {
    /// `renamed`: Battery Tray, Voltray's old name, is on this PC.
    Ready { autostart: bool, renamed: bool },
    Working { version: Option<Version>, step: Step, got: u64, total: u64 },
    Done { version: Version },
    UpToDate { version: Version },
    Failed(Failure),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Looking,
    Download,
    Check,
    Install,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    /// No answer from GitHub at all.
    Offline,
    /// GitHub answered "not now" (too many requests, or down).
    Busy,
    /// No setup in the latest release that can be checked.
    NoSetup,
    /// The download wasn't the file GitHub listed.
    Mismatch,
    /// The download couldn't be saved.
    Disk,
    /// The setup ran and didn't finish.
    InstallFailed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Hit {
    Autostart,
    Install,
    InstallAgain,
    TryAgain,
    Cancel,
    Close,
    Open,
}

pub type Rgb = [u8; 3];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// Something to draw, in pixels.
#[derive(Debug, Clone, PartialEq)]
pub enum Op {
    /// A rounded rectangle, filled.
    Fill { x: f32, y: f32, w: f32, h: f32, r: f32, c: Rgb },
    /// A rounded rectangle's outline, `width` thick, inside its box.
    Outline { x: f32, y: f32, w: f32, h: f32, r: f32, width: f32, c: Rgb },
    Circle { cx: f32, cy: f32, r: f32, c: Rgb },
    /// Voltray's logo.
    Logo { x: f32, y: f32, side: f32 },
    /// A line with round ends through the points.
    Line { pts: Vec<(f32, f32)>, width: f32, c: Rgb },
    /// One line of text, vertically centred in its box, cut with "…" if too long.
    Text { s: String, x: f32, y: f32, w: f32, h: f32, px: f32, weight: u16, c: Rgb, align: Align },
}

/// Text widths, from the platform's font.
pub trait Measure {
    fn width(&mut self, s: &str, px: f32, weight: u16) -> f32;
}

pub struct Theme {
    pub bg: Rgb,
    pub footer: Rgb,
    pub divider: Rgb,
    pub text: Rgb,
    pub sub: Rgb,
    pub faint: Rgb,
    /// The logo's yellow, as in the app: the main button, the box, the progress.
    pub accent: Rgb,
    pub accent_hover: Rgb,
    pub on_accent: Rgb,
    pub button: Rgb,
    pub button_hover: Rgb,
    pub button_edge: Rgb,
    pub track: Rgb,
    pub good: Rgb,
    pub warn: Rgb,
    pub on_status: Rgb,
    pub box_edge: Rgb,
}

pub const DARK: Theme = Theme {
    bg: [0x20, 0x20, 0x20],
    footer: [0x1a, 0x1a, 0x1a],
    divider: [0x2e, 0x2e, 0x2e],
    text: [0xff, 0xff, 0xff],
    sub: [0xcf, 0xcf, 0xcf],
    faint: [0x9d, 0x9d, 0x9d],
    accent: logo::YELLOW,
    accent_hover: [0xff, 0xe4, 0x5c],
    on_accent: logo::BLACK,
    button: [0x2d, 0x2d, 0x2d],
    button_hover: [0x34, 0x34, 0x34],
    button_edge: [0x3d, 0x3d, 0x3d],
    track: [0x3a, 0x3a, 0x3a],
    good: [0x6c, 0xcb, 0x5f],
    warn: [0xff, 0xa2, 0x1f],
    on_status: [0x10, 0x10, 0x10],
    box_edge: [0x9a, 0x9a, 0x9a],
};

pub const LIGHT: Theme = Theme {
    bg: [0xfb, 0xfb, 0xfb],
    footer: [0xf0, 0xf0, 0xf0],
    divider: [0xe3, 0xe3, 0xe3],
    text: [0x1a, 0x1a, 0x1a],
    sub: [0x50, 0x50, 0x50],
    faint: [0x6b, 0x6b, 0x6b],
    accent: logo::YELLOW,
    accent_hover: [0xf2, 0xcb, 0x00],
    on_accent: logo::BLACK,
    button: [0xff, 0xff, 0xff],
    button_hover: [0xf6, 0xf6, 0xf6],
    button_edge: [0xd4, 0xd4, 0xd4],
    track: [0xd8, 0xd8, 0xd8],
    good: [0x0f, 0x7b, 0x0f],
    warn: [0xd6, 0x7a, 0x00],
    on_status: [0xff, 0xff, 0xff],
    box_edge: [0x86, 0x86, 0x86],
};

#[derive(Debug, Clone, Copy, PartialEq)]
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
    pub w: usize,
    pub h: usize,
    pub ops: Vec<Op>,
    pub hits: Vec<(Rect, Hit)>,
    /// What Enter and Esc do.
    pub enter: Option<Hit>,
    pub escape: Option<Hit>,
}

impl Out {
    pub fn hit(&self, x: f32, y: f32) -> Option<Hit> {
        self.hits.iter().rev().find(|(r, _)| r.contains(x, y)).map(|(_, h)| *h)
    }
}

/// What the screen says: a title, a line or two, and its buttons (the last is the main one).
struct Words {
    title: String,
    body: String,
    note: &'static str,
    status: Option<bool>,
    buttons: Vec<(&'static str, Hit)>,
}

fn words(s: &Screen) -> Words {
    let plain = |title: &str, body: &str| Words {
        title: title.into(),
        body: body.into(),
        note: "",
        status: Some(false),
        buttons: vec![(tr("Close"), Hit::Close), (tr("Try again"), Hit::TryAgain)],
    };
    match s {
        Screen::Ready { renamed, .. } => Words {
            title: if *renamed { tr("Battery Tray is now Voltray") } else { tr("Install Voltray") }.into(),
            body: if *renamed {
                tr("Same app, new name. This puts the latest version in its place, straight from GitHub, and keeps your settings and battery history.")
            } else {
                tr("Battery levels for your wireless gear, on the taskbar. This gets the latest version from GitHub and installs it for you only, with no admin rights.")
            }
            .into(),
            note: tr("GitHub is only contacted when you click Install.\nNothing about you is sent."),
            status: None,
            buttons: vec![(tr("Cancel"), Hit::Cancel), (tr("Install"), Hit::Install)],
        },
        Screen::Working { version, step, got, total } => Words {
            title: match version {
                Some(v) => trf("Installing Voltray {}", &v.to_string()),
                None => tr("Installing Voltray").into(),
            },
            body: match step {
                Step::Looking => tr("Looking for the latest version on GitHub…").into(),
                Step::Download => trf("Downloading from GitHub: {}", &progress_text(tr("{0} of {1} MB"), *got, *total).replace('.', tr("."))),
                Step::Check => tr("Checking the file against GitHub's fingerprint…").into(),
                Step::Install => tr("Putting it in place…").into(),
            },
            note: tr("The file is checked against GitHub's fingerprint\nbefore it runs."),
            status: None,
            // Once the setup runs it can't be stopped halfway.
            buttons: if *step == Step::Install { vec![] } else { vec![(tr("Cancel"), Hit::Cancel)] },
        },
        Screen::Done { version } => Words {
            title: trf("Voltray {} is ready", &version.to_string()),
            body: tr("Its icons appear on the taskbar, one per device. It's in the Start menu, and you can uninstall it from Settings › Apps.").into(),
            note: "",
            status: Some(true),
            buttons: vec![(tr("Close"), Hit::Close), (tr("Open Voltray"), Hit::Open)],
        },
        Screen::UpToDate { version } => Words {
            title: tr("You're up to date").into(),
            body: trf("Voltray {}, the latest version, is already installed.", &version.to_string()),
            note: "",
            status: Some(true),
            buttons: vec![(tr("Install again"), Hit::InstallAgain), (tr("Open Voltray"), Hit::Open)],
        },
        Screen::Failed(Failure::Offline) => plain(tr("Can't reach GitHub"), tr("Check your internet connection, then try again. Nothing was changed on your PC.")),
        Screen::Failed(Failure::Busy) => plain(tr("GitHub asked to wait"), tr("Too many people are asking right now. Try again in a few minutes. Nothing was changed on your PC.")),
        Screen::Failed(Failure::NoSetup) => plain(tr("No setup to install"), tr("GitHub's latest release has no setup that can be checked, so nothing was downloaded. Try again later.")),
        Screen::Failed(Failure::Mismatch) => plain(tr("The download didn't match"), tr("It wasn't the file GitHub listed, so it wasn't run. Nothing was changed on your PC.")),
        Screen::Failed(Failure::Disk) => plain(tr("Couldn't save the download"), tr("Check that your PC has some free space, then try again. Nothing was changed.")),
        Screen::Failed(Failure::InstallFailed) => plain(tr("The install didn't finish"), tr("Voltray may still be running. Quit it from its icon's menu, then try again.")),
    }
}

/// How far the bar is, 0 to 1.
pub fn progress(step: Step, got: u64, total: u64) -> f32 {
    match step {
        Step::Looking => 0.03,
        Step::Download => 0.06 + 0.78 * if total == 0 { 0.0 } else { (got as f32 / total as f32).min(1.0) },
        Step::Check => 0.88,
        Step::Install => 0.95,
    }
}

/// Lines of at most `max` wide, broken where `pieces` says.
pub fn wrap(m: &mut dyn Measure, s: &str, px: f32, weight: u16, max: f32) -> Vec<String> {
    let mut lines = Vec::new();
    for para in s.split('\n') {
        let mut line = String::new();
        for (space, word) in crate::langs::pieces(para) {
            let try_line = if space && !line.is_empty() { format!("{line} {word}") } else { format!("{line}{word}") };
            if !line.is_empty() && m.width(&try_line, px, weight) > max {
                lines.push(std::mem::replace(&mut line, word));
            } else {
                line = try_line;
            }
        }
        lines.push(line);
    }
    lines
}

/// The screen at `scale` (1.0 at 96 dpi), `hover` lit.
pub fn layout(screen: &Screen, scale: f32, t: &Theme, hover: Option<Hit>, m: &mut dyn Measure) -> Out {
    let s = scale;
    let (w, h) = ((W * s).round(), (H * s).round());
    let mut ops = Vec::new();
    let mut hits = Vec::new();
    let wd = words(screen);
    let text = |s_: &str, x: f32, y: f32, w: f32, lh: f32, px: f32, weight: u16, c: Rgb, align: Align| Op::Text {
        s: s_.to_string(),
        x: x * s,
        y: y * s,
        w: w * s,
        h: lh * s,
        px: px * s,
        weight,
        c,
        align,
    };

    // Round shapes are centred on a pixel's middle or edge: the same on every side.
    let half = |v: f32| (v * 2.0).round() / 2.0;

    ops.push(Op::Fill { x: 0.0, y: 0.0, w, h, r: 0.0, c: t.bg });

    // Brand: the logo and the name.
    ops.push(Op::Logo { x: PAD * s, y: 21.0 * s, side: 20.0 * s });
    ops.push(text("Voltray", PAD + 32.0, 20.0, 240.0, 22.0, 15.0, 600, t.text, Align::Left));

    // Title, with a round mark for how it went.
    let mut tx = PAD;
    if let Some(good) = wd.status {
        let (cx, cy, r) = (half((PAD + 18.0) * s), half(78.0 * s), 18.0 * s);
        ops.push(Op::Circle { cx, cy, r, c: if good { t.good } else { t.warn } });
        if good {
            let k = r * 0.5;
            let pts = vec![(cx - k * 0.95, cy + k * 0.05), (cx - k * 0.25, cy + k * 0.72), (cx + k * 0.98, cy - k * 0.62)];
            ops.push(Op::Line { pts, width: 3.2 * s, c: t.on_status });
        } else {
            ops.push(Op::Line { pts: vec![(cx, cy - r * 0.48), (cx, cy + r * 0.12)], width: 3.4 * s, c: t.on_status });
            ops.push(Op::Circle { cx, cy: cy + r * 0.45, r: 2.1 * s, c: t.on_status });
        }
        tx = PAD + 36.0 + 16.0;
    }
    let tw = W - tx - PAD;
    let mut px = 26.0;
    while px > 18.0 && m.width(&wd.title, px * s, 600) > tw * s {
        px -= 1.0;
    }
    ops.push(text(&wd.title, tx, 60.0, tw, 36.0, px, 600, t.text, Align::Left));

    let lines = wrap(m, &wd.body, 14.0 * s, 400, tw * s);
    for (i, l) in lines.iter().take(3).enumerate() {
        ops.push(text(l, tx, 98.0 + 21.0 * i as f32, tw, 21.0, 14.0, 400, t.sub, Align::Left));
    }
    let body_end = 98.0 + 21.0 * lines.len().min(3) as f32;

    match screen {
        Screen::Ready { autostart, .. } => {
            let y = body_end + 22.0;
            let b = 20.0;
            if *autostart {
                ops.push(Op::Fill { x: PAD * s, y: y * s, w: b * s, h: b * s, r: 4.0 * s, c: t.accent });
                let (cx, cy) = ((PAD * s).round() + (b * s).round() / 2.0, (y * s).round() + (b * s).round() / 2.0);
                let pts = vec![(cx - 4.6 * s, cy + 0.2 * s), (cx - 1.4 * s, cy + 3.4 * s), (cx + 4.8 * s, cy - 3.4 * s)];
                ops.push(Op::Line { pts, width: 1.7 * s, c: t.on_accent });
            } else {
                ops.push(Op::Fill { x: PAD * s, y: y * s, w: b * s, h: b * s, r: 4.0 * s, c: t.bg });
                ops.push(Op::Outline { x: PAD * s, y: y * s, w: b * s, h: b * s, r: 4.0 * s, width: s.max(1.0), c: t.box_edge });
            }
            let label = tr("Start with Windows");
            ops.push(text(label, PAD + b + 12.0, y - 2.0, 300.0, b + 4.0, 14.0, 400, t.text, Align::Left));
            let lw = m.width(label, 14.0 * s, 400) / s;
            hits.push((Rect { x: (PAD - 4.0) * s, y: (y - 4.0) * s, w: (b + 12.0 + lw + 12.0) * s, h: (b + 8.0) * s }, Hit::Autostart));
        }
        Screen::Working { step, got, total, .. } => {
            let y = body_end + 22.0;
            let bw = W - 2.0 * PAD;
            ops.push(Op::Fill { x: PAD * s, y: y * s, w: bw * s, h: 4.0 * s, r: 2.0 * s, c: t.track });
            let f = progress(*step, *got, *total);
            ops.push(Op::Fill { x: PAD * s, y: y * s, w: (bw * f).max(4.0) * s, h: 4.0 * s, r: 2.0 * s, c: t.accent });
            let steps = [(tr("Download"), Step::Download, Align::Left), (tr("Check the file"), Step::Check, Align::Center), (tr("Install"), Step::Install, Align::Right)];
            let rank = |st: Step| st as u8;
            for (label, st, align) in steps {
                let c = if rank(st) <= rank(*step) { t.text } else { t.faint };
                let weight = if st == *step { 600 } else { 400 };
                ops.push(text(label, PAD, y + 14.0, bw, 20.0, 13.0, weight, c, align));
            }
        }
        _ => {}
    }

    // Footer: a note on the left, buttons on the right.
    let fy = H - FOOTER;
    ops.push(Op::Fill { x: 0.0, y: fy * s, w, h: h - fy * s, r: 0.0, c: t.footer });
    ops.push(Op::Fill { x: 0.0, y: fy * s, w, h: s.max(1.0).round(), r: 0.0, c: t.divider });
    let (bh, by) = (32.0, fy + (FOOTER - 32.0) / 2.0);
    let mut right = W - 24.0;
    let n = wd.buttons.len();
    let mut left_edge = right;
    for (i, (label, hit)) in wd.buttons.iter().enumerate().rev() {
        let main = i + 1 == n && n > 1;
        let weight = if main { 600 } else { 400 };
        let bw = (m.width(label, 14.0 * s, weight) / s + 48.0).max(96.0).round();
        let x = right - bw;
        let lit = hover == Some(*hit);
        if main {
            ops.push(Op::Fill { x: x * s, y: by * s, w: bw * s, h: bh * s, r: 4.0 * s, c: if lit { t.accent_hover } else { t.accent } });
        } else {
            ops.push(Op::Fill { x: x * s, y: by * s, w: bw * s, h: bh * s, r: 4.0 * s, c: if lit { t.button_hover } else { t.button } });
            ops.push(Op::Outline { x: x * s, y: by * s, w: bw * s, h: bh * s, r: 4.0 * s, width: s.max(1.0), c: t.button_edge });
        }
        ops.push(text(label, x, by, bw, bh, 14.0, weight, if main { t.on_accent } else { t.text }, Align::Center));
        hits.push((Rect { x: x * s, y: by * s, w: bw * s, h: bh * s }, *hit));
        left_edge = x;
        right = x - 8.0;
    }
    if !wd.note.is_empty() {
        let nw = left_edge - 16.0 - PAD;
        let lines: Vec<&str> = wd.note.split('\n').collect();
        let top = fy + (FOOTER - 17.0 * lines.len() as f32) / 2.0;
        for (i, l) in lines.iter().enumerate() {
            ops.push(text(l, PAD, top + 17.0 * i as f32, nw, 17.0, 12.0, 400, t.faint, Align::Left));
        }
    }

    let main = wd.buttons.last().map(|b| b.1);
    let escape = wd.buttons.iter().map(|b| b.1).find(|h| matches!(h, Hit::Cancel | Hit::Close));
    let escape = escape.or(if wd.buttons.is_empty() { None } else { Some(Hit::Close) });
    Out { w: w as usize, h: h as usize, ops, hits, enter: main, escape }
}

// ---------------------------------------------------------------- shapes

/// A box in whole pixels, so its straight sides are sharp at every scale.
fn snap(x: f32, y: f32, w: f32, h: f32) -> (f32, f32, f32, f32) {
    let len = |v: f32| if v > 0.0 { v.round().max(1.0) } else { v };
    (x.round(), y.round(), len(w), len(h))
}

/// Paints the shapes (not the text) into `px`, opaque BGRA rows top to bottom.
pub fn paint(out: &Out, px: &mut [u8]) {
    let (w, h) = (out.w, out.h);
    for op in &out.ops {
        match op {
            Op::Fill { x, y, w: bw, h: bh, r, c } => {
                let ((x, y, bw, bh), r) = (snap(*x, *y, *bw, *bh), *r);
                cover(px, w, h, x, y, x + bw, y + bh, *c, |px_, py_| rrect(px_, py_, x, y, bw, bh, r));
            }
            Op::Outline { x, y, w: bw, h: bh, r, width, c } => {
                let ((x, y, bw, bh), r, lw) = (snap(*x, *y, *bw, *bh), *r, width.round().max(1.0));
                cover(px, w, h, x, y, x + bw, y + bh, *c, |px_, py_| {
                    rrect(px_, py_, x, y, bw, bh, r) - rrect(px_, py_, x + lw, y + lw, bw - 2.0 * lw, bh - 2.0 * lw, (r - lw).max(0.0))
                });
            }
            Op::Circle { cx, cy, r, c } => {
                let (cx, cy, r) = (*cx, *cy, *r);
                cover(px, w, h, cx - r, cy - r, cx + r, cy + r, *c, |px_, py_| (r - ((px_ - cx).hypot(py_ - cy)) + 0.5).clamp(0.0, 1.0));
            }
            Op::Logo { x, y, side } => {
                let (x, y, side, _) = snap(*x, *y, *side, *side);
                cover(px, w, h, x, y, x + side, y + side, logo::YELLOW, |px_, py_| rrect(px_, py_, x, y, side, side, side * logo::CORNER));
                cover(px, w, h, x, y, x + side, y + side, logo::BLACK, |px_, py_| logo::mark(px_, py_, x, y, side));
            }
            Op::Line { pts, width, c } => {
                let half = width / 2.0;
                let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
                for &(x, y) in pts {
                    x0 = x0.min(x - half);
                    y0 = y0.min(y - half);
                    x1 = x1.max(x + half);
                    y1 = y1.max(y + half);
                }
                cover(px, w, h, x0, y0, x1, y1, *c, |px_, py_| {
                    let d = pts.windows(2).map(|p| seg_dist(px_, py_, p[0], p[1])).fold(f32::MAX, f32::min);
                    (half - d + 0.5).clamp(0.0, 1.0)
                });
            }
            Op::Text { .. } => {}
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn cover(px: &mut [u8], w: usize, h: usize, x0: f32, y0: f32, x1: f32, y1: f32, c: Rgb, alpha: impl Fn(f32, f32) -> f32) {
    let (xa, ya) = ((x0.floor().max(0.0)) as usize, (y0.floor().max(0.0)) as usize);
    let (xb, yb) = ((x1.ceil().max(0.0) as usize).min(w), (y1.ceil().max(0.0) as usize).min(h));
    for y in ya..yb {
        for x in xa..xb {
            let a = alpha(x as f32 + 0.5, y as f32 + 0.5).clamp(0.0, 1.0);
            if a <= 0.0 {
                continue;
            }
            let i = (y * w + x) * 4;
            for (k, ch) in [2usize, 1, 0].into_iter().enumerate() {
                let under = px[i + k] as f32;
                px[i + k] = (c[ch] as f32 * a + under * (1.0 - a) + 0.5) as u8;
            }
            px[i + 3] = 255;
        }
    }
}

/// How much of the pixel at (px, py) a rounded rectangle covers, 0 to 1.
fn rrect(px: f32, py: f32, x: f32, y: f32, w: f32, h: f32, r: f32) -> f32 {
    if w <= 0.0 || h <= 0.0 {
        return 0.0;
    }
    let r = r.min(w / 2.0).min(h / 2.0);
    let (cx, cy) = (x + w / 2.0, y + h / 2.0);
    let qx = (px - cx).abs() - (w / 2.0 - r);
    let qy = (py - cy).abs() - (h / 2.0 - r);
    let outside = qx.max(0.0).hypot(qy.max(0.0));
    let d = outside + qx.max(qy).min(0.0) - r;
    (0.5 - d).clamp(0.0, 1.0)
}

fn seg_dist(px: f32, py: f32, a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len2 = dx * dx + dy * dy;
    let t = if len2 == 0.0 { 0.0 } else { (((px - a.0) * dx + (py - a.1) * dy) / len2).clamp(0.0, 1.0) };
    (px - (a.0 + t * dx)).hypot(py - (a.1 + t * dy))
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// Segoe UI's average width, near enough for layout tests.
    pub struct Approx;
    impl Measure for Approx {
        fn width(&mut self, s: &str, px: f32, weight: u16) -> f32 {
            // Chinese characters are square: twice a letter.
            let n: usize = s.chars().map(|c| if c >= '\u{2e80}' { 2 } else { 1 }).sum();
            n as f32 * px * if weight >= 600 { 0.56 } else { 0.5 }
        }
    }

    fn all() -> Vec<Screen> {
        let v = Version(0, 17, 0);
        let mut v_ = vec![
            Screen::Ready { autostart: true, renamed: false },
            Screen::Ready { autostart: false, renamed: false },
            Screen::Ready { autostart: true, renamed: true },
            Screen::Working { version: None, step: Step::Looking, got: 0, total: 0 },
            Screen::Working { version: Some(v), step: Step::Download, got: 600_000, total: 1_000_000 },
            Screen::Working { version: Some(v), step: Step::Check, got: 1, total: 1 },
            Screen::Working { version: Some(v), step: Step::Install, got: 1, total: 1 },
            Screen::Done { version: v },
            Screen::UpToDate { version: v },
        ];
        for f in [Failure::Offline, Failure::Busy, Failure::NoSetup, Failure::Mismatch, Failure::Disk, Failure::InstallFailed] {
            v_.push(Screen::Failed(f));
        }
        v_
    }

    fn texts(o: &Out) -> Vec<String> {
        o.ops.iter().filter_map(|op| if let Op::Text { s, .. } = op { Some(s.clone()) } else { None }).collect()
    }

    #[test]
    fn every_screen_fits_and_has_a_way_out() {
        for (lang, scale) in (0..crate::langs::LANGS.len()).flat_map(|l| [1.0, 1.25, 1.5, 2.0].map(|s| (l, s))) {
            crate::i18n::set(lang);
            for sc in all() {
                let o = layout(&sc, scale, &DARK, None, &mut Approx);
                // The body has three lines, and every label its room (`Approx`
                // is a little wide for small text).
                let body = wrap(&mut Approx, &words(&sc).body, 14.0 * scale, 400, (W - PAD * 2.0 - if words(&sc).status.is_some() { 52.0 } else { 0.0 }) * scale);
                assert!(body.len() <= 3, "too long: {body:?}");
                for op in &o.ops {
                    if let Op::Text { s, w, px, weight, .. } = op {
                        assert!(Approx.width(s, *px, *weight) <= w * 1.1, "too long: {s}");
                    }
                }
                assert_eq!((o.w, o.h), ((W * scale).round() as usize, (H * scale).round() as usize));
                for op in &o.ops {
                    if let Op::Text { s, x, y, w, h, .. } = op {
                        assert!(*x >= 0.0 && *y >= 0.0 && x + w <= o.w as f32 + 0.5 && y + h <= o.h as f32 + 0.5, "{s} off the window in {sc:?}");
                    }
                }
                for (r, hit) in &o.hits {
                    assert!(r.x >= 0.0 && r.x + r.w <= o.w as f32 + 0.5 && r.y + r.h <= o.h as f32 + 0.5, "{hit:?} off the window");
                }
                let installing = matches!(sc, Screen::Working { step: Step::Install, .. });
                assert_eq!(o.escape.is_none(), installing, "{sc:?}");
            }
        }
    }

    #[test]
    fn buttons_do_what_they_say() {
        let o = layout(&Screen::Ready { autostart: true, renamed: false }, 1.0, &DARK, None, &mut Approx);
        assert_eq!(o.enter, Some(Hit::Install));
        assert_eq!(o.escape, Some(Hit::Cancel));
        let hits: Vec<Hit> = o.hits.iter().map(|h| h.1).collect();
        assert!(hits.contains(&Hit::Autostart) && hits.contains(&Hit::Install) && hits.contains(&Hit::Cancel));
        let (r, _) = o.hits.iter().find(|h| h.1 == Hit::Install).unwrap();
        assert_eq!(o.hit(r.x + 2.0, r.y + 2.0), Some(Hit::Install));
        assert_eq!(o.hit(1.0, 1.0), None);

        let o = layout(&Screen::UpToDate { version: Version(0, 17, 0) }, 1.0, &DARK, None, &mut Approx);
        assert_eq!(o.enter, Some(Hit::Open));
        assert!(o.hits.iter().any(|h| h.1 == Hit::InstallAgain));

        let o = layout(&Screen::Failed(Failure::Offline), 1.0, &DARK, None, &mut Approx);
        assert_eq!((o.enter, o.escape), (Some(Hit::TryAgain), Some(Hit::Close)));
        assert!(texts(&o).contains(&"Can't reach GitHub".to_string()));

        let o = layout(&Screen::Working { version: Some(Version(0, 17, 0)), step: Step::Install, got: 0, total: 0 }, 1.0, &DARK, None, &mut Approx);
        assert!(o.hits.is_empty(), "nothing to click while the setup runs");
    }

    #[test]
    fn working_screen_says_how_far() {
        let o = layout(&Screen::Working { version: Some(Version(0, 17, 0)), step: Step::Download, got: 600_000, total: 1_038_902 }, 1.0, &DARK, None, &mut Approx);
        let t = texts(&o);
        assert!(t.contains(&"Installing Voltray 0.17.0".to_string()));
        assert!(t.contains(&"Downloading from GitHub: 0.6 of 1.0 MB".to_string()));
        assert!(progress(Step::Looking, 0, 0) < progress(Step::Download, 0, 10));
        assert!(progress(Step::Download, 10, 10) < progress(Step::Check, 0, 0));
        assert!(progress(Step::Check, 0, 0) < progress(Step::Install, 0, 0));
    }

    #[test]
    fn long_text_wraps_and_long_titles_shrink() {
        let lines = wrap(&mut Approx, "one two three four five six", 10.0, 400, 60.0);
        assert!(lines.len() > 1 && lines.iter().all(|l| Approx.width(l, 10.0, 400) <= 60.0));
        let o = layout(&Screen::Done { version: Version(10, 100, 100) }, 1.0, &DARK, None, &mut Approx);
        let title = o.ops.iter().find_map(|op| if let Op::Text { s, px, w, .. } = op { s.ends_with("is ready").then_some((*px, *w, s.clone())) } else { None }).unwrap();
        assert!(Approx.width(&title.2, title.0, 600) <= title.1 + 0.5);
    }

    #[test]
    fn shapes_paint_inside_the_picture() {
        for sc in all() {
            let o = layout(&sc, 1.5, &LIGHT, Some(Hit::Install), &mut Approx);
            let mut px = vec![0u8; o.w * o.h * 4];
            paint(&o, &mut px);
            assert!(px.chunks(4).all(|p| p[3] == 255), "every pixel opaque");
        }
        // A filled circle covers its middle, not its corners.
        let o = Out { w: 20, h: 20, ops: vec![Op::Circle { cx: 10.0, cy: 10.0, r: 6.0, c: [255, 0, 0] }], hits: vec![], enter: None, escape: None };
        let mut px = vec![0u8; 20 * 20 * 4];
        paint(&o, &mut px);
        assert_eq!(&px[(10 * 20 + 10) * 4..][..3], &[0, 0, 255]);
        assert_eq!(&px[..3], &[0, 0, 0]);
    }
}

/// `cargo test previews -- --ignored`: every screen as a PNG in target/previews,
/// with Inter standing in for Segoe UI.
#[cfg(test)]
mod previews {
    use super::*;
    use ab_glyph::{Font, FontVec, PxScale, ScaleFont};

    struct Fonts(Vec<(u16, FontVec)>);

    impl Fonts {
        fn new() -> Option<Fonts> {
            let dir = std::env::var("BT_PREVIEW_FONTS").unwrap_or_else(|_| "/usr/share/fonts/opentype/inter".into());
            let mut v = Vec::new();
            for (w, f) in [(400u16, "Inter-Regular.otf"), (600, "Inter-SemiBold.otf")] {
                v.push((w, FontVec::try_from_vec(std::fs::read(std::path::Path::new(&dir).join(f)).ok()?).ok()?));
            }
            Some(Fonts(v))
        }
        fn font(&self, weight: u16) -> &FontVec {
            &self.0.iter().find(|f| f.0 >= weight).unwrap_or(&self.0[0]).1
        }
    }

    impl Measure for Fonts {
        fn width(&mut self, s: &str, px: f32, weight: u16) -> f32 {
            let f = self.font(weight).as_scaled(PxScale::from(px));
            s.chars().map(|c| f.h_advance(f.glyph_id(c))).sum()
        }
    }

    fn draw_text(fonts: &Fonts, out: &Out, px: &mut [u8]) {
        for op in &out.ops {
            let Op::Text { s, x, y, w, h, px: size, weight, c, align } = op else { continue };
            let font = fonts.font(*weight);
            let sf = font.as_scaled(PxScale::from(*size));
            let tw: f32 = s.chars().map(|ch| sf.h_advance(sf.glyph_id(ch))).sum();
            let mut pen = match align {
                Align::Left => *x,
                Align::Center => x + (w - tw) / 2.0,
                Align::Right => x + w - tw,
            };
            let base = y + (h - (sf.ascent() - sf.descent())) / 2.0 + sf.ascent();
            for ch in s.chars() {
                let id = sf.glyph_id(ch);
                let g = id.with_scale_and_position(PxScale::from(*size), ab_glyph::point(pen, base));
                pen += sf.h_advance(id);
                if let Some(o) = font.outline_glyph(g) {
                    let b = o.px_bounds();
                    o.draw(|gx, gy, a| {
                        let (px_, py_) = (b.min.x as i32 + gx as i32, b.min.y as i32 + gy as i32);
                        if px_ < 0 || py_ < 0 || px_ as usize >= out.w || py_ as usize >= out.h {
                            return;
                        }
                        let i = (py_ as usize * out.w + px_ as usize) * 4;
                        for (k, chn) in [2usize, 1, 0].into_iter().enumerate() {
                            px[i + k] = (c[chn] as f32 * a + px[i + k] as f32 * (1.0 - a)) as u8;
                        }
                    });
                }
            }
        }
    }

    #[test]
    #[ignore]
    fn previews() {
        let Some(mut fonts) = Fonts::new() else { return };
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/previews");
        std::fs::create_dir_all(&dir).unwrap();
        let v = Version(0, 19, 0);
        let screens = [
            ("1-ready", Screen::Ready { autostart: true, renamed: false }),
            ("1-ready-renamed", Screen::Ready { autostart: true, renamed: true }),
            ("2-downloading", Screen::Working { version: Some(v), step: Step::Download, got: 600_000, total: 1_038_902 }),
            ("3-done", Screen::Done { version: v }),
            ("4-up-to-date", Screen::UpToDate { version: v }),
            ("5-offline", Screen::Failed(Failure::Offline)),
            ("6-installing", Screen::Working { version: Some(v), step: Step::Install, got: 1, total: 1 }),
        ];
        for (name, sc) in &screens {
            for (tn, t) in [("dark", &DARK), ("light", &LIGHT)] {
                let o = layout(sc, 2.0, t, None, &mut fonts);
                let mut px = vec![0u8; o.w * o.h * 4];
                paint(&o, &mut px);
                draw_text(&fonts, &o, &mut px);
                let rgb: Vec<u8> = px.chunks(4).flat_map(|p| [p[2], p[1], p[0]]).collect();
                let file = std::fs::File::create(dir.join(format!("{name}-{tn}.png"))).unwrap();
                let mut enc = png::Encoder::new(std::io::BufWriter::new(file), o.w as u32, o.h as u32);
                enc.set_color(png::ColorType::Rgb);
                enc.set_depth(png::BitDepth::Eight);
                enc.write_header().unwrap().write_image_data(&rgb).unwrap();
            }
        }
    }
}
