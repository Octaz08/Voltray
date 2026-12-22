//! The setup's window: one fixed-size window that draws the current screen
//! (shapes by `screen::paint`, text by DirectWrite with ClearType), follows the
//! light or dark theme and the screen's scale, and runs the install thread.

use crate::dwrite::{self, Line, Pen};
use crate::i18n::tr;
use crate::langs;
use crate::screen::{self, Hit, Measure, Op, Out, Screen, DARK, LIGHT};
use crate::work::{self, wide, Shared, WM_UPDATE};
use std::cell::RefCell;
use std::collections::HashMap;
use std::ptr::{null, null_mut};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows_sys::Win32::Globalization::GetUserDefaultUILanguage;
use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, SetDefaultDllDirectories, LOAD_LIBRARY_SEARCH_SYSTEM32};
use windows_sys::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_ESCAPE, VK_RETURN, VK_SPACE};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const CLASS: &str = "VoltraySetupWindow";
const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
const DWMWA_CAPTION_COLOR: u32 = 35;
const WM_MOUSELEAVE: u32 = 0x02A3;
const STYLE: u32 = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;

struct App {
    shared: Arc<Shared>,
    autostart: bool,
    dark: bool,
    hover: Option<Hit>,
    pressed: Option<Hit>,
    tracking: bool,
    out: Option<Out>,
    worker: Option<std::thread::JoinHandle<()>>,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(f)))
}

pub fn run() {
    unsafe {
        SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32);
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    crate::i18n::set(langs::for_windows(unsafe { GetUserDefaultUILanguage() }));
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("--snapshot") {
        if let Some(dir) = args.get(1) {
            snapshot(std::path::Path::new(dir));
        }
        return;
    }
    unsafe {
        let class = wide(CLASS);
        // Already open: bring that one forward.
        let other = FindWindowW(class.as_ptr(), null());
        if !other.is_null() {
            ShowWindow(other, SW_RESTORE);
            SetForegroundWindow(other);
            return;
        }
        let hinst = GetModuleHandleW(null());
        let icon = LoadIconW(hinst, 1 as _);
        let wc = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(wndproc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: icon,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: class.as_ptr(),
        };
        RegisterClassW(&wc);

        // Open on the screen the mouse is on, in its middle.
        let mut pt = POINT { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        let mon = MonitorFromPoint(pt, MONITOR_DEFAULTTOPRIMARY);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(mon, &mut mi);
        let work_area = mi.rcWork;
        let title = wide(tr("Voltray setup"));
        let hwnd = CreateWindowExW(0, class.as_ptr(), title.as_ptr(), STYLE, work_area.left + 40, work_area.top + 40, 200, 200, null_mut(), null_mut(), hinst, null());
        if hwnd.is_null() {
            return;
        }
        let shared = Shared::new(work::ready(work::autostart_default()));
        shared.hwnd.store(hwnd as isize, Ordering::Relaxed);
        let autostart = matches!(shared.screen(), Screen::Ready { autostart: true, .. });
        APP.with(|a| {
            *a.borrow_mut() = Some(App { shared, autostart, dark: system_dark(), hover: None, pressed: None, tracking: false, out: None, worker: None });
        });
        apply_theme(hwnd);
        let dpi = GetDpiForWindow(hwnd);
        let (w, h) = window_size(dpi);
        let x = work_area.left + ((work_area.right - work_area.left) - w) / 2;
        let y = work_area.top + ((work_area.bottom - work_area.top) - h) / 2;
        SetWindowPos(hwnd, null_mut(), x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
        ShowWindow(hwnd, SW_SHOWNORMAL);
        SetForegroundWindow(hwnd);

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        // Give a download that was just cancelled a moment to clean up after itself.
        if let Some(worker) = with(|a| a.worker.take()).flatten() {
            let t = std::time::Instant::now();
            while !worker.is_finished() && t.elapsed() < std::time::Duration::from_secs(3) {
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
        }
    }
}

/// The window's outer size for the client area at `dpi`.
unsafe fn window_size(dpi: u32) -> (i32, i32) {
    let s = dpi as f32 / 96.0;
    let mut r = RECT { left: 0, top: 0, right: (screen::W * s).round() as i32, bottom: (screen::H * s).round() as i32 };
    AdjustWindowRectExForDpi(&mut r, STYLE, 0, 0, dpi);
    (r.right - r.left, r.bottom - r.top)
}

fn system_dark() -> bool {
    let key = wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
    let value = wide("AppsUseLightTheme");
    let mut out = 1u32;
    let mut size = 4u32;
    unsafe {
        use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
        RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), value.as_ptr(), RRF_RT_REG_DWORD, null_mut(), &mut out as *mut u32 as _, &mut size);
    }
    out == 0
}

/// Title bar in the window's colours (Windows 11), dark when the theme is.
unsafe fn apply_theme(hwnd: HWND) {
    let dark = with(|a| a.dark).unwrap_or(true);
    let on: i32 = dark as i32;
    DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, &on as *const i32 as _, 4);
    let bg = if dark { DARK.bg } else { LIGHT.bg };
    let colour: u32 = bg[0] as u32 | (bg[1] as u32) << 8 | (bg[2] as u32) << 16;
    DwmSetWindowAttribute(hwnd, DWMWA_CAPTION_COLOR, &colour as *const u32 as _, 4);
}

