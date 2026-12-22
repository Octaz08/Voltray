//! The in-game overlay window: see-through, click-through, always on top,
//! never takes focus, and (unless the user turns it off) left out of streams,
//! recordings and screenshots. It never touches the game: it is an ordinary
//! window that Windows draws over it. It shows only while a game fills a
//! screen. What it shows and when: overlay_model.rs; how it looks: overlay_draw.rs.

use crate::dwrite::{self, cleartype_on, Line, Pen};
use crate::i18n::{colon, tr, trf};
use crate::icon::Mask;
use crate::overlay_draw::{self as od, Text};
use crate::overlay_model::{self as om, Alert, Corner, Device, Item, Rect, Screen, Settings, Size, Style, When};
use crate::winutil::{get_setting, get_text, set_setting, set_text, wide};
use std::cell::RefCell;
use std::collections::HashMap;
use std::ptr::{null, null_mut};
use std::time::Instant;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::Diagnostics::Debug::MessageBeep;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const CLASS: &str = "VoltrayOverlay";
const TIMER_WATCH: usize = 1;
const TIMER_FRAME: usize = 2;
/// How often to look for a game in front: often while the overlay shows (so
/// it hides quickly on Alt+Tab), slowly otherwise.
const WATCH_SHOWN_MS: u32 = 250;
const WATCH_IDLE_MS: u32 = 1000;
/// Frames while sliding or pulsing, and while only the 10-second line moves.
const FRAME_FAST_MS: u32 = 16;
const FRAME_SLOW_MS: u32 = 50;

pub const ID_ON: usize = 600;
const ID_MINIMAL: usize = 601;
const ID_DETAILED: usize = 602;
const ID_ALERT: usize = 603;
const ID_ALWAYS: usize = 604;
const ID_CORNER: usize = 605; // + index in Corner::ALL
const ID_SIZE: usize = 610; // + index in Size::ALL
const ID_HIDE: usize = 613;
const ID_SOUND: usize = 614;
const ID_PREVIEW: usize = 615;
const ID_SCREEN_GAME: usize = 620;
const ID_SCREEN_MAIN: usize = 621;
const ID_SCREEN_N: usize = 630; // + index in the screen list
const ID_DEVICE: usize = 700; // + index in the device list
const ID_GAME: usize = 800; // + index in the games list
const ID_LAST: usize = 899;

/// Is this menu id one of the overlay's?
pub fn owns(id: usize) -> bool {
    (ID_ON..=ID_LAST).contains(&id)
}

