//! The click panel: a small rounded popup above the tray, in the Windows 11
//! style, with every device (level, bar, state), one tip, and buttons for the
//! main window and its settings. Opens on a left click on any Voltray
//! icon, closes when it loses focus or on Esc. Drawn by hub_draw.rs; where it
//! goes is decided in panel_model.rs.

use crate::a11y::{self, Dir, Node};
use crate::hub_draw::{self as hd, PanelHit, Rect};
use crate::hub_model::View;
use crate::msaa::{self, Item};
use crate::overlay::GdiText;
use crate::overlay_draw::Picture;
use crate::panel_model as pm;
use crate::winutil::wide;
use std::cell::{Cell, RefCell};
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::WM_MOUSELEAVE;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, VK_DOWN, VK_ESCAPE, VK_LEFT, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// Posted to the tray window when a panel button or row is clicked (wParam = action).
pub const WM_PANEL: u32 = WM_APP + 4;
/// Open the main window.
pub const ACTION_OPEN: usize = 3;
/// Open the main window on the clicked row's device (see `take_clicked`).
pub const ACTION_DEVICE: usize = 4;
/// Open the main window on its settings.
pub const ACTION_SETTINGS: usize = 5;

/// A screen reader pressed item wParam.
const WM_ASKED: u32 = WM_APP + 1;
const CLASS: &str = "VoltrayPanel";
const TIMER_TICK: usize = 1;

struct Panel {
    hwnd: HWND,
    owner: HWND,
    view: View,
    hover: Option<PanelHit>,
    scale: f32,
    dark: bool,
    updated: Instant,
    anchor: (i32, i32),
    text: GdiText,
    picture: Picture,
    hits: Vec<(Rect, PanelHit)>,
    tracking: bool,
    /// What's on it, for the keyboard and screen readers, and where the keyboard is.
    nodes: Vec<Node<PanelHit>>,
    focus: Option<PanelHit>,
}

thread_local! {
    static PANEL: RefCell<Option<Panel>> = const { RefCell::new(None) };
    static CLOSED_AT: Cell<Option<Instant>> = const { Cell::new(None) };
    /// The device whose row was clicked.
    static CLICKED: RefCell<Option<String>> = const { RefCell::new(None) };
}

pub fn is_open() -> bool {
    PANEL.with(|p| p.borrow().is_some())
}

/// The device whose row was clicked (for ACTION_DEVICE).
pub fn take_clicked() -> Option<String> {
    CLICKED.with(|c| c.borrow_mut().take())
}

/// Open the panel, or close it if it is open. A click on the tray icon while
/// the panel is open first closes it (it loses focus), so a click that comes
/// right after that close doesn't open it again.
pub fn toggle(owner: HWND, anchor: (i32, i32), view: View, dark: bool, updated: Instant) {
    if is_open() {
        close();
        return;
    }
    if CLOSED_AT.with(|c| c.get()).is_some_and(|t| t.elapsed() < Duration::from_millis(300)) {
        return;
    }
    unsafe { open(owner, anchor, view, dark, updated) };
}

/// New readings while the panel is open.
pub fn update(view: View, updated: Instant) {
    let moved = PANEL.with(|p| {
        let mut p = p.borrow_mut();
        let panel = p.as_mut()?;
        panel.view = view;
        panel.updated = updated;
        let h = panel.picture.h;
        panel.draw();
        unsafe { InvalidateRect(panel.hwnd, null(), 0) };
        (panel.picture.h != h).then_some((panel.hwnd, panel.anchor))
    });
    if let Some((hwnd, anchor)) = moved {
        unsafe { position(hwnd, anchor) };
    }
}

pub fn close() {
    let hwnd = PANEL.with(|p| p.borrow().as_ref().map(|p| p.hwnd));
    if let Some(h) = hwnd {
        unsafe { DestroyWindow(h) };
    }
}