fn lparam_xy(l: LPARAM) -> (f32, f32) {
    ((l & 0xffff) as i16 as f32, ((l >> 16) & 0xffff) as i16 as f32)
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let dc = BeginPaint(hwnd, &mut ps);
            let state = with(|a| (a.shared.screen(), a.dark, a.hover));
            if let Some((screen, dark, hover)) = state {
                let scale = GetDpiForWindow(hwnd) as f32 / 96.0;
                let (out, px) = render(&screen, scale, dark, hover);
                let bmi = bitmap_info(out.w, out.h);
                StretchDIBits(dc, 0, 0, out.w as i32, out.h as i32, 0, 0, out.w as i32, out.h as i32, px.as_ptr() as _, &bmi, DIB_RGB_COLORS, SRCCOPY);
                with(|a| a.out = Some(out));
            }
            EndPaint(hwnd, &ps);
            0
        }
        WM_ERASEBKGND => 1,
        WM_UPDATE => {
            InvalidateRect(hwnd, null(), 0);
            0
        }
        WM_MOUSEMOVE => {
            let (x, y) = lparam_xy(lp);
            let changed = with(|a| {
                if !a.tracking {
                    let mut t = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                    TrackMouseEvent(&mut t);
                    a.tracking = true;
                }
                let h = a.out.as_ref().and_then(|o| o.hit(x, y));
                let changed = h != a.hover;
                a.hover = h;
                changed
            });
            if changed == Some(true) {
                InvalidateRect(hwnd, null(), 0);
            }
            0
        }
        WM_MOUSELEAVE => {
            with(|a| {
                a.tracking = false;
                a.hover = None;
            });
            InvalidateRect(hwnd, null(), 0);
            0
        }
        WM_LBUTTONDOWN => {
            let (x, y) = lparam_xy(lp);
            with(|a| a.pressed = a.out.as_ref().and_then(|o| o.hit(x, y)));
            SetCapture(hwnd);
            0
        }
        WM_LBUTTONUP => {
            ReleaseCapture();
            let (x, y) = lparam_xy(lp);
            let hit = with(|a| {
                let now = a.out.as_ref().and_then(|o| o.hit(x, y));
                let was = a.pressed.take();
                if now == was {
                    now
                } else {
                    None
                }
            })
            .flatten();
            if let Some(h) = hit {
                act(hwnd, h);
            }
            0
        }
        WM_KEYDOWN => {
            let key = wp as u16;
            let hit = with(|a| {
                let o = a.out.as_ref()?;
                match key {
                    VK_RETURN => o.enter,
                    VK_ESCAPE => o.escape,
                    VK_SPACE if matches!(a.shared.screen(), Screen::Ready { .. }) => Some(Hit::Autostart),
                    _ => None,
                }
            })
            .flatten();
            if let Some(h) = hit {
                act(hwnd, h);
            }
            0
        }
        WM_DPICHANGED => {
            let r = &*(lp as *const RECT);
            SetWindowPos(hwnd, null_mut(), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
            InvalidateRect(hwnd, null(), 0);
            0
        }
        WM_SETTINGCHANGE => {
            if lp != 0 {
                let p = lp as *const u16;
                let mut n = 0;
                while *p.add(n) != 0 && n < 64 {
                    n += 1;
                }
                if String::from_utf16_lossy(std::slice::from_raw_parts(p, n)) == "ImmersiveColorSet" {
                    with(|a| a.dark = system_dark());
                    apply_theme(hwnd);
                    InvalidateRect(hwnd, null(), 0);
                }
            }
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        WM_CLOSE => {
            // The versioned setup can't be stopped halfway: wait for it.
            let installing = with(|a| matches!(a.shared.screen(), Screen::Working { step: screen::Step::Install, .. })).unwrap_or(false);
            if !installing {
                with(|a| a.shared.cancel.store(true, Ordering::Relaxed));
                DestroyWindow(hwnd);
            }
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

unsafe fn act(hwnd: HWND, hit: Hit) {
    let screen = with(|a| a.shared.screen());
    let Some(screen) = screen else { return };
    match hit {
        Hit::Autostart => {
            with(|a| {
                a.autostart = !a.autostart;
                a.shared.set(work::ready(a.autostart));
            });
        }
        Hit::Install | Hit::TryAgain | Hit::InstallAgain => {
            let again = hit == Hit::InstallAgain;
            with(|a| {
                if a.worker.as_ref().is_some_and(|w| !w.is_finished()) {
                    return;
                }
                let (sh, autostart) = (a.shared.clone(), a.autostart);
                a.worker = Some(std::thread::spawn(move || work::install(sh, again, autostart)));
            });
        }
        Hit::Cancel => match screen {
            Screen::Working { step, .. } if step != screen::Step::Install => {
                with(|a| a.shared.cancel.store(true, Ordering::Relaxed));
            }
            Screen::Working { .. } => {}
            _ => {
                DestroyWindow(hwnd);
            }
        },
        Hit::Close => {
            PostMessageW(hwnd, WM_CLOSE, 0, 0);
        }
        Hit::Open => {
            work::start_app(true);
            DestroyWindow(hwnd);
        }
    }
    InvalidateRect(hwnd, null(), 0);
}

// ---------------------------------------------------------------- drawing

fn bitmap_info(w: usize, h: usize) -> BITMAPINFO {
    let mut bmi: BITMAPINFO = unsafe { std::mem::zeroed() };
    bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    bmi.bmiHeader.biWidth = w as i32;
    bmi.bmiHeader.biHeight = -(h as i32);
    bmi.bmiHeader.biPlanes = 1;
    bmi.bmiHeader.biBitCount = 32;
    bmi.bmiHeader.biCompression = BI_RGB;
    bmi
}

/// The two faces to try for text of `px` pixels at `scale`.
fn faces(px: f32, scale: f32) -> [&'static str; 2] {
    [if px / scale >= 20.0 { "Segoe UI Variable Display" } else { "Segoe UI Variable Text" }, "Segoe UI"]
}

/// DirectWrite, and a memory DC with the fonts used on it for where it can't: Segoe UI Variable (Display for big
/// text, Text otherwise), Segoe UI where it's missing (Windows 10).
struct Gdi {
    dc: HDC,
    scale: f32,
    fonts: HashMap<(i32, u16), HFONT>,
    pen: Option<Pen>,
}

impl Gdi {
    unsafe fn new(scale: f32) -> Gdi {
        Gdi { dc: CreateCompatibleDC(null_mut()), scale, fonts: HashMap::new(), pen: Pen::new(dwrite::cleartype_on()) }
    }

    fn line(&mut self, s: &str, px: f32, weight: u16) -> Option<Line> {
        self.pen.as_mut()?.line(s, &faces(px, self.scale), px.round() as u32, weight)
    }

    unsafe fn font(&mut self, px: f32, weight: u16) -> HFONT {
        let height = -(px.round() as i32);
        let faces = faces(px, self.scale);
        let dc = self.dc;
        *self.fonts.entry((height, weight)).or_insert_with(|| {
            for (i, face) in faces.iter().enumerate() {
                let name = wide(face);
                let f = CreateFontW(height, 0, 0, 0, weight as i32, 0, 0, 0, DEFAULT_CHARSET as u32, OUT_DEFAULT_PRECIS as u32, CLIP_DEFAULT_PRECIS as u32, CLEARTYPE_QUALITY as u32, (DEFAULT_PITCH | FF_DONTCARE) as u32, name.as_ptr());
                if i + 1 == faces.len() {
                    return f;
                }
                let old = SelectObject(dc, f);
                let mut buf = [0u16; 64];
                let n = GetTextFaceW(dc, buf.len() as i32, buf.as_mut_ptr());
                SelectObject(dc, old);
                let got = String::from_utf16_lossy(&buf[..(n.max(1) - 1) as usize]);
                if got.eq_ignore_ascii_case(face) {
                    return f;
                }
                DeleteObject(f);
            }
            null_mut()
        })
    }
}

impl Drop for Gdi {
    fn drop(&mut self) {
        unsafe {
            for f in self.fonts.values() {
                DeleteObject(*f);
            }
            DeleteDC(self.dc);
        }
    }
}

impl Measure for Gdi {
    fn width(&mut self, s: &str, px: f32, weight: u16) -> f32 {
        if let Some(l) = self.line(s, px, weight) {
            return l.w as f32;
        }
        unsafe {
            let f = self.font(px, weight);
            let old = SelectObject(self.dc, f);
            let w: Vec<u16> = s.encode_utf16().collect();
            let mut size = SIZE { cx: 0, cy: 0 };
            GetTextExtentPoint32W(self.dc, w.as_ptr(), w.len() as i32, &mut size);
            SelectObject(self.dc, old);
            size.cx as f32
        }
    }
}

/// The screen as opaque BGRA rows, top to bottom.
unsafe fn render(screen: &Screen, scale: f32, dark: bool, hover: Option<Hit>) -> (Out, Vec<u8>) {
    let theme = if dark { &DARK } else { &LIGHT };
    let mut g = Gdi::new(scale);
    let out = screen::layout(screen, scale, theme, hover, &mut g);
    let bmi = bitmap_info(out.w, out.h);
    let mut bits: *mut core::ffi::c_void = null_mut();
    let dib = CreateDIBSection(g.dc, &bmi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    if dib.is_null() || bits.is_null() {
        let mut px = vec![0u8; out.w * out.h * 4];
        screen::paint(&out, &mut px);
        return (out, px);
    }
    let px = std::slice::from_raw_parts_mut(bits as *mut u8, out.w * out.h * 4);
    px.fill(0);
    screen::paint(&out, px);
    GdiFlush();
    let old_bmp = SelectObject(g.dc, dib);
    SetBkMode(g.dc, TRANSPARENT as i32);
    for op in &out.ops {
        if let Op::Text { s, x, y, w, h, px: size, weight, c, align } = op {
            if let Some(l) = g.line(s, *size, *weight).filter(|l| l.w as f32 <= w + 2.0) {
                let left = match align {
                    screen::Align::Left => *x - 1.0,
                    screen::Align::Center => x + (w - l.w as f32) / 2.0,
                    screen::Align::Right => x + w + 1.0 - l.w as f32,
                };
                let contrast = g.pen.as_ref().map_or(0.0, |p| p.contrast);
                GdiFlush();
                blend(px, (out.w, out.h), &l, (left.round() as i32, (y + (h - l.h as f32) / 2.0).round() as i32), *c, contrast);
                continue;
            }
            let f = g.font(*size, *weight);
            let old = SelectObject(g.dc, f);
            SetTextColor(g.dc, c[0] as u32 | (c[1] as u32) << 8 | (c[2] as u32) << 16);
            let mut r = RECT { left: x.round() as i32, top: y.round() as i32, right: (x + w).round() as i32, bottom: (y + h).round() as i32 };
            let flags = DT_SINGLELINE
                | DT_VCENTER
                | DT_NOPREFIX
                | DT_END_ELLIPSIS
                | match align {
                    screen::Align::Left => DT_LEFT,
                    screen::Align::Center => DT_CENTER,
                    screen::Align::Right => DT_RIGHT,
                };
            let mut text: Vec<u16> = s.encode_utf16().collect();
            DrawTextW(g.dc, text.as_mut_ptr(), text.len() as i32, &mut r, flags);
            SelectObject(g.dc, old);
        }
    }
    GdiFlush();
    let copy = px.to_vec();
    SelectObject(g.dc, old_bmp);
    DeleteObject(dib);
    (out, copy)
}

/// `l` in colour `c` over opaque BGRA rows, its top-left at `at`.
fn blend(px: &mut [u8], size: (usize, usize), l: &Line, at: (i32, i32), c: screen::Rgb, contrast: f32) {
    let light = dwrite::light(c.map(|v| v as f32 / 255.0));
    for (i, cover) in l.px.iter().enumerate() {
        let (x, y) = (at.0 + (i % l.w) as i32, at.1 + (i / l.w) as i32);
        if *cover == [0; 3] || x < 0 || y < 0 || x as usize >= size.0 || y as usize >= size.1 {
            continue;
        }
        let p = &mut px[(y as usize * size.0 + x as usize) * 4..][..3];
        for (under, ch) in p.iter_mut().zip([2usize, 1, 0]) {
            let a = dwrite::shade(cover[ch], light, contrast) as f32 / 255.0;
            *under = (c[ch] as f32 * a + *under as f32 * (1.0 - a) + 0.5) as u8;
        }
    }
}

/// `--snapshot DIR`: every screen as a BMP, in every language, dark and light, at 100% and 150%.
fn snapshot(dir: &std::path::Path) {
    use crate::release::Version;
    use crate::screen::{Failure, Step};
    let _ = std::fs::create_dir_all(dir);
    let v = Version(0, 19, 0);
    let screens = [
        ("1-ready", Screen::Ready { autostart: true, renamed: false }, None),
        ("1-ready-unticked", Screen::Ready { autostart: false, renamed: false }, Some(Hit::Install)),
        ("1-ready-renamed", Screen::Ready { autostart: true, renamed: true }, None),
        ("2-looking", Screen::Working { version: None, step: Step::Looking, got: 0, total: 0 }, None),
        ("2-downloading", Screen::Working { version: Some(v), step: Step::Download, got: 600_000, total: 1_038_902 }, None),
        ("2-installing", Screen::Working { version: Some(v), step: Step::Install, got: 1, total: 1 }, None),
        ("3-done", Screen::Done { version: v }, None),
        ("4-up-to-date", Screen::UpToDate { version: v }, None),
        ("5-offline", Screen::Failed(Failure::Offline), None),
        ("5-mismatch", Screen::Failed(Failure::Mismatch), None),
    ];
    for (i, lang) in langs::LANGS.iter().enumerate() {
        crate::i18n::set(i);
        for (name, screen, hover) in &screens {
            for (dark, scale) in [(true, 1.0f32), (true, 1.5), (false, 1.0), (false, 1.5)] {
                let (out, px) = unsafe { render(screen, scale, dark, *hover) };
                let file = format!("setup-{name}-{}-{}-{}.bmp", lang.code, if dark { "dark" } else { "light" }, (scale * 100.0) as u32);
                let _ = std::fs::write(dir.join(file), bmp(out.w, out.h, &px));
            }
        }
    }
}

/// A 24-bit BMP from BGRA rows, top to bottom.
fn bmp(w: usize, h: usize, px: &[u8]) -> Vec<u8> {
    let row = (w * 3).div_ceil(4) * 4;
    let size = 54 + row * h;
    let mut b = Vec::with_capacity(size);
    b.extend_from_slice(b"BM");
    b.extend_from_slice(&(size as u32).to_le_bytes());
    b.extend_from_slice(&[0; 4]);
    b.extend_from_slice(&54u32.to_le_bytes());
    b.extend_from_slice(&40u32.to_le_bytes());
    b.extend_from_slice(&(w as i32).to_le_bytes());
    b.extend_from_slice(&(h as i32).to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&24u16.to_le_bytes());
    b.extend_from_slice(&[0; 24]);
    for y in (0..h).rev() {
        let start = b.len();
        for x in 0..w {
            let i = (y * w + x) * 4;
            b.extend_from_slice(&px[i..i + 3]);
        }
        b.resize(start + row, 0);
    }
    b
}