struct State {
    hwnd: HWND,
    s: Settings,
    devices: Vec<Device>,
    alerts: om::Alerts,
    /// Alerts due while no game was in front.
    pending: Vec<(String, Alert)>,
    /// Alerts on screen, and since when.
    showing: Vec<(String, Alert, Instant)>,
    /// Always-on view: devices that just got low, for their pulse.
    pulses: HashMap<String, Instant>,
    preview: Option<Instant>,
    /// The charge reminder: Some(level) when it's on, devices under it are listed.
    remind: Option<u8>,
    /// Notices each new game, for the charge reminder.
    starts: om::GameStart,
    /// The charge reminder on screen: the devices it lists, and since when.
    reminder: Option<(Vec<String>, Instant)>,
    /// Time zero for `starts`.
    t0: Instant,
    /// The foreground window last looked at: (window, program, class).
    fg: (isize, String, String),
    text: GdiText,
    /// Keeps alert cards drawn from one frame to the next.
    painter: od::Painter,
    shown: bool,
    watch_ms: u32,
    frame_ms: u32,
    /// What's on screen now, to skip drawing the same thing again.
    drawn: Option<(Vec<Item>, isize, u32, Corner, Style, When)>,
    /// What the open menu lists, so a click picks the right one.
    menu_devices: Vec<String>,
    menu_games: Vec<String>,
    menu_screens: Vec<u32>,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

fn with<R>(f: impl FnOnce(&mut State) -> R) -> Option<R> {
    STATE.with(|s| s.try_borrow_mut().ok().and_then(|mut g| g.as_mut().map(f)))
}

fn load() -> Settings {
    Settings::from_saved(get_setting, get_text)
}

fn save(s: &Settings) {
    for (k, v) in om::NUM_KEYS.iter().zip(s.numbers()) {
        set_setting(k, v);
    }
    for (k, v) in om::LIST_KEYS.iter().zip(s.lists()) {
        set_text(k, &v);
    }
}

/// Get the overlay ready. Its window only exists while the overlay or the
/// charge reminder is on (or a preview runs): with both off, nothing topmost
/// or hidden from capture is ever created, which kernel anti-cheats could look at. Each
/// device's orange alert fires at its own warning level, the same as its
/// taskbar icon turns amber.
pub fn init() {
    unsafe {
        let hinst = GetModuleHandleW(null());
        let class = wide(CLASS);
        let wc = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(wndproc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: null_mut(),
            hCursor: null_mut(),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: class.as_ptr(),
        };
        RegisterClassW(&wc);
        let s = load();
        STATE.with(|st| {
            *st.borrow_mut() = Some(State {
                hwnd: null_mut(),
                s,
                devices: Vec::new(),
                alerts: om::Alerts::default(),
                pending: Vec::new(),
                showing: Vec::new(),
                pulses: HashMap::new(),
                preview: None,
                remind: None,
                starts: om::GameStart::default(),
                reminder: None,
                t0: Instant::now(),
                fg: (0, String::new(), String::new()),
                text: GdiText::default(),
                painter: od::Painter::default(),
                shown: false,
                watch_ms: 0,
                frame_ms: 0,
                drawn: None,
                menu_devices: Vec::new(),
                menu_games: Vec::new(),
                menu_screens: Vec::new(),
            })
        });
        with(|st| st.schedule());
    }
}

/// New readings: every device that has a tray icon, in icon order.
pub fn update(devices: Vec<Device>) {
    with(|st| {
        let now = Instant::now();
        for d in &devices {
            let Some(level) = d.level else { continue };
            let Some(alert) = st.alerts.update(&d.key, level, d.charging, d.low) else { continue };
            if !st.s.on || !st.s.ticked(&d.key) {
                continue;
            }
            match st.s.when {
                When::Alert => om::queue(&mut st.pending, &d.key, alert),
                When::Always => {
                    st.pulses.insert(d.key.clone(), now);
                    if alert == Alert::Red && st.s.sound && st.shown {
                        unsafe { MessageBeep(MB_ICONWARNING) };
                    }
                }
            }
        }
        // An alert that waits for a game is dropped once it no longer applies.
        st.pending.retain(|(k, a)| {
            devices.iter().any(|d| {
                &d.key == k
                    && !d.charging
                    && d.level.is_some_and(|l| l <= if *a == Alert::Red { om::RED_AT.min(d.low) } else { d.low })
            })
        });
        st.devices = devices;
        st.tick();
    });
}

/// The charge reminder: on with the level under which a device is listed, or off.
pub fn set_reminder(below: Option<u8>) {
    with(|st| {
        if st.remind != below {
            st.remind = below;
            if below.is_none() {
                st.reminder = None;
            }
            st.tick();
        }
    });
}

pub fn shutdown() {
    if let Some(hwnd) = with(|st| {
        st.text.clear();
        st.hwnd
    }) {
        if !hwnd.is_null() {
            unsafe { DestroyWindow(hwnd) };
        }
    }
    STATE.with(|s| s.borrow_mut().take());
}

unsafe fn set_capture(hwnd: HWND, hide: bool) {
    if hwnd.is_null() {
        return;
    }
    // Windows 10 2004 and later; older versions just keep showing it in captures.
    SetWindowDisplayAffinity(hwnd, if hide { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE });
}

/// The click-through topmost window the overlay is drawn in (hidden until shown).
unsafe fn create_window() -> HWND {
    let class = wide(CLASS);
    let title = wide("Voltray overlay");
    CreateWindowExW(
        WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
        class.as_ptr(),
        title.as_ptr(),
        WS_POPUP,
        0,
        0,
        0,
        0,
        null_mut(),
        null_mut(),
        GetModuleHandleW(null()),
        null(),
    )
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_TIMER if wp == TIMER_WATCH || wp == TIMER_FRAME => {
            with(|st| st.tick());
            0
        }
        WM_NCHITTEST => HTTRANSPARENT as LRESULT,
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

// ------------------------------------------------------------------ is a game in front?

fn rect(r: &RECT) -> Rect {
    Rect { l: r.left, t: r.top, r: r.right, b: r.bottom }
}

unsafe fn program_of(pid: u32) -> String {
    let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
    if h.is_null() {
        return String::new();
    }
    let mut buf = [0u16; 1024];
    let mut len = buf.len() as u32;
    let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut len);
    CloseHandle(h);
    if ok == 0 {
        return String::new();
    }
    // Only the file name is kept; the folder never leaves this function.
    om::exe_name(&String::from_utf16_lossy(&buf[..len as usize]))
}

unsafe fn class_of(hwnd: HWND) -> String {
    let mut buf = [0u16; 128];
    let n = GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

/// The game in front, if any: its screen and program.
unsafe fn game_in_front(s: &Settings, fg: &mut (isize, String, String)) -> Option<(HMONITOR, String)> {
    let w = GetForegroundWindow();
    if w.is_null() || IsIconic(w) != 0 || IsWindowVisible(w) == 0 {
        return None;
    }
    let mut cloaked: u32 = 0;
    DwmGetWindowAttribute(w, DWMWA_CLOAKED as u32, &mut cloaked as *mut u32 as *mut _, 4);
    if cloaked != 0 {
        return None;
    }
    let mut pid = 0u32;
    GetWindowThreadProcessId(w, &mut pid);
    if pid == GetCurrentProcessId() {
        return None;
    }
    let mon = MonitorFromWindow(w, MONITOR_DEFAULTTONULL);
    if mon.is_null() {
        return None;
    }
    let mut mi: MONITORINFO = std::mem::zeroed();
    mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    let mut wr: RECT = std::mem::zeroed();
    if GetMonitorInfoW(mon, &mut mi) == 0 || GetWindowRect(w, &mut wr) == 0 {
        return None;
    }
    let style = GetWindowLongPtrW(w, GWL_STYLE) as u32;
    let caption = style & WS_CAPTION == WS_CAPTION;
    if !om::fills_screen(rect(&wr), rect(&mi.rcMonitor), caption, IsZoomed(w) != 0) {
        return None;
    }
    if fg.0 != w as isize {
        *fg = (w as isize, program_of(pid), class_of(w));
    }
    if fg.1.is_empty() || om::never_a_game(&fg.1, &fg.2) || s.skipped(&fg.1) {
        return None;
    }
    Some((mon, fg.1.clone()))
}

/// Screens by their number in Windows Settings > Display.
unsafe fn screens() -> Vec<(u32, HMONITOR)> {
    unsafe extern "system" fn each(m: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> windows_sys::core::BOOL {
        let list = &mut *(data as *mut Vec<(u32, HMONITOR)>);
        let mut mi: MONITORINFOEXW = std::mem::zeroed();
        mi.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        if GetMonitorInfoW(m, &mut mi as *mut MONITORINFOEXW as *mut MONITORINFO) != 0 {
            let len = mi.szDevice.iter().position(|&c| c == 0).unwrap_or(mi.szDevice.len());
            if let Some(n) = om::display_number(&String::from_utf16_lossy(&mi.szDevice[..len])) {
                list.push((n, m));
            }
        }
        1
    }
    let mut list: Vec<(u32, HMONITOR)> = Vec::new();
    EnumDisplayMonitors(null_mut(), null(), Some(each), &mut list as *mut _ as LPARAM);
    list.sort_by_key(|(n, _)| *n);
    list
}

unsafe fn main_screen() -> HMONITOR {
    MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY)
}

unsafe fn screen_under_pointer() -> HMONITOR {
    let mut pt = POINT { x: 0, y: 0 };
    GetCursorPos(&mut pt);
    MonitorFromPoint(pt, MONITOR_DEFAULTTOPRIMARY)
}

// ------------------------------------------------------------------ showing it

impl State {
    fn previewing(&self) -> bool {
        self.preview.is_some_and(|t| t.elapsed().as_secs_f32() < om::ALERT_SECS)
    }

    /// The overlay or the charge reminder is on, or a preview runs: only
    /// then does its window exist.
    fn needed(&self) -> bool {
        self.watching() || self.preview.is_some()
    }

    /// Looking for games: for the overlay, or for the charge reminder.
    fn watching(&self) -> bool {
        self.s.on || self.remind.is_some()
    }

    /// Create the window when it's needed, destroy it once it no longer is.
    fn window(&mut self) {
        unsafe {
            if self.needed() && self.hwnd.is_null() {
                self.hwnd = create_window();
                set_capture(self.hwnd, self.s.hide_from_capture);
                self.watch_ms = 0;
                self.frame_ms = 0;
                self.drawn = None;
            } else if !self.needed() && !self.shown && !self.hwnd.is_null() {
                KillTimer(self.hwnd, TIMER_WATCH);
                KillTimer(self.hwnd, TIMER_FRAME);
                DestroyWindow(self.hwnd);
                self.hwnd = null_mut();
                self.watch_ms = 0;
                self.frame_ms = 0;
            }
        }
    }

    /// Look for a game, move due alerts on screen, and draw or hide.
    fn tick(&mut self) {
        let now = Instant::now();
        if !self.previewing() {
            self.preview = None;
        }
        self.window();
        let game = if self.watching() { unsafe { game_in_front(&self.s, &mut self.fg) } } else { None };
        if let Some((_, exe)) = &game {
            if self.s.found_game(exe) {
                save(&self.s);
            }
        }
        if let Some(below) = self.remind {
            let secs = now.duration_since(self.t0).as_secs_f64();
            if self.starts.tick(game.as_ref().map(|(_, exe)| exe.as_str()), secs) {
                let list = om::reminder_devices(&self.devices, &self.s, below);
                if !list.is_empty() {
                    // The card covers the alerts that were waiting for these devices.
                    let red = self.pending.iter().any(|(k, a)| *a == Alert::Red && list.iter().any(|d| &d.key == k));
                    self.pending.retain(|(k, _)| !list.iter().any(|d| &d.key == k));
                    if red && self.s.sound {
                        unsafe { MessageBeep(MB_ICONWARNING) };
                    }
                    self.reminder = Some((list.into_iter().map(|d| d.key).collect(), now));
                }
            }
        }
        if self.reminder.as_ref().is_some_and(|(_, t)| om::alert_done(t.elapsed().as_secs_f32())) {
            self.reminder = None;
        }
        // While the reminder is about to show (a few seconds), alerts wait for it.
        let held = self.remind.is_some() && self.starts.waiting();
        if game.is_some() && !held && !self.pending.is_empty() {
            let red = self.pending.iter().any(|(_, a)| *a == Alert::Red);
            for (k, a) in self.pending.drain(..) {
                self.showing.retain(|(sk, _, _)| *sk != k);
                self.showing.push((k, a, now));
            }
            if red && self.s.sound {
                unsafe { MessageBeep(MB_ICONWARNING) };
            }
        }
        self.showing.retain(|(k, _, t)| !om::alert_done(t.elapsed().as_secs_f32()) && self.devices.iter().any(|d| &d.key == k));
        self.pulses.retain(|_, t| t.elapsed().as_secs_f32() < om::PULSE_START + om::PULSE_SECS);

        let items = if self.preview.is_some() {
            self.preview_items()
        } else if game.is_some() {
            let mut items: Vec<Item> = self.reminder_item().into_iter().collect();
            if self.s.on {
                items.extend(self.items());
            }
            items
        } else {
            Vec::new()
        };
        let monitor = unsafe {
            match (self.s.screen, &game) {
                (Screen::Main, _) => Some(main_screen()),
                (Screen::Number(n), g) => {
                    screens().into_iter().find(|(m, _)| *m == n).map(|(_, h)| h).or(g.as_ref().map(|(h, _)| *h))
                }
                (Screen::WithGame, Some((h, _))) => Some(*h),
                (Screen::WithGame, None) => Some(screen_under_pointer()),
            }
        };
        match monitor {
            Some(m) if !items.is_empty() => unsafe { self.show(items, m) },
            _ => self.hide(),
        }
        self.schedule();
    }

    fn items(&self) -> Vec<Item> {
        match self.s.when {
            When::Alert => self
                .showing
                .iter()
                .filter_map(|(k, a, t)| {
                    let d = self.devices.iter().find(|d| &d.key == k)?;
                    d.level?;
                    Some(om::alert_item(d, *a, t.elapsed().as_secs_f32(), d.low))
                })
                .collect(),
            When::Always => om::always_items(&self.devices, &self.s, |k| self.pulses.get(k).map(|t| t.elapsed().as_secs_f32())),
        }
    }

    /// The charge reminder's card, with the levels as they are now.
    fn reminder_item(&self) -> Option<Item> {
        let (keys, t) = self.reminder.as_ref()?;
        let devices: Vec<Device> =
            keys.iter().filter_map(|k| self.devices.iter().find(|d| &d.key == k && d.level.is_some())).cloned().collect();
        om::reminder_item(&devices, t.elapsed().as_secs_f32())
    }

    /// Preview: the ticked devices as they are now (sample ones if none answers).
    fn preview_items(&self) -> Vec<Item> {
        let age = self.preview.map_or(0.0, |t| t.elapsed().as_secs_f32());
        let mut devices: Vec<Device> =
            self.devices.iter().filter(|d| d.level.is_some() && self.s.ticked(&d.key)).take(3).cloned().collect();
        if devices.is_empty() {
            devices = om::sample_devices();
        }
        match self.s.when {
            When::Always => om::always_items(&devices, &Settings::default(), |_| None),
            When::Alert => devices
                .iter()
                .map(|d| {
                    let level = d.level.unwrap_or(0);
                    let tone = om::tone(level, d.charging, d.low);
                    let alert = if tone == om::Tone::Red { Alert::Red } else { Alert::Orange };
                    let mut it = om::alert_item(d, alert, age, d.low);
                    it.tone = tone;
                    if tone != om::Tone::Red {
                        it.sub = d.left.clone().unwrap_or_else(|| d.name.clone());
                    }
                    it
                })
                .collect(),
        }
    }

    unsafe fn show(&mut self, items: Vec<Item>, monitor: HMONITOR) {
        if self.hwnd.is_null() {
            return;
        }
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(monitor, &mut mi) == 0 {
            self.hide();
            return;
        }
        let (mut dx, mut dy) = (96u32, 96u32);
        if GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dx, &mut dy) != 0 {
            dx = 96;
        }
        let scale = dx.max(96) as f32 / 96.0 * self.s.size.factor();
        let key = (items.clone(), monitor as isize, (scale * 100.0) as u32, self.s.corner, self.s.style, self.s.when);
        if self.shown && self.drawn.as_ref() == Some(&key) {
            // Same picture: just stay above the game.
            SetWindowPos(self.hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER);
            return;
        }
        let Some(frame) = self.painter.render(self.s.style, self.s.when, &items, self.s.corner, scale, &mut self.text) else {
            self.hide();
            return;
        };
        let screen = rect(&mi.rcMonitor);
        let (cx, cy, cw, ch) = frame.content;
        let (x, y) = om::place(self.s.corner, screen, cw, ch, (om::MARGIN * scale).round() as i32);
        let pic = &frame.picture;
        let full = Rect { l: x - cx, t: y - cy, r: x - cx + pic.w as i32, b: y - cy + pic.h as i32 };
        // Keep the shadow off the next screen.
        let win = full.intersect(&screen);
        if win.w() <= 0 || win.h() <= 0 {
            self.hide();
            return;
        }
        if !layered(self.hwnd, &pic.bgra, pic.w, (win.l - full.l) as usize, (win.t - full.t) as usize, win) {
            self.hide();
            return;
        }
        if !self.shown {
            ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
            self.shown = true;
        }
        SetWindowPos(self.hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER);
        self.drawn = Some(key);
    }

    fn hide(&mut self) {
        if self.shown {
            unsafe { ShowWindow(self.hwnd, SW_HIDE) };
            self.shown = false;
            // Nothing on screen: let the kept cards go.
            self.painter = od::Painter::default();
        }
        self.drawn = None;
    }

    /// Timers: look for a game while the overlay is on; frames while something moves.
    fn schedule(&mut self) {
        self.window();
        if self.hwnd.is_null() {
            return;
        }
        let watch = if self.needed() {
            if self.shown {
                WATCH_SHOWN_MS
            } else {
                WATCH_IDLE_MS
            }
        } else {
            0
        };
        let moving = self.showing.iter().any(|(_, _, t)| {
            let age = t.elapsed().as_secs_f32();
            om::sliding(age) || age < om::PULSE_START + om::PULSE_SECS
        }) || !self.pulses.is_empty()
            || self.reminder.as_ref().is_some_and(|(_, t)| om::sliding(t.elapsed().as_secs_f32()))
            || self.preview.is_some_and(|t| om::sliding(t.elapsed().as_secs_f32()));
        let frame = if !self.shown {
            0
        } else if moving {
            FRAME_FAST_MS
        } else if !self.showing.is_empty() || self.reminder.is_some() || (self.preview.is_some() && self.s.when == When::Alert) {
            FRAME_SLOW_MS
        } else {
            0
        };
        unsafe {
            if watch != self.watch_ms {
                if watch == 0 {
                    KillTimer(self.hwnd, TIMER_WATCH);
                } else {
                    SetTimer(self.hwnd, TIMER_WATCH, watch, None);
                }
                self.watch_ms = watch;
            }
            if frame != self.frame_ms {
                if frame == 0 {
                    KillTimer(self.hwnd, TIMER_FRAME);
                } else {
                    SetTimer(self.hwnd, TIMER_FRAME, frame, None);
                }
                self.frame_ms = frame;
            }
        }
    }
}

/// Put premultiplied BGRA pixels on the layered window: the part of a
/// `stride`-pixel-wide picture from (sx, sy), at `win` on screen.
unsafe fn layered(hwnd: HWND, bgra: &[u8], stride: usize, sx: usize, sy: usize, win: Rect) -> bool {
    let (w, h) = (win.w(), win.h());
    let screen = GetDC(null_mut());
    let mem = CreateCompatibleDC(screen);
    let mut info: BITMAPINFO = std::mem::zeroed();
    info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    info.bmiHeader.biWidth = w;
    info.bmiHeader.biHeight = -h; // top-down
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    let mut bits: *mut std::ffi::c_void = null_mut();
    let dib = CreateDIBSection(screen, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    let mut ok = false;
    if !dib.is_null() && !bits.is_null() {
        let dst = std::slice::from_raw_parts_mut(bits as *mut u8, (w * h * 4) as usize);
        for row in 0..h as usize {
            let from = ((sy + row) * stride + sx) * 4;
            dst[row * w as usize * 4..(row + 1) * w as usize * 4].copy_from_slice(&bgra[from..from + w as usize * 4]);
        }
        let old = SelectObject(mem, dib);
        let blend =
            BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
        let (pt, size, src) = (POINT { x: win.l, y: win.t }, SIZE { cx: w, cy: h }, POINT { x: 0, y: 0 });
        ok = UpdateLayeredWindow(hwnd, screen, &pt, &size, mem, &src, 0, &blend, ULW_ALPHA) != 0;
        SelectObject(mem, old);
        DeleteObject(dib);
    }
    DeleteDC(mem);
    ReleaseDC(null_mut(), screen);
    ok
}

// ------------------------------------------------------------------ text

/// Text, size, weight, text colour, background colour.
type LcdKey = (String, u32, u16, [u8; 3], [u8; 3]);

/// Text drawn by Windows (Segoe UI Variable) as coverage, so it can take any
/// colour over any game: by DirectWrite, or by GDI in a scratch bitmap where
/// DirectWrite can't. The overlay (`default`) keeps grey smoothing. The main window and the
/// panel, which are opaque, also get ClearType (`opaque`, then `lcd`) when
/// Windows uses it, so their text is as sharp as the rest of Windows.
#[derive(Default)]
pub(crate) struct GdiText {
    masks: HashMap<(String, u32, u16), Mask>,
    lcds: HashMap<LcdKey, od::Lcd>,
    fonts: HashMap<(u32, u16), HFONT>,
    /// Pixels per DIP: the big-text face is picked by size in DIPs.
    scale: f32,
    /// ClearType, for text on an opaque background.
    cleartype: bool,
    /// DirectWrite, opened with the first line of text; None if it can't be.
    pen: Option<Option<Pen>>,
}

impl GdiText {
    /// For an opaque window at `scale` pixels per DIP: ClearType if Windows
    /// has it turned on (Settings > Personalization > Fonts > ClearType).
    pub(crate) fn opaque(scale: f32) -> GdiText {
        GdiText { scale, cleartype: cleartype_on(), ..GdiText::default() }
    }

    pub(crate) fn clear(&mut self) {
        for (_, f) in self.fonts.drain() {
            unsafe { DeleteObject(f) };
        }
        self.masks.clear();
        self.lcds.clear();
    }

    /// Segoe UI Variable picks its optical size by name: Display for big text.
    fn faces(&self, px: u32) -> [&'static str; 2] {
        let dips = px as f32 / if self.scale > 0.0 { self.scale } else { 1.0 };
        [if dips >= 17.0 { "Segoe UI Variable Display" } else { "Segoe UI Variable Text" }, "Segoe UI"]
    }

    /// The line drawn by DirectWrite, and the contrast to shade it with.
    fn line(&mut self, s: &str, px: u32, weight: u16) -> Option<(Line, f32)> {
        let faces = self.faces(px);
        let colour = self.cleartype;
        let pen = self.pen.get_or_insert_with(|| Pen::new(colour)).as_mut()?;
        Some((pen.line(s, &faces, px, weight)?, pen.contrast))
    }

    fn font(&mut self, px: u32, weight: u16) -> HFONT {
        let quality = if self.cleartype { CLEARTYPE_QUALITY } else { ANTIALIASED_QUALITY };
        let faces = self.faces(px);
        *self.fonts.entry((px, weight)).or_insert_with(|| {
            unsafe { crate::panel::font_with(&faces, -(px as i32), weight as i32, quality as u32) }
        })
    }
}

fn to_u8(c: od::Rgb) -> [u8; 3] {
    c.map(|v| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8)
}

impl Text for GdiText {
    fn text(&mut self, s: &str, px: f32, weight: u16) -> Mask {
        let size = px.round().max(6.0) as u32;
        let key = (s.to_string(), size, weight);
        if let Some(m) = self.masks.get(&key) {
            return m.clone();
        }
        if self.masks.len() > 300 {
            self.masks.clear();
        }
        let m = match self.line(s, size, weight) {
            Some((l, contrast)) => {
                let grey = |p: &[u8; 3]| ((p[0] as u16 + p[1] as u16 + p[2] as u16 + 1) / 3) as u8;
                Mask { w: l.w, h: l.h, a: l.px.iter().map(|p| dwrite::shade(grey(p), 1.0, contrast)).collect() }
            }
            None => {
                let font = self.font(size, weight);
                let (w, h, px) = unsafe { draw_text(s, font, [255; 3], [0; 3]) };
                Mask { w, h, a: px.iter().map(|p| p[0].max(p[1]).max(p[2])).collect() }
            }
        };
        self.masks.insert(key, m.clone());
        m
    }

    fn lcd(&mut self, s: &str, px: f32, weight: u16, fg: od::Rgb, bg: od::Rgb) -> Option<od::Lcd> {
        let size = px.round().max(6.0) as u32;
        let light = dwrite::light(fg);
        let (fg, bg) = (to_u8(fg), to_u8(bg));
        let key = (s.to_string(), size, weight, fg, bg);
        if let Some(l) = self.lcds.get(&key) {
            return Some(l.clone());
        }
        if self.lcds.len() > 300 {
            self.lcds.clear();
        }
        let l = match self.line(s, size, weight) {
            Some((l, contrast)) => od::Lcd { w: l.w, h: l.h, a: l.px.iter().map(|p| p.map(|v| dwrite::shade(v, light, contrast))).collect() },
            None if !self.cleartype => return None,
            None => {
                let font = self.font(size, weight);
                let (w, h, px) = unsafe { draw_text(s, font, fg, bg) };
                od::Lcd::from_drawn(w, h, px.into_iter(), fg, bg)
            }
        };
        self.lcds.insert(key, l.clone());
        Some(l)
    }
}

/// `s` in `font`, `fg` on `bg` (red green blue), in a scratch bitmap as tall
/// as the line: its width, height and pixels.
unsafe fn draw_text(s: &str, font: HFONT, fg: [u8; 3], bg: [u8; 3]) -> (usize, usize, Vec<[u8; 3]>) {
    let t: Vec<u16> = s.encode_utf16().collect();
    let dc = CreateCompatibleDC(null_mut());
    let old_font = SelectObject(dc, font);
    let mut tm: TEXTMETRICW = std::mem::zeroed();
    GetTextMetricsW(dc, &mut tm);
    let mut ext = SIZE { cx: 0, cy: 0 };
    GetTextExtentPoint32W(dc, t.as_ptr(), t.len() as i32, &mut ext);
    // A pixel on each side for anti-aliasing and overhangs.
    let (w, h) = ((ext.cx + tm.tmOverhang + 2).max(1), tm.tmHeight.max(1));
    let mut info: BITMAPINFO = std::mem::zeroed();
    info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    info.bmiHeader.biWidth = w;
    info.bmiHeader.biHeight = -h;
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    let mut bits: *mut std::ffi::c_void = null_mut();
    let dib = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    let mut out = (0, 0, Vec::new());
    if !dib.is_null() && !bits.is_null() {
        let px = std::slice::from_raw_parts_mut(bits as *mut u8, (w * h * 4) as usize);
        for p in px.chunks_exact_mut(4) {
            p.copy_from_slice(&[bg[2], bg[1], bg[0], 0]);
        }
        let old_bmp = SelectObject(dc, dib);
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, fg[0] as u32 | (fg[1] as u32) << 8 | (fg[2] as u32) << 16);
        TextOutW(dc, 1, 0, t.as_ptr(), t.len() as i32);
        GdiFlush();
        out = (w as usize, h as usize, px.chunks_exact(4).map(|p| [p[2], p[1], p[0]]).collect());
        SelectObject(dc, old_bmp);
        DeleteObject(dib);
    }
    SelectObject(dc, old_font);
    DeleteDC(dc);
    out
}

// ------------------------------------------------------------------ menu

unsafe fn append(menu: HMENU, flags: u32, id: usize, text: &str) {
    let w = wide(text);
    AppendMenuW(menu, flags, id, w.as_ptr());
}

fn check(on: bool) -> u32 {
    if on {
        MF_CHECKED
    } else {
        MF_UNCHECKED
    }
}

/// A round bullet on the chosen item of a group.
unsafe fn radio(menu: HMENU, id: usize) {
    CheckMenuRadioItem(menu, id as u32, id as u32, id as u32, MF_BYCOMMAND);
}

/// The tr("In-game overlay") submenu.
pub unsafe fn append_menu(menu: HMENU) {
    let sub = build_menu();
    if !sub.is_null() {
        append(menu, MF_POPUP, sub as usize, tr("In-game overlay"));
    }
}

/// Is a game filling a screen right now (whether or not the overlay is on)?
pub fn game_running() -> bool {
    with(|st| unsafe { game_in_front(&st.s, &mut st.fg).is_some() }).unwrap_or(false)
}

pub fn is_on() -> bool {
    with(|st| st.s.on).unwrap_or(false)
}

/// Everything the user chose, for the main window's page.
pub fn settings() -> Settings {
    with(|st| st.s.clone()).unwrap_or_default()
}

/// A choice made on the main window's page, applied and saved at once.
pub fn change(f: impl FnOnce(&mut Settings)) {
    with(|st| {
        let hide = st.s.hide_from_capture;
        f(&mut st.s);
        if st.s.hide_from_capture != hide {
            unsafe { set_capture(st.hwnd, st.s.hide_from_capture) };
        }
        st.changed();
    });
}

/// "Try it on my screen": the overlay for 10 seconds, game or not.
pub fn try_it() {
    on_menu(ID_PREVIEW);
}

/// The Screen list on the main window's page: what each choice is called.
pub fn screen_choices() -> Vec<(String, Screen)> {
    let mut out = vec![(tr("With the game (recommended)").to_string(), Screen::WithGame), (tr("Main screen").to_string(), Screen::Main)];
    unsafe {
        let list = screens();
        let main = main_screen();
        if list.len() > 1 {
            for (n, h) in list {
                let label = if h == main { trf("Screen {} (main)", &[&n]) } else { trf("Screen {}", &[&n]) };
                out.push((label, Screen::Number(n)));
            }
        }
    }
    out
}

/// Turn the overlay on or off (the main window's switch).
pub fn set_on(on: bool) {
    if is_on() != on {
        on_menu(ID_ON);
    }
}

unsafe fn build_menu() -> HMENU {
    let Some((s, devices)) = with(|st| (st.s.clone(), st.devices.clone())) else { return null_mut() };
    let list = screens();
    let sub = CreatePopupMenu();
    append(sub, MF_STRING | check(s.on), ID_ON, tr("Show batteries in games"));
    AppendMenuW(sub, MF_SEPARATOR, 0, null());

    let style = CreatePopupMenu();
    append(style, MF_STRING, ID_MINIMAL, tr("Minimal: icon and percentage"));
    append(style, MF_STRING, ID_DETAILED, tr("Detailed: name, percentage, time left"));
    radio(style, if s.style == Style::Minimal { ID_MINIMAL } else { ID_DETAILED });
    append(sub, MF_POPUP, style as usize, tr("Style"));

    let when = CreatePopupMenu();
    append(when, MF_STRING, ID_ALERT, tr("Only when low, for 10 seconds"));
    append(when, MF_STRING, ID_ALWAYS, tr("Always on screen"));
    radio(when, if s.when == When::Alert { ID_ALERT } else { ID_ALWAYS });
    append(sub, MF_POPUP, when as usize, tr("When"));

    let corner = CreatePopupMenu();
    for (i, c) in Corner::ALL.iter().enumerate() {
        append(corner, MF_STRING, ID_CORNER + i, c.label());
    }
    let ci = Corner::ALL.iter().position(|&c| c == s.corner).unwrap_or(0);
    radio(corner, ID_CORNER + ci);
    append(sub, MF_POPUP, corner as usize, tr("Corner"));

    let screen = CreatePopupMenu();
    append(screen, MF_STRING, ID_SCREEN_GAME, tr("With the game (recommended)"));
    append(screen, MF_STRING, ID_SCREEN_MAIN, tr("Main screen"));
    let main = main_screen();
    let mut numbers = Vec::new();
    if list.len() > 1 {
        AppendMenuW(screen, MF_SEPARATOR, 0, null());
        for (i, (n, h)) in list.iter().enumerate().take(ID_DEVICE - ID_SCREEN_N) {
            let label = if *h == main { trf("Screen {} (main)", &[n]) } else { trf("Screen {}", &[n]) };
            append(screen, MF_STRING, ID_SCREEN_N + i, &label);
            numbers.push(*n);
        }
    }
    let chosen = match s.screen {
        Screen::WithGame => ID_SCREEN_GAME,
        Screen::Main => ID_SCREEN_MAIN,
        Screen::Number(n) => numbers.iter().position(|&m| m == n).map_or(0, |i| ID_SCREEN_N + i),
    };
    if chosen != 0 {
        radio(screen, chosen);
    }
    append(sub, MF_POPUP, screen as usize, tr("Screen"));

    let size = CreatePopupMenu();
    for (i, z) in Size::ALL.iter().enumerate() {
        append(size, MF_STRING, ID_SIZE + i, z.label());
    }
    let zi = Size::ALL.iter().position(|&z| z == s.size).unwrap_or(1);
    radio(size, ID_SIZE + zi);
    append(sub, MF_POPUP, size as usize, tr("Size"));

    let devs = CreatePopupMenu();
    let mut keys = Vec::new();
    if devices.is_empty() {
        append(devs, MF_STRING | MF_GRAYED, 0, tr("No device found yet"));
    }
    for (i, d) in devices.iter().enumerate().take(ID_GAME - ID_DEVICE) {
        let name = format!("{}{}{}", d.kind.label(), colon(), d.name).replace('&', "&&");
        if d.level.is_some() {
            append(devs, MF_STRING | check(s.ticked(&d.key)), ID_DEVICE + i, &name);
        } else {
            append(devs, MF_STRING | MF_GRAYED, ID_DEVICE + i, &trf("{} \u{b7} not connected", &[&name]));
        }
        keys.push(d.key.clone());
    }
    append(sub, MF_POPUP, devs as usize, tr("Devices"));

    let games = CreatePopupMenu();
    append(games, MF_STRING | MF_GRAYED, 0, tr("Found automatically. Untick one to skip it."));
    if s.games.is_empty() {
        append(games, MF_STRING | MF_GRAYED, 0, tr("No game found yet"));
    }
    for (i, g) in s.games.iter().enumerate().take(ID_LAST - ID_GAME) {
        append(games, MF_STRING | check(!s.skipped(g)), ID_GAME + i, &g.replace('&', "&&"));
    }
    append(sub, MF_POPUP, games as usize, tr("Games"));

    AppendMenuW(sub, MF_SEPARATOR, 0, null());
    append(sub, MF_STRING | check(s.hide_from_capture), ID_HIDE, tr("Hide from streams and recordings"));
    append(sub, MF_STRING | check(s.sound), ID_SOUND, tr("Sound with the red alert"));
    AppendMenuW(sub, MF_SEPARATOR, 0, null());
    append(sub, MF_STRING, ID_PREVIEW, tr("Preview"));

    let games_list = s.games.clone();
    with(|st| {
        st.menu_devices = keys;
        st.menu_games = games_list;
        st.menu_screens = numbers;
    });
    sub
}

/// A click on one of the overlay's menu items.
pub fn on_menu(id: usize) {
    with(|st| {
        let s = &mut st.s;
        match id {
            ID_ON => s.on = !s.on,
            ID_MINIMAL => s.style = Style::Minimal,
            ID_DETAILED => s.style = Style::Detailed,
            ID_ALERT => s.when = When::Alert,
            ID_ALWAYS => s.when = When::Always,
            ID_HIDE => {
                s.hide_from_capture = !s.hide_from_capture;
                unsafe { set_capture(st.hwnd, s.hide_from_capture) };
            }
            ID_SOUND => s.sound = !s.sound,
            ID_PREVIEW => {
                st.preview = Some(Instant::now());
                st.drawn = None;
                st.tick();
                return;
            }
            ID_SCREEN_GAME => s.screen = Screen::WithGame,
            ID_SCREEN_MAIN => s.screen = Screen::Main,
            id if (ID_CORNER..ID_CORNER + 4).contains(&id) => s.corner = Corner::ALL[id - ID_CORNER],
            id if (ID_SIZE..ID_SIZE + 3).contains(&id) => s.size = Size::ALL[id - ID_SIZE],
            id if (ID_SCREEN_N..ID_DEVICE).contains(&id) => {
                if let Some(&n) = st.menu_screens.get(id - ID_SCREEN_N) {
                    s.screen = Screen::Number(n);
                }
            }
            id if (ID_DEVICE..ID_GAME).contains(&id) => {
                if let Some(k) = st.menu_devices.get(id - ID_DEVICE) {
                    s.toggle_device(k);
                }
            }
            id if (ID_GAME..=ID_LAST).contains(&id) => {
                if let Some(g) = st.menu_games.get(id - ID_GAME) {
                    s.toggle_game(g);
                }
            }
            _ => return,
        }
        st.changed();
    });
}

impl State {
    /// After a choice: save it, drop what it no longer shows, redraw.
    fn changed(&mut self) {
        save(&self.s);
        if !self.s.on {
            self.pending.clear();
            self.showing.clear();
        }
        let s = &self.s;
        self.showing.retain(|(k, _, _)| s.ticked(k));
        self.pending.retain(|(k, _)| s.ticked(k));
        self.drawn = None;
        self.tick();
    }
}

// ------------------------------------------------------------------ --snapshot

/// --snapshot: the overlay in each style and the charge reminder, at 100% and
/// 150%, over a made-up game scene (overlay-100.bmp, overlay-150.bmp), with
/// Windows' own fonts; only at `percent` if given.
pub fn snapshot(dir: &std::path::Path, percent: Option<u32>) -> String {
    let devices = om::sample_devices();
    let mut red = devices[0].clone();
    red.level = Some(9);
    red.left = Some(crate::estimate::left_text(0.25));
    let s = Settings::default();
    let mut text = GdiText::default();
    let mut out = String::new();
    let scales = percent.map_or(vec![1.0f32, 1.5], |p| vec![p as f32 / 100.0]);
    for scale in scales {
        let (w, h) = ((1280.0 * scale) as usize, (720.0 * scale) as usize);
        let mut img: Vec<[u8; 3]> = (0..w * h)
            .map(|i| {
                let (x, y) = (i % w, i / w);
                let t = y as f32 / h as f32;
                let hill = h as f32 * (0.62 + 0.06 * (x as f32 / (90.0 * scale)).sin());
                if y as f32 > hill {
                    [40, 46, 44]
                } else {
                    [(40.0 + 120.0 * t) as u8, (70.0 + 90.0 * t) as u8, (120.0 + 40.0 * t) as u8]
                }
            })
            .collect();
        let screen = Rect { l: 0, t: 0, r: w as i32, b: h as i32 };
        let mut half = devices[0].clone();
        half.level = Some(28);
        half.left = Some(crate::estimate::left_text(9.0));
        let note = om::reminder_item(&om::reminder_devices(&[devices[1].clone(), half], &s, crate::look::START_BELOW), 4.0);
        let scenes = [
            (Corner::TopLeft, Style::Detailed, When::Alert, note.into_iter().chain([om::alert_item(&red, Alert::Red, 4.0, 20)]).collect()),
            (Corner::TopRight, Style::Minimal, When::Alert, vec![om::alert_item(&devices[1], Alert::Orange, 4.0, 20), om::alert_item(&red, Alert::Red, 4.0, 20)]),
            (Corner::BottomLeft, Style::Detailed, When::Always, om::always_items(&devices, &s, |_| None)),
            (Corner::BottomRight, Style::Minimal, When::Always, om::always_items(&devices, &s, |_| None)),
        ];
        for (corner, style, when, items) in scenes {
            let Some(f) = od::render(style, when, &items, corner, scale, &mut text) else { continue };
            let (cx, cy, cw, ch) = f.content;
            let (x, y) = om::place(corner, screen, cw, ch, (om::MARGIN * scale) as i32);
            let (bgra, fw) = (&f.picture.bgra, f.picture.w);
            for yy in 0..f.picture.h {
                for xx in 0..fw {
                    let (sx, sy) = (x - cx + xx as i32, y - cy + yy as i32);
                    if sx < 0 || sy < 0 || sx as usize >= w || sy as usize >= h {
                        continue;
                    }
                    let i = (yy * fw + xx) * 4;
                    let a = bgra[i + 3] as f32 / 255.0;
                    let d = &mut img[sy as usize * w + sx as usize];
                    for k in 0..3 {
                        d[k] = (bgra[i + 2 - k] as f32 + d[k] as f32 * (1.0 - a)).min(255.0) as u8;
                    }
                }
            }
        }
        let pixels: Vec<u8> = img.iter().flat_map(|c| [c[2], c[1], c[0], 255]).collect();
        let name = format!("overlay-{}.bmp", (scale * 100.0) as u32);
        match std::fs::write(dir.join(&name), crate::panel::bmp(w as i32, h as i32, &pixels)) {
            Ok(()) => out.push_str(&format!("{name}: {w}x{h}\n")),
            Err(e) => out.push_str(&format!("{name}: {e}\n")),
        }
    }
    text.clear();
    out
}