fn updated_text(t: Instant) -> String {
    let s = t.elapsed().as_secs();
    if s < 60 {
        crate::i18n::tr("Updated just now").to_string()
    } else if s < 3600 {
        crate::i18n::trf("Updated {} min ago", &[&(s / 60)])
    } else {
        crate::i18n::tr("Updated over an hour ago").to_string()
    }
}

impl Panel {
    fn draw(&mut self) {
        let out = hd::panel(&self.view, self.hover.as_ref(), self.focus.as_ref(), &updated_text(self.updated), self.scale, self.dark, &mut self.text);
        self.picture = out.picture;
        self.hits = out.hits;
        self.nodes = out.nodes;
    }

    fn focused(&self) -> Option<usize> {
        self.nodes.iter().position(|n| n.hit.is_some() && n.hit == self.focus)
    }
}

/// Open what was clicked, or pressed from the keyboard.
unsafe fn press(hit: PanelHit) {
    let Some(owner) = PANEL.with(|p| p.borrow().as_ref().map(|p| p.owner)) else { return };
    let action = match hit {
        PanelHit::Row(key) => {
            CLICKED.with(|c| *c.borrow_mut() = Some(key));
            ACTION_DEVICE
        }
        PanelHit::Open => ACTION_OPEN,
        PanelHit::Settings => ACTION_SETTINGS,
    };
    close();
    PostMessageW(owner, WM_PANEL, action, 0);
}

/// Tab and the arrows move, Enter and Space open, Esc closes.
unsafe fn key(hwnd: HWND, vk: u16) {
    if vk == VK_ESCAPE {
        close();
        return;
    }
    let back = GetKeyState(VK_SHIFT as i32) < 0;
    let mut open = None;
    let moved = PANEL.with(|p| {
        let mut p = p.borrow_mut();
        let panel = p.as_mut()?;
        let at = panel.focused();
        let toward = |dir| match at {
            Some(i) => a11y::toward(&panel.nodes, i, dir),
            None => a11y::step(&panel.nodes, None, dir == Dir::Up),
        };
        let to = match vk {
            VK_TAB => a11y::step(&panel.nodes, at, back),
            VK_UP => toward(Dir::Up),
            VK_DOWN => toward(Dir::Down),
            VK_LEFT => toward(Dir::Left),
            VK_RIGHT => toward(Dir::Right),
            VK_RETURN | VK_SPACE => {
                open = panel.focus.clone();
                None
            }
            _ => None,
        }?;
        panel.focus = panel.nodes[to].hit.clone();
        panel.draw();
        Some(to)
    });
    if let Some(i) = moved {
        InvalidateRect(hwnd, null(), 0);
        msaa::focused(hwnd, i);
    }
    if let Some(hit) = open {
        press(hit);
    }
}

fn read<R>(f: impl FnOnce(&Panel) -> R) -> Option<R> {
    PANEL.with(|p| p.try_borrow().ok().and_then(|p| p.as_ref().map(f)))
}

/// The panel for a screen reader.
const READER: msaa::Source = msaa::Source {
    count: || read(|p| p.nodes.len()).unwrap_or(0),
    item: |i| read(|p| p.nodes.get(i).map(Item::from)).flatten(),
    focus: || read(|p| p.focused()).flatten(),
    act: |i| {
        read(|p| unsafe { PostMessageW(p.hwnd, WM_ASKED, i, 0) });
    },
};

unsafe fn register_class() {
    let hinstance = GetModuleHandleW(null());
    let class = wide(CLASS);
    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style: CS_DROPSHADOW,
        lpfnWndProc: Some(wndproc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hinstance,
        hIcon: null_mut(),
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        hbrBackground: null_mut(),
        lpszMenuName: null(),
        lpszClassName: class.as_ptr(),
        hIconSm: null_mut(),
    };
    RegisterClassExW(&wc); // fails harmlessly when already registered
}

unsafe fn open(owner: HWND, anchor: (i32, i32), view: View, dark: bool, updated: Instant) {
    register_class();
    let class = wide(CLASS);
    let title = wide("Voltray");
    let hwnd = CreateWindowExW(
        WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
        class.as_ptr(),
        title.as_ptr(),
        WS_POPUP,
        anchor.0,
        anchor.1,
        1,
        1,
        owner,
        null_mut(),
        GetModuleHandleW(null()),
        null(),
    );
    if hwnd.is_null() {
        return;
    }
    // Rounded corners and a dark frame where Windows 11 offers them.
    let round: i32 = DWMWCP_ROUND;
    DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE as u32, &round as *const i32 as *const _, 4);
    let dark_mode: i32 = dark as i32;
    DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE as u32, &dark_mode as *const i32 as *const _, 4);

    let scale = GetDpiForWindow(hwnd).max(96) as f32 / 96.0;
    let mut panel = Panel {
        hwnd,
        owner,
        view,
        hover: None,
        scale,
        dark,
        updated,
        anchor,
        text: GdiText::opaque(scale),
        picture: Picture::new(1, 1),
        hits: Vec::new(),
        tracking: false,
        nodes: Vec::new(),
        focus: None,
    };
    panel.draw();
    PANEL.with(|p| *p.borrow_mut() = Some(panel));
    position(hwnd, anchor);
    ShowWindow(hwnd, SW_SHOW);
    SetForegroundWindow(hwnd);
    SetTimer(hwnd, TIMER_TICK, 5000, None);
}

/// Size the window for its picture and put it next to the taskbar.
unsafe fn position(hwnd: HWND, anchor: (i32, i32)) {
    let Some((scale, w, h)) = PANEL.with(|p| p.borrow().as_ref().map(|p| (p.scale, p.picture.w as i32, p.picture.h as i32))) else { return };
    let mon = MonitorFromPoint(POINT { x: anchor.0, y: anchor.1 }, MONITOR_DEFAULTTONEAREST);
    let mut mi: MONITORINFO = std::mem::zeroed();
    mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    GetMonitorInfoW(mon, &mut mi);
    let wk = mi.rcWork;
    let (x, y) = pm::place(anchor, (wk.left, wk.top, wk.right, wk.bottom), (w, h), (12.0 * scale).round() as i32);
    SetWindowPos(hwnd, HWND_TOPMOST, x, y, w, h, SWP_NOACTIVATE);
}

unsafe fn blit(dc: HDC, pic: &Picture) {
    let mut bi: BITMAPINFO = std::mem::zeroed();
    bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    bi.bmiHeader.biWidth = pic.w as i32;
    bi.bmiHeader.biHeight = -(pic.h as i32);
    bi.bmiHeader.biPlanes = 1;
    bi.bmiHeader.biBitCount = 32;
    bi.bmiHeader.biCompression = BI_RGB;
    SetDIBitsToDevice(dc, 0, 0, pic.w as u32, pic.h as u32, 0, 0, 0, pic.h as u32, pic.bgra.as_ptr() as *const _, &bi, DIB_RGB_COLORS);
}

fn lparam_xy(lp: LPARAM) -> (f32, f32) {
    ((lp & 0xffff) as i16 as f32, ((lp >> 16) & 0xffff) as i16 as f32)
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let dc = BeginPaint(hwnd, &mut ps);
            PANEL.with(|p| {
                if let Ok(p) = p.try_borrow() {
                    if let Some(panel) = p.as_ref() {
                        blit(dc, &panel.picture);
                    }
                }
            });
            EndPaint(hwnd, &ps);
            0
        }
        WM_ERASEBKGND => 1,
        WM_MOUSEMOVE => {
            let (x, y) = lparam_xy(lp);
            PANEL.with(|p| {
                let mut p = p.borrow_mut();
                let Some(panel) = p.as_mut() else { return };
                let hit = hd::panel_hit_at(&panel.hits, x, y);
                if hit != panel.hover {
                    panel.hover = hit;
                    panel.draw();
                    InvalidateRect(hwnd, null(), 0);
                }
                if !panel.tracking {
                    let mut tme = TRACKMOUSEEVENT {
                        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    TrackMouseEvent(&mut tme);
                    panel.tracking = true;
                }
            });
            0
        }
        WM_SETCURSOR => {
            let hand = (lp & 0xffff) as u32 == HTCLIENT && PANEL.with(|p| p.borrow().as_ref().is_some_and(|p| p.hover.is_some()));
            if hand {
                SetCursor(LoadCursorW(null_mut(), IDC_HAND));
                return 1;
            }
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        WM_MOUSELEAVE => {
            PANEL.with(|p| {
                if let Some(panel) = p.borrow_mut().as_mut() {
                    panel.tracking = false;
                    if panel.hover.take().is_some() {
                        panel.draw();
                        InvalidateRect(hwnd, null(), 0);
                    }
                }
            });
            0
        }
        WM_LBUTTONUP => {
            let (x, y) = lparam_xy(lp);
            let hit = PANEL.with(|p| p.borrow().as_ref().and_then(|panel| hd::panel_hit_at(&panel.hits, x, y)));
            if let Some(hit) = hit {
                press(hit);
            }
            0
        }
        WM_KEYDOWN => {
            key(hwnd, wp as u16);
            0
        }
        WM_GETOBJECT => match msaa::answer(hwnd, wp, lp, READER) {
            Some(r) => r,
            None => DefWindowProcW(hwnd, msg, wp, lp),
        },
        WM_ASKED => {
            if let Some(hit) = PANEL.with(|p| p.borrow().as_ref().and_then(|p| p.nodes.get(wp)?.hit.clone())) {
                press(hit);
            }
            0
        }
        WM_ACTIVATE => {
            if (wp & 0xffff) as u32 == WA_INACTIVE {
                CLOSED_AT.with(|c| c.set(Some(Instant::now())));
                // Not now: closing it while Windows moves to the window that
                // was clicked would swallow that click.
                PostMessageW(hwnd, WM_CLOSE, 0, 0);
            }
            0
        }
        WM_TIMER if wp == TIMER_TICK => {
            // "Updated 2 min ago"
            PANEL.with(|p| {
                if let Some(panel) = p.borrow_mut().as_mut() {
                    panel.draw();
                }
            });
            InvalidateRect(hwnd, null(), 0);
            0
        }
        WM_DPICHANGED => {
            let dpi = ((wp >> 16) & 0xffff) as u32;
            let anchor = PANEL.with(|p| {
                let mut p = p.borrow_mut();
                let panel = p.as_mut()?;
                panel.scale = dpi.max(96) as f32 / 96.0;
                panel.text.clear();
                panel.text = GdiText::opaque(panel.scale);
                panel.draw();
                Some(panel.anchor)
            });
            if let Some(a) = anchor {
                position(hwnd, a);
            }
            InvalidateRect(hwnd, null(), 0);
            0
        }
        WM_DESTROY => {
            KillTimer(hwnd, TIMER_TICK);
            PANEL.with(|p| {
                if let Some(mut panel) = p.borrow_mut().take() {
                    panel.text.clear();
                }
            });
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

/// The first face in `faces` that Windows has (it substitutes silently
/// otherwise, so check the name it actually used).
pub(crate) unsafe fn font_with(faces: &[&str], height: i32, weight: i32, quality: u32) -> HFONT {
    let dc = GetDC(null_mut());
    for (i, face) in faces.iter().enumerate() {
        let w = wide(face);
        let f = CreateFontW(
            height,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            OUT_DEFAULT_PRECIS as u32,
            CLIP_DEFAULT_PRECIS as u32,
            quality,
            (DEFAULT_PITCH | FF_DONTCARE) as u32,
            w.as_ptr(),
        );
        if i + 1 == faces.len() {
            ReleaseDC(null_mut(), dc);
            return f;
        }
        let old = SelectObject(dc, f);
        let mut buf = [0u16; 64];
        let n = GetTextFaceW(dc, buf.len() as i32, buf.as_mut_ptr());
        SelectObject(dc, old);
        let got = String::from_utf16_lossy(&buf[..(n.max(1) - 1) as usize]);
        if got.eq_ignore_ascii_case(face) {
            ReleaseDC(null_mut(), dc);
            return f;
        }
        DeleteObject(f);
    }
    ReleaseDC(null_mut(), dc);
    null_mut()
}

/// `--snapshot DIR`: the panel with sample devices, dark and light, detailed
/// and compact, at 100% and 125% (or `percent`), with Windows' own fonts.
pub fn snapshot(dir: &std::path::Path, percent: Option<u32>) -> String {
    use crate::hub_model::AddView;
    use crate::look::{Look, PanelStyle};
    use crate::prefs::Defaults;
    let mut out = String::new();
    if let Err(e) = std::fs::create_dir_all(dir) {
        return format!("cannot create {}: {e}\n", dir.display());
    }
    let now = crate::history::now_min();
    let defaults = Defaults { warn: 20, low_alerts: true, charged_alerts: false };
    let mut view = View {
        devices: crate::hub_model::sample_devices(now),
        now,
        tz: crate::winutil::tz_offset_min(),
        updated_secs: 5,
        look: Look::default(),
        defaults,
        autostart: true,
        overlay: Default::default(),
        add: AddView::default(),
        ask: Default::default(),
        unread: Vec::new(),
        polled: true,
        help: None,
        update: crate::hub_model::UpdateView::None,
        show: [true; crate::model::Kind::ALL.len()],
        hide_offline: true,
        fix: Default::default(),
    };
    for (name, dark, usual, compact, hover) in [
        ("panel-dark", true, 100u32, false, None),
        ("panel-dark-hover", true, 125, false, Some(PanelHit::Row(crate::hub_model::SAMPLE_HEADSET.into()))),
        ("panel-light", false, 100, false, Some(PanelHit::Open)),
        ("panel-compact-dark", true, 100, true, None),
    ] {
        let percent = percent.unwrap_or(usual);
        let (name, scale) = (&format!("{name}-{percent}.bmp"), percent as f32 / 100.0);
        view.look.panel = if compact { PanelStyle::Compact } else { PanelStyle::Detailed };
        let mut text = GdiText::opaque(scale);
        let p = hd::panel(&view, hover.as_ref(), None, crate::i18n::tr("Updated just now"), scale, dark, &mut text);
        text.clear();
        let (w, h) = (p.picture.w as i32, p.picture.h as i32);
        match std::fs::write(dir.join(name), bmp(w, h, &p.picture.bgra)) {
            Ok(()) => out.push_str(&format!("{name}: {w}x{h}\n")),
            Err(e) => out.push_str(&format!("{name}: {e}\n")),
        }
    }
    out
}

/// A 32-bit top-down BMP file.
pub(crate) fn bmp(w: i32, h: i32, bgra: &[u8]) -> Vec<u8> {
    let size = 14 + 40 + bgra.len();
    let mut b = Vec::with_capacity(size);
    b.extend_from_slice(b"BM");
    b.extend_from_slice(&(size as u32).to_le_bytes());
    b.extend_from_slice(&0u32.to_le_bytes());
    b.extend_from_slice(&54u32.to_le_bytes());
    b.extend_from_slice(&40u32.to_le_bytes());
    b.extend_from_slice(&w.to_le_bytes());
    b.extend_from_slice(&(-h).to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&32u16.to_le_bytes());
    b.extend_from_slice(&[0u8; 24]);
    b.extend_from_slice(bgra);
    b
}
