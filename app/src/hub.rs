//! The main window ("Open Voltray"): every device, a page for each,
//! "Add a device", "Alerts", "Make it yours" and "Settings". Drawn by
//! hub_draw.rs into a bitmap; the only real control is the name box.
//! Choices are saved (prefs.rs, look.rs), then the tray is told to apply them
//! (WM_HUB), and it sends back a fresh view.

use crate::a11y::{self, Dir, Node};
use crate::hub_draw::{self as hd, Drag, Hit, Page, Rect, SliderFor, Ui};
use crate::hub_model::{self as hm, selects_all, AddView, Press, Step, View};
use crate::look::{self, Look, SortBy};
use crate::model::Kind;
use crate::msaa::{self, Item};
use crate::overlay::GdiText;
use crate::panel::font_with;
use crate::unread::Unread;
use crate::prefs::{self, Answer, Pref, SOUNDS, SOUND_DEFAULT};
use crate::fix::{self, Fix, Seen};
use crate::{ask, scan};
use crate::i18n::{tr, trf};
use crate::winutil::{self, get_setting, light_apps, set_setting, wide};
use std::cell::{Cell, RefCell};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::WM_MOUSELEAVE;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetCapture, GetDoubleClickTime, GetFocus, ReleaseCapture, SetCapture, SetFocus, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_CONTROL, VK_ESCAPE, VK_RETURN,
    VK_TAB, GetKeyState, VK_DOWN, VK_END, VK_HOME, VK_LEFT, VK_NEXT, VK_PRIOR, VK_RIGHT, VK_SHIFT, VK_SPACE, VK_UP,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// Posted to the tray window (wParam = one of the HUB_ actions).
pub const WM_HUB: u32 = WM_APP + 5;
/// A device's choices or the app-wide alert settings changed: reload them.
pub const HUB_PREFS: usize = 1;
pub const HUB_REFRESH: usize = 2;
pub const HUB_FIX: usize = 3;
/// "Make it yours" (taskbar style, colours, theme, panel, order) or another app-wide choice changed.
pub const HUB_LOOK: usize = 4;
pub const HUB_REPORT: usize = 5;
/// Which devices are listed, or have an icon while off, changed.
pub const HUB_SHOW: usize = 6;
pub const HUB_AUTOSTART: usize = 7;
/// A device was learned in "Add a device": read it now.
pub const HUB_LEARNED: usize = 8;
/// "Update now": install the new version that's ready.
pub const HUB_UPDATE_NOW: usize = 9;

/// A screen reader pressed a control (`Hub::asked`).
const WM_ASKED: u32 = WM_APP + 1;
const CLASS: &str = "VoltrayHub";
const ID_NAME: usize = 100;
const EN_CHANGE: u32 = 0x0300;
const EN_SETFOCUS: u32 = 0x0100;
const EN_KILLFOCUS: u32 = 0x0200;
const EM_SETSEL: u32 = 0x00B1;
const EM_SETMARGINS: u32 = 0x00D3;
const EM_LIMITTEXT: u32 = 0x00C5;
const EC_LEFTMARGIN_RIGHTMARGIN: usize = 3;
/// Default size in DIPs (three cards a row) and the smallest.
const SIZE: (f32, f32) = (1280.0, 820.0);
const MIN_SIZE: (f32, f32) = (760.0, 520.0);
/// How far the pointer moves before a press on a card becomes a drag, in pixels.
const DRAG_START: f32 = 6.0;

/// A menu shown at a control.
enum MenuFor {
    Sort,
    Language,
    Card(String),
    Sound(String),
    OverlayScreen,
    OverlayGames,
}

/// What a click leaves to do once the window's state is let go (menus and
/// message boxes run their own message loop).
enum After {
    Nothing,
    Menu(MenuFor, Option<Rect>),
    /// Turning updates on asks first.
    AskUpdates(crate::look::Updates),
    FocusName,
}

struct Hub {
    hwnd: HWND,
    owner: HWND,
    name_box: HWND,
    name_font: HFONT,
    /// Height of a line in the name box's font, in pixels.
    name_line: i32,
    view: View,
    ui: Ui,
    scale: f32,
    dark: bool,
    text: GdiText,
    hits: Vec<(Rect, Hit)>,
    content_h: f32,
    sliders: Vec<((f32, f32), SliderFor)>,
    /// While a card is dragged: where it would go.
    drop: Option<Option<String>>,
    /// What the left button went down on, and where.
    pressed: Option<Hit>,
    press_at: (f32, f32),
    sliding: Option<SliderFor>,
    tracking: bool,
    /// Give the name box the keyboard once it's on screen ("Rename").
    focus_name: bool,
    /// "Add a device": what's found and where the scan is.
    add: AddView,
    listen: Option<scan::Listen>,
    picks: Vec<scan::Pick>,
    ifaces: Vec<(u16, u16)>,
    /// "My device isn't recognised": what's picked, and this PC's devices.
    ask: ask::State,
    pc: ask::Pc,
    /// Connected devices without a level, and when they were last looked for.
    unread: Vec<Unread>,
    looked: std::time::Instant,
    /// Brand and model, typed on "Help add this device".
    typed: String,
    /// "Fix a problem": what the last check read, and whether one is running.
    seen: Option<Seen>,
    checking: bool,
    /// What's on the page, for the keyboard and screen readers.
    nodes: Vec<Node<Hit>>,
    /// The page they're from, and what the focused one said last.
    said: (Option<Page>, Option<Item>),
    /// A control a screen reader pressed.
    asked: Option<Hit>,
}

thread_local! {
    /// When the name box was last double-clicked.
    static NAME_DOUBLE: Cell<Option<u32>> = const { Cell::new(None) };
    static HUB: RefCell<Option<Hub>> = const { RefCell::new(None) };
    /// Colours for the name box (text, background, brush), read while the hub is busy.
    static NAME_COLORS: Cell<(u32, u32, HBRUSH)> = const { Cell::new((0, 0, null_mut())) };
    /// Set while the name box's text is set from here, so it isn't saved back.
    static SETTING_NAME: Cell<bool> = const { Cell::new(false) };
}

fn with<R>(f: impl FnOnce(&mut Hub) -> R) -> Option<R> {
    HUB.with(|h| h.try_borrow_mut().ok().and_then(|mut g| g.as_mut().map(f)))
}

fn colorref(c: [f32; 3]) -> u32 {
    let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
    b(c[0]) | b(c[1]) << 8 | b(c[2]) << 16
}

pub fn is_open() -> bool {
    HUB.with(|h| h.borrow().is_some())
}

/// Open the window (or bring it to the front), on a page if `page` is given.
pub fn open(owner: HWND, view: View, page: Option<Page>) {
    let existing = with(|h| {
        h.set_view(view.clone());
        if let Some(p) = &page {
            h.go(p.clone());
        }
        h.hwnd
    });
    if let Some(hwnd) = existing {
        unsafe {
            if IsIconic(hwnd) != 0 {
                ShowWindow(hwnd, SW_RESTORE);
            }
            SetForegroundWindow(hwnd);
        }
        redraw();
        return;
    }
    unsafe { create(owner, view, page) };
}

/// New readings or choices: redraw with them.
pub fn update(view: View) {
    if with(|h| h.set_view(view)).is_some() {
        redraw();
    }
}

/// "Fix a problem" has its answer. Given back while the window is busy.
pub fn checked(seen: Seen) -> Result<(), Seen> {
    let mut seen = Some(seen);
    if !is_open() {
        return Ok(());
    }
    with(|h| {
        h.seen = seen.take();
        h.checking = false;
    });
    redraw();
    seen.map_or(Ok(()), Err)
}

pub fn close() {
    if let Some(hwnd) = HUB.with(|h| h.borrow().as_ref().map(|h| h.hwnd)) {
        unsafe { DestroyWindow(hwnd) };
    }
}

/// A press in the name box, before Windows hands it to it: select the whole
/// name when it's to be replaced (`selects_all`). True when taken.
fn press_name(msg: &MSG) -> bool {
    let Some((name_box, untouched)) = with(|h| (h.name_box, h.name_untouched())) else { return false };
    if msg.hwnd != name_box {
        return false;
    }
    let press = if msg.message == WM_LBUTTONDBLCLK {
        Press::Double
    } else if NAME_DOUBLE.with(|t| t.take()).is_some_and(|t| msg.time.wrapping_sub(t) <= unsafe { GetDoubleClickTime() }) {
        Press::Triple
    } else if unsafe { GetFocus() } != name_box {
        Press::First
    } else {
        Press::Again
    };
    if press == Press::Double {
        NAME_DOUBLE.with(|t| t.set(Some(msg.time)));
    }
    if !selects_all(press, untouched) {
        return false;
    }
    unsafe {
        SetFocus(name_box);
        SendMessageW(name_box, EM_SETSEL, 0, -1);
    }
    true
}

/// Keys for the name box, before Windows hands them to it: Enter, Esc and
/// Tab leave the box (what's typed is already saved), Ctrl+A selects it all.
/// True when taken.
pub fn pre_translate(msg: &MSG) -> bool {
    if matches!(msg.message, WM_LBUTTONDOWN | WM_LBUTTONDBLCLK) {
        return press_name(msg);
    }
    if msg.message != WM_KEYDOWN {
        return false;
    }
    let Some((name_box, hwnd)) = with(|h| (h.name_box, h.hwnd)) else { return false };
    if msg.hwnd != name_box {
        return false;
    }
    if msg.wParam == VK_TAB as usize {
        // On to the next control, as from any other.
        unsafe { SetFocus(hwnd) };
        with(|h| {
            let at = h.nodes.iter().position(|n| n.hit == Some(Hit::Name));
            h.ui.focus = at.and_then(|i| h.id(i));
        });
        key(hwnd, VK_TAB);
        return true;
    }
    if [VK_RETURN, VK_ESCAPE].iter().any(|&k| msg.wParam == k as usize) {
        unsafe { SetFocus(hwnd) };
        return true;
    }
    // Ctrl+A: Windows' plain text box doesn't know it.
    if msg.wParam == b'A' as usize && unsafe { GetKeyState(VK_CONTROL as i32) } < 0 {
        unsafe { SendMessageW(name_box, EM_SETSEL, 0, -1) };
        return true;
    }
    false
}

/// A key pressed in the window: Tab and the arrows move between controls,
/// Enter and Space press them, Page Up and Down scroll, Esc goes back.
fn key(hwnd: HWND, vk: u16) {
    let shift = unsafe { GetKeyState(VK_SHIFT as i32) } < 0;
    let todo = with(|h| {
        let at = h.focused();
        let slider = at.is_some_and(|i| h.nodes[i].role == a11y::Role::Slider);
        match vk {
            VK_ESCAPE => {
                if h.ui.drag.take().is_none() {
                    let from = h.ui.page.clone();
                    let up = from.up();
                    // Back on the card it came from.
                    h.ui.focus = match from {
                        Page::Device(k) => Some((false, Hit::Open(k))),
                        _ => None,
                    };
                    h.go(up);
                }
            }
            VK_TAB => return h.focus(a11y::step(&h.nodes, at, shift)),
            VK_LEFT | VK_RIGHT if slider && h.ui.ring => {
                let which = match h.nodes[at.unwrap_or(0)].hit {
                    Some(Hit::Slider) => SliderFor::Device,
                    Some(Hit::DefaultSlider) => SliderFor::Default,
                    _ => SliderFor::Start,
                };
                h.nudge(which, if vk == VK_LEFT { -5 } else { 5 });
            }
            VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN => {
                let dir = match vk {
                    VK_LEFT => Dir::Left,
                    VK_RIGHT => Dir::Right,
                    VK_UP => Dir::Up,
                    _ => Dir::Down,
                };
                return match at.filter(|_| h.ui.ring) {
                    Some(i) => h.focus(a11y::toward(&h.nodes, i, dir)),
                    None => {
                        h.scroll_by(match dir {
                            Dir::Up => -64.0,
                            Dir::Down => 64.0,
                            _ => 0.0,
                        });
                        After::Nothing
                    }
                };
            }
            VK_PRIOR | VK_NEXT => {
                let page = h.client().1 as f32 / h.scale * 0.85;
                h.scroll_by(if vk == VK_PRIOR { -page } else { page });
            }
            VK_HOME => h.ui.scroll = 0.0,
            VK_END => h.ui.scroll = h.max_scroll(),
            VK_RETURN | VK_SPACE => {
                if let Some(hit) = at.filter(|_| h.ui.ring).and_then(|i| h.nodes[i].hit.clone()) {
                    return h.click(hit);
                }
            }
            _ => {}
        }
        After::Nothing
    });
    if let Some(a) = todo {
        unsafe { after(hwnd, a) };
    }
}

/// The page for a screen reader. The name box answers for itself.
const READER: msaa::Source = msaa::Source {
    count: || with(|h| h.nodes.len()).unwrap_or(0),
    item: |i| with(|h| h.nodes.get(i).map(Item::from)).flatten(),
    focus: || with(|h| h.focused()).flatten(),
    act: |i| {
        with(|h| {
            h.asked = h.nodes.get(i).and_then(|n| n.hit.clone());
            unsafe { PostMessageW(h.hwnd, WM_ASKED, 0, 0) };
        });
    },
};

unsafe fn register_class() {
    let hinstance = GetModuleHandleW(null());
    let class = wide(CLASS);
    // The app icon embedded by build.rs (resource 1), when there is one.
    let icon = LoadIconW(hinstance, 1 as _);
    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style: 0,
        lpfnWndProc: Some(wndproc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hinstance,
        hIcon: icon,
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        hbrBackground: null_mut(),
        lpszMenuName: null(),
        lpszClassName: class.as_ptr(),
        hIconSm: icon,
    };
    RegisterClassExW(&wc);
}

unsafe fn create(owner: HWND, view: View, page: Option<Page>) {
    register_class();
    let (class, title) = (wide(CLASS), wide("Voltray"));
    let hwnd = CreateWindowExW(
        0,
        class.as_ptr(),
        title.as_ptr(),
        WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
        CW_USEDEFAULT,
        CW_USEDEFAULT,
        100,
        100,
        null_mut(),
        null_mut(),
        GetModuleHandleW(null()),
        null(),
    );
    if hwnd.is_null() {
        return;
    }
    let edit_class = wide("EDIT");
    let empty = wide("");
    let name_box = CreateWindowExW(
        0,
        edit_class.as_ptr(),
        empty.as_ptr(),
        WS_CHILD | ES_AUTOHSCROLL as u32,
        0,
        0,
        10,
        10,
        hwnd,
        ID_NAME as HMENU,
        GetModuleHandleW(null()),
        null(),
    );
    SendMessageW(name_box, EM_LIMITTEXT, prefs::NAME_MAX, 0);
    SendMessageW(name_box, EM_SETMARGINS, EC_LEFTMARGIN_RIGHTMARGIN, 0);
    msaa::name_control(name_box, tr("Name"));

    let scale = GetDpiForWindow(hwnd).max(96) as f32 / 96.0;
    let dark = view.look.dark(light_apps());
    let hub = Hub {
        hwnd,
        owner,
        name_box,
        name_font: null_mut(),
        name_line: 20,
        view,
        ui: Ui { live_name: true, ..Ui::default() },
        scale,
        dark,
        text: GdiText::opaque(scale),
        hits: Vec::new(),
        content_h: 0.0,
        sliders: Vec::new(),
        drop: None,
        pressed: None,
        press_at: (0.0, 0.0),
        sliding: None,
        tracking: false,
        focus_name: false,
        add: AddView::default(),
        listen: None,
        picks: Vec::new(),
        ifaces: Vec::new(),
        ask: ask::State::default(),
        pc: ask::Pc::default(),
        unread: Vec::new(),
        looked: std::time::Instant::now(),
        typed: String::new(),
        seen: None,
        checking: false,
        nodes: Vec::new(),
        said: (None, None),
        asked: None,
    };
    HUB.with(|h| *h.borrow_mut() = Some(hub));
    with(|h| {
        h.restyle();
        h.go(page.unwrap_or(Page::List));
        h.fill_name_box();
    });

    // Centred on the screen the pointer is on, inside its work area.
    let mut pt = POINT { x: 0, y: 0 };
    GetCursorPos(&mut pt);
    let mon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
    let mut mi: MONITORINFO = std::mem::zeroed();
    mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    GetMonitorInfoW(mon, &mut mi);
    let wk = mi.rcWork;
    let (ww, wh) = (wk.right - wk.left, wk.bottom - wk.top);
    let w = ((SIZE.0 * scale) as i32).min(ww - 40);
    let h = ((SIZE.1 * scale) as i32).min(wh - 40);
    SetWindowPos(hwnd, null_mut(), wk.left + (ww - w) / 2, wk.top + (wh - h) / 2, w, h, SWP_NOZORDER);
    ShowWindow(hwnd, SW_SHOW);
    SetForegroundWindow(hwnd);
}

/// A menu at a control (below it) or at the pointer; returns the chosen id, 0 for none.
unsafe fn popup(hwnd: HWND, items: &[(usize, String, bool)], at: Option<Rect>) -> usize {
    let menu = CreatePopupMenu();
    for (id, label, checked) in items {
        let w = wide(label);
        let grey = if *id == 0 { MF_GRAYED } else { 0 };
        AppendMenuW(menu, MF_STRING | grey | if *checked { MF_CHECKED } else { MF_UNCHECKED }, *id, w.as_ptr());
    }
    let mut pt = POINT { x: 0, y: 0 };
    match at {
        Some(r) => {
            pt = POINT { x: r.x as i32, y: (r.y + r.h) as i32 };
            ClientToScreen(hwnd, &mut pt);
        }
        None => {
            GetCursorPos(&mut pt);
        }
    }
    winutil::menu_theme(with(|h| h.dark).unwrap_or(true));
    let chosen = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_NONOTIFY | TPM_LEFTALIGN | TPM_TOPALIGN, pt.x, pt.y, 0, hwnd, null()) as usize;
    DestroyMenu(menu);
    chosen
}

impl Hub {
    /// Fonts, colours and the title bar for the current scale and theme.
    unsafe fn restyle(&mut self) {
        let pal = hd::pal(self.dark);
        let dark: i32 = self.dark as i32;
        DwmSetWindowAttribute(self.hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE as u32, &dark as *const i32 as *const _, 4);
        // The title bar in the window's own colour (Windows 11; ignored before).
        let caption = colorref(pal.bg);
        DwmSetWindowAttribute(self.hwnd, DWMWA_CAPTION_COLOR as u32, &caption as *const u32 as *const _, 4);

        if !self.name_font.is_null() {
            DeleteObject(self.name_font);
        }
        self.name_font = font_with(&["Segoe UI Variable Text", "Segoe UI"], -(14.0 * self.scale).round() as i32, 400, CLEARTYPE_QUALITY as u32);
        SendMessageW(self.name_box, WM_SETFONT, self.name_font as usize, 1);
        let dc = GetDC(self.name_box);
        let old = SelectObject(dc, self.name_font);
        let mut tm: TEXTMETRICW = std::mem::zeroed();
        GetTextMetricsW(dc, &mut tm);
        SelectObject(dc, old);
        ReleaseDC(self.name_box, dc);
        self.name_line = tm.tmHeight.max(1);

        let (_, _, old_brush) = NAME_COLORS.with(|c| c.get());
        if !old_brush.is_null() {
            DeleteObject(old_brush);
        }
        let bg = colorref(pal.field);
        NAME_COLORS.with(|c| c.set((colorref(pal.text), bg, CreateSolidBrush(bg))));
        self.text.clear();
        self.text = GdiText::opaque(self.scale);
        InvalidateRect(self.hwnd, null(), 0);
    }

    /// A fresh view from the tray; the theme may have changed with it.
    fn set_view(&mut self, view: View) {
        // The first answers are in, or one more round: is anything new connected?
        let first = view.polled && !self.view.polled;
        self.view = view;
        let shown = matches!(self.ui.page, Page::List | Page::Help(_)) && unsafe { IsIconic(self.hwnd) } == 0;
        if shown && (first || self.looked.elapsed().as_secs() >= 15) {
            self.find();
        }
        let dark = self.view.look.dark(light_apps());
        if dark != self.dark {
            self.dark = dark;
            unsafe { self.restyle() };
        }
    }

    fn device_key(&self) -> Option<&str> {
        match &self.ui.page {
            Page::Device(k) => Some(k.as_str()),
            _ => None,
        }
    }

    fn go(&mut self, page: Page) {
        if self.ui.page != page {
            // A scan ends with its page.
            self.listen = None;
            self.ask.listening = None;
            self.ask.copied = false;
            self.ui.works = None;
            if matches!(self.add.step, Step::Listening { .. }) {
                self.add.step = Step::Ready;
            }
        }
        if matches!(page, Page::List | Page::Add | Page::Ask | Page::Help(_)) {
            self.find();
        }
        if let (Page::Help(k), true) = (&page, self.ui.page != page) {
            // USB: the name its maker gave it. A Bluetooth name may be its owner's.
            self.typed = self.unread.iter().find(|u| &u.key == k && !u.bluetooth()).map(|u| u.name.clone()).unwrap_or_default();
            self.focus_name = self.typed.is_empty();
        }
        if page == Page::Fix {
            self.check();
        }
        if self.ui.page != page {
            self.ui.page = page;
            self.ui.scroll = 0.0;
            self.ui.hover = None;
            self.ui.drag = None;
            self.fill_name_box();
        }
    }

    /// What's plugged in may have changed: look again.
    fn find(&mut self) {
        self.looked = std::time::Instant::now();
        let added = self.view.devices.iter().map(|d| (d.key.clone(), d.e.name.clone(), d.source.clone(), d.e.kind)).collect();
        scan::find(self.hwnd as usize, added);
    }

    /// "Is this level right?": kept, so it's asked once. Yes shows what they
    /// can share, No opens "My device isn't recognised" on it.
    fn answer(&mut self, answer: Answer) {
        let Some(key) = self.device_key().map(str::to_string) else { return };
        self.change(&key, |p, _| p.right = Some(answer));
        match answer {
            Answer::Yes => {
                self.ui.works = self.view.devices.iter().find(|d| d.key == key).map(|d| ask::works(d, &self.pc));
                // Its USB ids and the Windows version, if this PC wasn't looked at yet.
                self.find();
            }
            Answer::No => {
                self.ask.pick(&key, &self.view.devices);
                self.ask.problem = ask::Problem::Level;
                self.go(Page::Ask);
            }
            Answer::Closed => {}
        }
    }

    /// "Fix a problem": ask every device again.
    fn check(&mut self) {
        self.checking = true;
        self.post(HUB_FIX);
    }

    /// The button of one thing found.
    fn fix(&mut self, f: Fix) {
        match f {
            Fix::Check(_) => self.check(),
            Fix::ShowKind(k) => {
                set_setting(k.show_setting().0, 1);
                if let Some(i) = Kind::ALL.iter().position(|x| *x == k) {
                    self.view.show[i] = true;
                }
                self.post(HUB_SHOW);
            }
            Fix::ShowOff => self.set_hide_offline(false),
            Fix::Ask(k) => {
                self.ask.pick(&k, &self.view.devices);
                self.go(Page::Ask);
            }
            Fix::Bluetooth(_) => winutil::open("ms-settings:bluetooth"),
            Fix::Taskbar => winutil::open("ms-settings:taskbar"),
            Fix::Open(k) => self.go(Page::Device(k)),
            Fix::AddDevice => self.go(Page::Add),
        }
    }

    fn set_hide_offline(&mut self, on: bool) {
        set_setting("HideOffline", on as u32);
        self.view.hide_offline = on;
        self.post(HUB_SHOW);
    }

    /// "Help add this device" still has the name filled in from USB.
    fn name_untouched(&self) -> bool {
        matches!(&self.ui.page, Page::Help(k) if self.unread.iter().any(|u| u.key == *k && !u.name.is_empty() && u.name == self.typed))
    }

    /// Put the device's name in the name box (only when its page opens, so
    /// typing is never interrupted).
    fn fill_name_box(&self) {
        let name = self
            .device_key()
            .and_then(|k| self.view.devices.iter().find(|d| d.key == k))
            .map(|d| d.e.name.clone())
            .unwrap_or_default();
        let name = if matches!(self.ui.page, Page::Help(_)) { self.typed.clone() } else { name };
        let w = wide(&name);
        SETTING_NAME.with(|s| s.set(true));
        unsafe { SetWindowTextW(self.name_box, w.as_ptr()) };
        SETTING_NAME.with(|s| s.set(false));
    }

    fn client(&self) -> (i32, i32) {
        let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        unsafe { GetClientRect(self.hwnd, &mut r) };
        (r.right - r.left, r.bottom - r.top)
    }

    fn max_scroll(&self) -> f32 {
        let (_, h) = self.client();
        (self.content_h - h as f32 / self.scale).max(0.0)
    }

    fn scroll_by(&mut self, by: f32) {
        self.ui.scroll = (self.ui.scroll + by).clamp(0.0, self.max_scroll());
    }

    /// What `ui.focus` calls node `i`.
    fn id(&self, i: usize) -> Option<(bool, Hit)> {
        self.nodes.get(i).and_then(|n| n.hit.clone().map(|hit| (n.nav, hit)))
    }

    /// The node the keyboard is on.
    fn focused(&self) -> Option<usize> {
        let (nav, hit) = self.ui.focus.as_ref()?;
        self.nodes.iter().position(|n| n.nav == *nav && n.hit.as_ref() == Some(hit))
    }

    /// Put the keyboard on node `i`, scrolled into sight.
    fn focus(&mut self, i: Option<usize>) -> After {
        let Some((i, id)) = i.and_then(|i| self.id(i).map(|id| (i, id))) else { return After::Nothing };
        self.ui.ring = true;
        if !id.0 {
            let by = a11y::reveal(self.nodes[i].rect, self.client().1 as f32, 24.0 * self.scale);
            self.scroll_by(by / self.scale);
        }
        let name = id.1 == Hit::Name;
        self.ui.focus = Some(id);
        self.said.1 = Some(Item::from(&self.nodes[i]));
        if name {
            return After::FocusName;
        }
        msaa::focused(self.hwnd, i);
        After::Nothing
    }

    /// After drawing: the keyboard stays on something that's still there, and
    /// screen readers hear what changed.
    fn settle(&mut self) {
        let page = Some(self.ui.page.clone());
        let moved = self.said.0 != page;
        self.said.0 = page;
        if moved {
            msaa::rebuilt(self.hwnd);
        }
        if !self.ui.ring {
            return;
        }
        match self.focused() {
            Some(i) => {
                let now = Item::from(&self.nodes[i]);
                if moved && !self.nodes[i].nav {
                    self.focus(Some(i));
                    unsafe { InvalidateRect(self.hwnd, null(), 0) };
                } else if let Some(was) = &self.said.1 {
                    msaa::changed(self.hwnd, i, was, &now);
                }
                self.said.1 = Some(now);
            }
            // Its control went away: the first one of the page.
            None => {
                let first = a11y::first_in_page(&self.nodes).filter(|&i| self.nodes[i].hit != Some(Hit::Name));
                self.focus(first);
                unsafe { InvalidateRect(self.hwnd, null(), 0) };
            }
        }
    }

    /// Move a slider by a step, from the keyboard.
    fn nudge(&mut self, which: SliderFor, by: i32) {
        let now = match which {
            SliderFor::Device => self.device_key().and_then(|k| self.view.devices.iter().find(|d| d.key == k)).map_or(0, |d| d.e.warn),
            SliderFor::Default => self.view.defaults.warn,
            SliderFor::Start => self.view.look.start_below,
        };
        self.set_level(which, (now as i32 + by).clamp(prefs::WARN_MIN as i32, prefs::WARN_MAX as i32) as u8);
    }

    fn post(&self, action: usize) {
        unsafe { PostMessageW(self.owner, WM_HUB, action, 0) };
    }

    /// Change one device's choices, save them, and tell the tray.
    fn change(&mut self, key: &str, f: impl FnOnce(&mut Pref, &hm::Device)) {
        let Some(d) = self.view.devices.iter().find(|d| d.key == key) else { return };
        let mut all = prefs::load();
        let mut p = all.get(key);
        f(&mut p, d);
        // Shown at once; the tray sends the full view back.
        let e = p.effective(&d.model, d.kind, self.view.defaults);
        all.set(key, p);
        prefs::save(&all);
        if let Some(d) = self.view.devices.iter_mut().find(|d| d.key == key) {
            d.e = e;
        }
        hm::arrange(&mut self.view.devices, &self.view.look);
        self.post(HUB_PREFS);
    }

    /// An in-game overlay choice: the overlay applies and saves it.
    fn overlay(&mut self, f: impl FnOnce(&mut crate::overlay_model::Settings)) {
        crate::overlay::change(f);
        self.view.overlay = crate::overlay::settings();
    }

    /// Save an app-wide choice and tell the tray.
    fn set_look(&mut self, look: Look) {
        look::save(&look);
        crate::i18n::apply(look.language);
        self.view.look = look;
        hm::arrange(&mut self.view.devices, &self.view.look);
        let dark = self.view.look.dark(light_apps());
        if dark != self.dark {
            self.dark = dark;
            unsafe { self.restyle() };
        }
        self.post(HUB_LOOK);
    }

    fn click(&mut self, hit: Hit) -> After {
        let key = self.device_key().map(str::to_string);
        let rect = hd::rect_of(&self.hits, &hit);
        let mut look = self.view.look.clone();
        match hit {
            Hit::Go(page) => self.go(page),
            Hit::Back => self.go(Page::List),
            Hit::Sort => return After::Menu(MenuFor::Sort, rect),
            Hit::Language => return After::Menu(MenuFor::Language, rect),
            Hit::Refresh => self.post(HUB_REFRESH),
            Hit::Remind | Hit::CancelRemind => {
                look.remind_at = match look.remind_at {
                    Some(t) if t > self.view.now => None,
                    _ if matches!(hit, Hit::CancelRemind) => None,
                    _ => Some(hm::remind_time(self.view.now, self.view.tz)),
                };
                self.set_look(look);
            }
            Hit::Open(k) => self.go(Page::Device(k)),
            Hit::More(k) => return After::Menu(MenuFor::Card(k), rect),
            Hit::ShowHidden => self.ui.show_hidden = !self.ui.show_hidden,
            Hit::Range(r) => self.ui.range = r,
            // Focus moves outside `click`.
            Hit::Name => return After::FocusName,
            Hit::Icon(k) => {
                if let Some(key) = key {
                    self.change(&key, |p, d| p.icon = (k != d.kind).then_some(k));
                }
            }
            Hit::Color(i) => {
                if let Some(key) = key {
                    self.change(&key, |p, _| p.color = Some(i as u8));
                }
            }
            Hit::Tray => {
                if let Some(key) = key {
                    self.change(&key, |p, d| p.tray = if d.e.tray { Some(false) } else { None });
                }
            }
            Hit::LowAlert => {
                if let Some(key) = key {
                    self.change(&key, |p, d| p.low_alert = Some(!d.e.low_alert));
                }
            }
            Hit::Charged => {
                if let Some(key) = key {
                    self.change(&key, |p, d| p.charged_alert = Some(!d.e.charged_alert));
                }
            }
            Hit::PadLevel => {
                let on = !self.view.devices.iter().any(|d| d.asks == Some(true));
                set_setting(crate::playstation::ALLOWED, on as u32);
                for d in self.view.devices.iter_mut().filter(|d| d.asks.is_some()) {
                    d.asks = Some(on);
                }
                self.post(HUB_REFRESH);
            }
            Hit::Sound => {
                if let Some(key) = key {
                    return After::Menu(MenuFor::Sound(key), rect);
                }
            }
            // Sliders move on the button going down.
            Hit::Slider | Hit::DefaultSlider | Hit::StartSlider => {}
            Hit::TrayStyle(s) => {
                look.tray = s;
                self.set_look(look);
            }
            Hit::IconSize(z) => {
                look.icon_size = z;
                self.set_look(look);
            }
            Hit::Colours(c) => {
                look.colours = c;
                self.set_look(look);
            }
            Hit::Theme(t) => {
                look.theme = t;
                self.set_look(look);
            }
            Hit::Panel(p) => {
                look.panel = p;
                self.set_look(look);
            }
            Hit::QuietGames => {
                look.quiet_games = !look.quiet_games;
                self.set_look(look);
            }
            Hit::Evening => {
                look.evening = !look.evening;
                self.set_look(look);
            }
            Hit::Updates(mode) => {
                // Off is one click; turning them on from Off asks first.
                if mode != look.updates {
                    if mode.on() && !look.updates.on() {
                        return After::AskUpdates(mode);
                    }
                    look.updates = mode;
                    self.set_look(look);
                }
            }
            Hit::UpdateNow => self.post(HUB_UPDATE_NOW),
            Hit::StartReminder => {
                look.start_reminder = !look.start_reminder;
                self.set_look(look);
            }
            Hit::DefaultLow | Hit::DefaultCharged => {
                let (name, on) = if hit == Hit::DefaultLow {
                    ("LowAlerts", &mut self.view.defaults.low_alerts)
                } else {
                    ("ChargedAlerts", &mut self.view.defaults.charged_alerts)
                };
                *on = !*on;
                set_setting(name, *on as u32);
                self.post(HUB_PREFS);
            }
            Hit::Overlay => {
                crate::overlay::set_on(!self.view.overlay.on);
                self.view.overlay = crate::overlay::settings();
                self.post(HUB_PREFS);
            }
            Hit::OvStyle(st) => self.overlay(|s| s.style = st),
            Hit::OvWhen(w) => self.overlay(|s| s.when = w),
            Hit::OvCorner(c) => self.overlay(|s| s.corner = c),
            Hit::OvSize(z) => self.overlay(|s| s.size = z),
            Hit::OvHide => self.overlay(|s| s.hide_from_capture = !s.hide_from_capture),
            Hit::OvSound => self.overlay(|s| s.sound = !s.sound),
            Hit::OvDevice(k) => self.overlay(|s| s.toggle_device(&k)),
            Hit::OvScreen => return After::Menu(MenuFor::OverlayScreen, rect),
            Hit::OvGames => return After::Menu(MenuFor::OverlayGames, rect),
            Hit::OvTry => crate::overlay::try_it(),
            Hit::Autostart => {
                self.view.autostart = !self.view.autostart;
                self.post(HUB_AUTOSTART);
            }
            Hit::HideOff => self.set_hide_offline(!self.view.hide_offline),
            Hit::Fix(f) => self.fix(f),
            Hit::Report => self.post(HUB_REPORT),
            Hit::Issues => winutil::open(crate::help::ISSUES_PAGE),
            Hit::Discord => winutil::open(crate::discord::INVITE),
            Hit::Found(k) => {
                if self.add.found.iter().any(|f| f.key == k && f.added) {
                    self.go(Page::Device(k));
                } else {
                    self.listen = None;
                    self.add.target = Some(k);
                    self.add.step = Step::Ready;
                    self.add.candidates.clear();
                    self.add.note = None;
                }
            }
            Hit::StartScan | Hit::ScanAgain => self.start_scan(),
            Hit::ShowCaught => {
                if let Some(l) = &self.listen {
                    l.stop();
                }
            }
            Hit::CancelScan => {
                self.listen = None;
                self.add.step = Step::Ready;
            }
            Hit::Candidate(i) => self.ui.pick = i,
            Hit::UseThis => self.learn(),
            Hit::Right(answer) => self.answer(answer),
            // Exactly the lines on screen.
            Hit::ShareGitHub => {
                if let Some(w) = &mut self.ui.works {
                    winutil::open(&w.link());
                    w.shared = Some(ask::Shared::GitHub);
                }
            }
            Hit::ShareDiscord => {
                if let Some(w) = &mut self.ui.works {
                    // Not copied: no page to paste nothing in.
                    if winutil::copy_text(self.hwnd, &w.plain()) {
                        winutil::open(crate::discord::INVITE);
                        w.shared = Some(ask::Shared::Discord);
                    }
                }
            }
            Hit::ShareClose => self.ui.works = None,
            Hit::AskFor(k) => self.fix(Fix::Ask(k)),
            Hit::AskPick(k) if self.unread.iter().any(|u| u.key == k && u.bluetooth()) => self.go(Page::Help(k)),
            Hit::AskPick(k) => {
                if self.ask.target.as_ref() != Some(&k) {
                    self.listen = None;
                    self.ask.listening = None;
                }
                self.ask.pick(&k, &self.view.devices);
            }
            Hit::AskProblem(p) => {
                self.ask.problem = p;
                self.ask.copied = false;
            }
            Hit::AskTick => {
                self.ask.with_scan = !self.ask.with_scan;
                self.ask.copied = false;
            }
            Hit::AskScan => {
                let target = self.asking().and_then(|k| ask::ids_for(&k, &self.pc.hid));
                if let Some((vid, pid)) = target {
                    self.listen = Some(scan::listen(self.hwnd as usize, vid, pid));
                    self.ask.listening = Some((scan::SCAN_SECS, 0));
                    self.ask.scan = None;
                }
            }
            Hit::AskStop => {
                self.listen = None;
                self.ask.listening = None;
            }
            Hit::HelpGitHub => {
                if let Some(h) = &self.view.help {
                    winutil::open(&h.link());
                }
            }
            Hit::HelpDiscord => {
                if let Some(h) = &self.view.help {
                    // Not copied: no page to paste nothing in.
                    self.ask.copied = winutil::copy_text(self.hwnd, &h.plain());
                    if self.ask.copied {
                        winutil::open(crate::discord::INVITE);
                    }
                }
            }
            Hit::HideUnread(k) => self.hide_unread(&k),
            Hit::AskCopy => self.ask.copied = winutil::copy_text(self.hwnd, &ask::plain(&self.view.ask)),
            // Exactly the lines on screen.
            Hit::AskOpen => winutil::open(&ask::link(&self.view.ask.title, &self.view.ask.rows)),
        }
        After::Nothing
    }

    /// The device the report being written is about.
    fn asking(&self) -> Option<String> {
        match &self.ui.page {
            Page::Help(k) => Some(k.clone()),
            _ => self.ask.target.clone(),
        }
    }

    /// Hide a connected device without a level, or show it again.
    fn hide_unread(&mut self, key: &str) {
        let Some(u) = self.unread.iter_mut().find(|u| u.key == key) else { return };
        u.hidden = !u.hidden;
        let mut all = prefs::load();
        let mut p = all.get(key);
        p.hidden = u.hidden.then_some(true);
        all.set(key, p);
        prefs::save(&all);
    }

    fn start_scan(&mut self) {
        let Some((vid, pid)) = self.add.target.as_deref().and_then(scan::parse_scan_key) else { return };
        self.listen = Some(scan::listen(self.hwnd as usize, vid, pid));
        self.add.step = Step::Listening { secs_left: scan::SCAN_SECS, caught: 0 };
        self.add.candidates.clear();
        self.add.note = None;
        self.picks.clear();
    }

    /// The scan moved on, or "Found on this PC" is ready.
    fn on_scan(&mut self) {
        if let Some((list, mut unread, pc)) = scan::take_found() {
            let prefs = prefs::load();
            for u in &mut unread {
                u.hidden = prefs.get(&u.key).hidden == Some(true);
            }
            self.add.found = list;
            self.unread = unread;
            self.pc = pc;
            // Not shared yet: the report with what was just found.
            if let Some(w) = self.ui.works.as_mut().filter(|w| w.shared.is_none()) {
                if let Some(d) = self.view.devices.iter().find(|d| d.key == w.key) {
                    *w = ask::works(d, &self.pc);
                }
            }
            if self.ui.page == Page::Ask && self.ask.target.is_none() {
                // Most likely the one they came for.
                if let Some(f) = self.add.found.iter().find(|f| !f.added) {
                    self.ask.pick(&f.key, &self.view.devices);
                }
            }
        }
        let Some(l) = &self.listen else { return };
        let (secs_left, caught, done) = l.progress();
        let asking = matches!(self.ui.page, Page::Ask | Page::Help(_));
        if !done {
            if asking {
                self.ask.listening = Some((secs_left, caught));
            } else {
                self.add.step = Step::Listening { secs_left, caught };
            }
            return;
        }
        let (shapes, ifaces, opened) = l.take();
        self.listen = None;
        let picks = scan::analyse(&shapes);
        // Kept for the report on this device, from either page.
        let lines = ask::scan_lines(&shapes, &picks, &ifaces, opened);
        self.ask.scan = if asking { self.asking() } else { self.add.target.clone() }.map(|k| (k, lines));
        if asking {
            self.ask.listening = None;
            self.ask.with_scan = true;
            self.ask.copied = false;
            return;
        }
        self.picks = picks;
        self.ifaces = ifaces;
        self.add.candidates = self.picks.iter().map(scan::Pick::candidate).collect();
        self.add.step = Step::Pick;
        self.ui.pick = 0;
        self.add.note = (opened == 0).then(|| tr("Windows didn't let Voltray listen to this device: it may only talk to its own app.").to_string());
    }

    /// "Use this": remember how to read the device, and start reading it.
    fn learn(&mut self) {
        let (Some(pick), Some(target)) = (self.picks.get(self.ui.pick), self.add.target.as_deref()) else { return };
        let (Some((vid, pid)), Some(&(page, usage))) = (scan::parse_scan_key(target), self.ifaces.get(pick.iface)) else { return };
        let found = self.add.found.iter().find(|f| f.key == target);
        let rule = scan::Rule {
            vid,
            pid,
            page,
            usage,
            id: pick.id,
            len: pick.len as u16,
            at: pick.at as u16,
            name: found.map_or_else(|| "Device".to_string(), |f| f.name.clone()),
            kind: found.map_or(crate::model::Kind::Other, |f| f.kind),
        };
        // The level just heard shows until the device says it again.
        scan::seed(rule.key(), pick.value);
        let mut rules = scan::load();
        scan::upsert(&mut rules, rule);
        scan::save(&rules);
        self.add.step = Step::Saved;
        self.post(HUB_LEARNED);
    }

    /// The level a slider gives for the pointer at `x`, saved as it moves.
    fn slide(&mut self, x: f32) {
        let Some(which) = self.sliding else { return };
        let Some((track, _)) = self.sliders.iter().find(|(_, f)| *f == which).copied() else { return };
        self.set_level(which, hd::slider_value(track, x));
    }

    /// A slider's new level, saved.
    fn set_level(&mut self, which: SliderFor, v: u8) {
        match which {
            SliderFor::Device => {
                let Some(key) = self.device_key().map(str::to_string) else { return };
                if self.view.devices.iter().find(|d| d.key == key).is_some_and(|d| d.e.warn != v) {
                    self.change(&key, |p, _| p.warn = Some(v));
                }
            }
            SliderFor::Default => {
                if self.view.defaults.warn != v {
                    self.view.defaults.warn = v;
                    set_setting("WarnLevel", v as u32);
                    self.post(HUB_PREFS);
                }
            }
            SliderFor::Start => {
                if self.view.look.start_below != v {
                    let mut look = self.view.look.clone();
                    look.start_below = v;
                    self.set_look(look);
                }
            }
        }
    }

    /// The pointer moved with the button down on a card: drag it.
    fn drag_to(&mut self, x: f32, y: f32) -> bool {
        if let Some(d) = &mut self.ui.drag {
            d.at = (x, y);
            return true;
        }
        let Some(Hit::Open(key)) = &self.pressed else { return false };
        let (dx, dy) = (x - self.press_at.0, y - self.press_at.1);
        if self.ui.page != Page::List || dx * dx + dy * dy < DRAG_START * DRAG_START {
            return false;
        }
        if self.view.devices.iter().any(|d| &d.key == key && d.e.hidden) {
            return false;
        }
        let Some(r) = hd::rect_of(&self.hits, &Hit::Open(key.clone())) else { return false };
        self.ui.drag = Some(Drag { key: key.clone(), grab: (self.press_at.0 - r.x, self.press_at.1 - r.y), at: (x, y) });
        self.ui.hover = None;
        true
    }

    /// A card was let go: it goes where the gap was.
    fn drop_card(&mut self) {
        let Some(drag) = self.ui.drag.take() else { return };
        let Some(before) = self.drop.take() else { return };
        let shown: Vec<String> = self.view.shown().map(|d| d.key.clone()).collect();
        // Put back where it was: the order chosen in Sort stays.
        let next = shown.iter().skip_while(|k| **k != drag.key).nth(1);
        if before.as_ref() == next {
            return;
        }
        let mut look = self.view.look.clone();
        look.reorder(&shown, &drag.key, before.as_deref());
        self.set_look(look);
    }

    /// What a menu shows, and what choosing in it does.
    fn menu_items(&self, m: &MenuFor) -> Vec<(usize, String, bool)> {
        match m {
            MenuFor::Sort => [SortBy::Urgent, SortBy::Name, SortBy::Mine]
                .iter()
                .enumerate()
                .map(|(i, s)| {
                    let label = match s {
                        SortBy::Urgent => tr("Most urgent first"),
                        SortBy::Name => tr("By name"),
                        SortBy::Mine => tr("In your order (drag the cards)"),
                    };
                    (i + 1, label.to_string(), self.view.look.sort == *s)
                })
                .collect(),
            MenuFor::Language => crate::i18n::Language::all()
                .enumerate()
                .map(|(i, l)| (i + 1, l.label(), self.view.look.language == l))
                .collect(),
            MenuFor::Card(k) if self.unread.iter().any(|u| &u.key == k) => {
                let hidden = self.unread.iter().any(|u| &u.key == k && u.hidden);
                vec![(3, if hidden { tr("Show again") } else { tr("Hide") }.to_string(), false)]
            }
            MenuFor::Card(k) => {
                let hidden = self.view.devices.iter().any(|d| &d.key == k && d.e.hidden);
                let mut items = vec![
                    (1, tr("Rename").to_string(), false),
                    (2, tr("Change icon or colour").to_string(), false),
                    (3, if hidden { tr("Show again") } else { tr("Hide") }.to_string(), false),
                ];
                // Dragging, for the keyboard.
                let shown: Vec<&hm::Device> = self.view.shown().collect();
                if let Some(at) = shown.iter().position(|d| &d.key == k) {
                    if at > 0 {
                        items.push((4, tr("Move back one place").to_string(), false));
                    }
                    if at + 1 < shown.len() {
                        items.push((5, tr("Move on one place").to_string(), false));
                    }
                }
                items
            }
            MenuFor::Sound(k) => {
                let now = self.view.devices.iter().find(|d| &d.key == k).map_or(SOUND_DEFAULT, |d| d.e.sound);
                (0..SOUNDS.len() as u8).map(|i| (i as usize + 1, prefs::sound_label(i).to_string(), i == now)).collect()
            }
            MenuFor::OverlayScreen => {
                let now = self.view.overlay.screen;
                crate::overlay::screen_choices().into_iter().enumerate().map(|(i, (label, s))| (i + 1, label, s == now)).collect()
            }
            MenuFor::OverlayGames => {
                let s = &self.view.overlay;
                let mut items = vec![(0, tr("Found by themselves. Untick one to skip it.").to_string(), false)];
                if s.games.is_empty() {
                    items.push((0, tr("No game found yet").to_string(), false));
                }
                items.extend(s.games.iter().enumerate().map(|(i, g)| (i + 1, g.clone(), !s.skipped(g))));
                items
            }
        }
    }

    fn chose(&mut self, m: MenuFor, id: usize) -> After {
        if id == 0 {
            return After::Nothing;
        }
        match m {
            MenuFor::Sort => {
                let mut look = self.view.look.clone();
                look.sort = [SortBy::Urgent, SortBy::Name, SortBy::Mine][(id - 1).min(2)];
                self.set_look(look);
            }
            MenuFor::Language => {
                let mut look = self.view.look.clone();
                look.language = crate::i18n::Language::all().nth(id - 1).unwrap_or_default();
                self.set_look(look);
            }
            MenuFor::Card(k) if self.unread.iter().any(|u| u.key == k) => self.hide_unread(&k),
            MenuFor::Card(k) => match id {
                1 => {
                    self.go(Page::Device(k));
                    self.focus_name = true;
                }
                2 => self.go(Page::Device(k)),
                4 | 5 => {
                    let shown: Vec<String> = self.view.shown().map(|d| d.key.clone()).collect();
                    let Some(at) = shown.iter().position(|x| *x == k) else { return After::Nothing };
                    let before = if id == 4 { shown.get(at.wrapping_sub(1)) } else { shown.get(at + 2) };
                    let mut look = self.view.look.clone();
                    look.reorder(&shown, &k, before.map(String::as_str));
                    self.set_look(look);
                }
                _ => self.change(&k, |p, d| p.hidden = if d.e.hidden { None } else { Some(true) }),
            },
            MenuFor::Sound(k) => {
                let i = (id - 1) as u8;
                self.change(&k, |p, _| p.sound = (i != SOUND_DEFAULT).then_some(i));
            }
            MenuFor::OverlayScreen => {
                if let Some((_, screen)) = crate::overlay::screen_choices().into_iter().nth(id - 1) {
                    self.overlay(|s| s.screen = screen);
                }
            }
            MenuFor::OverlayGames => {
                if let Some(g) = self.view.overlay.games.get(id - 1).cloned() {
                    self.overlay(|s| s.toggle_game(&g));
                }
            }
        }
        After::Nothing
    }
}

/// Run what a click left to do, with the state let go.
unsafe fn after(hwnd: HWND, a: After) {
    match a {
        After::Nothing => {}
        After::FocusName => {
            if let Some((name_box, untouched)) = with(|h| (h.name_box, h.name_untouched())) {
                SetFocus(name_box);
                if untouched {
                    SendMessageW(name_box, EM_SETSEL, 0, -1);
                }
            }
        }
        After::Menu(m, at) => {
            let Some(items) = with(|h| h.menu_items(&m)) else { return };
            let id = popup(hwnd, &items, at);
            if let Some(next) = with(|h| h.chose(m, id)) {
                after(hwnd, next);
            }
        }
        After::AskUpdates(mode) => {
            let then = match mode {
                crate::look::Updates::Auto => tr(
                    "When there's one, Voltray downloads its setup from GitHub, checks that it matches GitHub's \
                     fingerprint (SHA-256), and installs it when you're not in a game. Your settings and history stay.",
                ),
                _ => tr("When there's one, you get a notification with Update now. Nothing installs until you click."),
            };
            let text = trf(
                "Look for new versions?\n\nOnce a day, Voltray asks GitHub for the latest version number. \
                 GitHub sees your IP address, like any website you open. Nothing about your PC or your devices is sent.\n\n\
                 {}\n\nYou can turn this off again in Settings.",
                &[&then],
            );
            if winutil::ask(&text, MB_OKCANCEL | MB_ICONQUESTION) == IDOK {
                with(|h| {
                    let mut look = h.view.look.clone();
                    look.updates = mode;
                    h.set_look(look);
                });
            }
        }
    }
    redraw();
}

fn redraw() {
    if let Some(hwnd) = HUB.with(|h| h.borrow().as_ref().map(|h| h.hwnd)) {
        unsafe { InvalidateRect(hwnd, null(), 0) };
    }
}

fn lparam_xy(lp: LPARAM) -> (f32, f32) {
    ((lp & 0xffff) as i16 as f32, ((lp >> 16) & 0xffff) as i16 as f32)
}

unsafe fn paint(hwnd: HWND) {
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    let dc = BeginPaint(hwnd, &mut ps);
    // Draw while holding the state; move the name box after letting it go
    // (moving it sends messages back here).
    let place = with(|h| {
        let (w, ht) = h.client();
        if w <= 0 || ht <= 0 {
            return None;
        }
        // The device may have gone away: back to the list.
        if let Some(k) = h.device_key() {
            if !h.view.devices.iter().any(|d| d.key == k) {
                h.go(Page::List);
            }
        }
        h.ui.scroll = h.ui.scroll.clamp(0.0, h.max_scroll().max(0.0));
        h.view.add = h.add.clone();
        // Not the kinds they turned off themselves. Those left out at first
        // (`show`) are here: nobody would know that Voltray saw the device.
        h.view.unread = h.unread.iter().filter(|u| get_setting(u.kind.show_setting().0) != Some(0)).cloned().collect();
        h.view.help = match &h.ui.page {
            Page::Help(k) => ask::help(k, &h.typed, &h.ask, &h.unread, &h.pc),
            _ => None,
        };
        // Disconnected, or it has a level now.
        if matches!(h.ui.page, Page::Help(_)) && h.view.help.is_none() {
            h.go(Page::List);
        }
        if h.ui.page == Page::Ask {
            // The Bluetooth ones too: picking one opens "Help add this device".
            let mut found = h.add.found.clone();
            found.extend(h.unread.iter().filter(|u| u.bluetooth()).map(|u| hm::Found { key: u.key.clone(), name: u.name.clone(), sub: u.sub().into(), kind: u.kind, added: false }));
            h.view.ask = ask::view(&h.ask, &found, &h.view.devices, &h.pc);
        }
        if h.ui.page == Page::Fix {
            h.view.fix = fix::view(h.seen.as_ref(), h.checking, &h.view.devices, h.view.show, h.view.hide_offline);
        }
        let out = hd::render(&h.view, &h.ui, w as usize, ht as usize, h.scale, h.dark, &mut h.text);
        h.content_h = out.content_h;
        if h.ui.scroll > h.max_scroll() {
            h.ui.scroll = h.max_scroll();
        }
        h.hits = out.hits;
        h.nodes = out.nodes;
        h.sliders = out.sliders;
        h.drop = out.drop;
        let mut bi: BITMAPINFO = std::mem::zeroed();
        bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bi.bmiHeader.biWidth = w;
        bi.bmiHeader.biHeight = -ht;
        bi.bmiHeader.biPlanes = 1;
        bi.bmiHeader.biBitCount = 32;
        bi.bmiHeader.biCompression = BI_RGB;
        SetDIBitsToDevice(dc, 0, 0, w as u32, ht as u32, 0, 0, 0, ht as u32, out.picture.bgra.as_ptr() as *const _, &bi, DIB_RGB_COLORS);
        h.settle();
        let focus = std::mem::take(&mut h.focus_name) && out.name_field.is_some();
        Some((h.name_box, out.name_field, h.name_line, focus))
    })
    .flatten();
    EndPaint(hwnd, &ps);
    if let Some((name_box, field, line, focus)) = place {
        match field {
            Some(f) => {
                let y = f.y + (f.h - line as f32) / 2.0;
                SetWindowPos(name_box, null_mut(), f.x as i32, y.round() as i32, f.w as i32, line, SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW);
                if focus {
                    SetFocus(name_box);
                    SendMessageW(name_box, EM_SETSEL, 0, -1);
                }
            }
            None => {
                if GetFocus() == name_box {
                    SetFocus(hwnd);
                }
                ShowWindow(name_box, SW_HIDE);
            }
        }
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            paint(hwnd);
            0
        }
        WM_ERASEBKGND => 1,
        WM_SIZE => {
            InvalidateRect(hwnd, null(), 0);
            0
        }
        WM_GETMINMAXINFO => {
            let s = with(|h| h.scale).unwrap_or_else(|| GetDpiForWindow(hwnd).max(96) as f32 / 96.0);
            let mmi = &mut *(lp as *mut MINMAXINFO);
            mmi.ptMinTrackSize = POINT { x: (MIN_SIZE.0 * s) as i32, y: (MIN_SIZE.1 * s) as i32 };
            0
        }
        WM_MOUSEMOVE => {
            let (x, y) = lparam_xy(lp);
            let changed = with(|h| {
                if !h.tracking {
                    let mut tme = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                    TrackMouseEvent(&mut tme);
                    h.tracking = true;
                }
                if h.sliding.is_some() {
                    h.slide(x);
                    return true;
                }
                if h.pressed.is_some() && h.drag_to(x, y) {
                    return true;
                }
                let hit = hd::hit_at(&h.hits, x, y);
                if hit != h.ui.hover {
                    h.ui.hover = hit;
                    return true;
                }
                false
            });
            if changed == Some(true) {
                InvalidateRect(hwnd, null(), 0);
            }
            0
        }
        WM_MOUSELEAVE => {
            let changed = with(|h| {
                h.tracking = false;
                h.ui.drag.is_none() && h.ui.hover.take().is_some()
            });
            if changed == Some(true) {
                InvalidateRect(hwnd, null(), 0);
            }
            0
        }
        WM_SETCURSOR => {
            let hand = (lp & 0xffff) as u32 == HTCLIENT
                && with(|h| h.ui.drag.is_some() || h.ui.hover.as_ref().is_some_and(|x| *x != Hit::Name)).unwrap_or(false);
            if hand {
                SetCursor(LoadCursorW(null_mut(), IDC_HAND));
                return 1;
            }
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        WM_LBUTTONDOWN => {
            let (x, y) = lparam_xy(lp);
            SetFocus(hwnd);
            let capture = with(|h| {
                let hit = hd::hit_at(&h.hits, x, y);
                h.sliding = match hit {
                    Some(Hit::Slider) => Some(SliderFor::Device),
                    Some(Hit::DefaultSlider) => Some(SliderFor::Default),
                    Some(Hit::StartSlider) => Some(SliderFor::Start),
                    _ => None,
                };
                if h.sliding.is_some() {
                    h.slide(x);
                }
                // The keyboard goes on from what was clicked, without its frame.
                h.ui.ring = false;
                h.ui.focus = hit.clone().map(|w| (x < hd::NAV_W * h.scale, w));
                h.pressed = hit;
                h.press_at = (x, y);
                h.pressed.is_some()
            });
            if capture == Some(true) {
                SetCapture(hwnd);
                InvalidateRect(hwnd, null(), 0);
            }
            0
        }
        WM_LBUTTONUP => {
            let (x, y) = lparam_xy(lp);
            let todo = with(|h| {
                let pressed = h.pressed.take();
                if h.sliding.take().is_some() {
                    return After::Nothing;
                }
                if h.ui.drag.is_some() {
                    h.drop_card();
                    return After::Nothing;
                }
                match hd::hit_at(&h.hits, x, y) {
                    Some(hit) if Some(&hit) == pressed.as_ref() => h.click(hit),
                    _ => After::Nothing,
                }
            });
            if GetCapture() == hwnd {
                ReleaseCapture();
            }
            InvalidateRect(hwnd, null(), 0);
            if let Some(a) = todo {
                after(hwnd, a);
            }
            0
        }
        WM_CAPTURECHANGED => {
            let changed = with(|h| {
                h.sliding = None;
                h.pressed = None;
                h.ui.drag.take().is_some()
            });
            if changed == Some(true) {
                InvalidateRect(hwnd, null(), 0);
            }
            0
        }
        WM_MOUSEWHEEL => {
            let delta = ((wp >> 16) & 0xffff) as u16 as i16 as f32;
            with(|h| {
                let max = h.max_scroll();
                h.ui.scroll = (h.ui.scroll - delta / 120.0 * 64.0).clamp(0.0, max);
            });
            InvalidateRect(hwnd, null(), 0);
            0
        }
        WM_KEYDOWN => {
            key(hwnd, wp as u16);
            InvalidateRect(hwnd, null(), 0);
            0
        }
        WM_SETFOCUS => {
            with(|h| {
                if let Some(i) = h.focused().filter(|_| h.ui.ring) {
                    msaa::focused(h.hwnd, i);
                }
            });
            0
        }
        WM_GETOBJECT => match msaa::answer(hwnd, wp, lp, READER) {
            Some(r) => r,
            None => DefWindowProcW(hwnd, msg, wp, lp),
        },
        WM_ASKED => {
            if let Some(a) = with(|h| h.asked.take().map(|hit| h.click(hit))).flatten() {
                after(hwnd, a);
            }
            0
        }
        scan::WM_SCAN => {
            if with(|h| h.on_scan()).is_none() {
                // Busy (a menu is open): try again shortly.
                PostMessageW(hwnd, msg, wp, lp);
            }
            InvalidateRect(hwnd, null(), 0);
            0
        }
        WM_COMMAND => {
            let (id, code) = (wp & 0xffff, ((wp >> 16) & 0xffff) as u32);
            if id == ID_NAME {
                match code {
                    EN_CHANGE if !SETTING_NAME.with(|s| s.get()) => {
                        let mut buf = [0u16; 128];
                        let n = GetWindowTextW(lp as HWND, buf.as_mut_ptr(), buf.len() as i32);
                        let typed = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
                        with(|h| {
                            if matches!(h.ui.page, Page::Help(_)) {
                                h.typed = typed.clone();
                                h.ask.copied = false;
                            }
                            if let Some(key) = h.device_key().map(str::to_string) {
                                h.change(&key, |p, d| {
                                    p.name = prefs::clean_name(&typed).filter(|n| *n != d.model);
                                });
                            }
                        });
                        InvalidateRect(hwnd, null(), 0);
                    }
                    EN_SETFOCUS | EN_KILLFOCUS => {
                        with(|h| {
                            h.ui.name_focus = code == EN_SETFOCUS;
                            // Left empty: back to the name the device reports.
                            if code == EN_KILLFOCUS && GetWindowTextLengthW(h.name_box) == 0 {
                                h.fill_name_box();
                            }
                        });
                        InvalidateRect(hwnd, null(), 0);
                    }
                    _ => {}
                }
            }
            0
        }
        WM_CTLCOLOREDIT => {
            let (text, bg, brush) = NAME_COLORS.with(|c| c.get());
            let dc = wp as HDC;
            SetTextColor(dc, text);
            SetBkColor(dc, bg);
            brush as LRESULT
        }
        WM_SETTINGCHANGE => {
            let windows_light = light_apps();
            with(|h| {
                let dark = h.view.look.dark(windows_light);
                if h.dark != dark {
                    h.dark = dark;
                    h.restyle();
                }
            });
            0
        }
        WM_DPICHANGED => {
            let dpi = ((wp >> 16) & 0xffff) as u32;
            with(|h| {
                h.scale = dpi.max(96) as f32 / 96.0;
                h.restyle();
            });
            let r = &*(lp as *const RECT);
            SetWindowPos(hwnd, null_mut(), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
            0
        }
        WM_DESTROY => {
            if let Some(mut h) = HUB.with(|h| h.borrow_mut().take()) {
                h.listen = None;
                h.text.clear();
                if !h.name_font.is_null() {
                    DeleteObject(h.name_font);
                }
            }
            let (_, _, brush) = NAME_COLORS.with(|c| c.replace((0, 0, null_mut())));
            if !brush.is_null() {
                DeleteObject(brush);
            }
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

/// The app-wide alert level the hub's slider sets, `--low` until it's moved.
pub fn default_warn(low: u8) -> u8 {
    get_setting("WarnLevel").map_or(low, |v| (v as u8).clamp(prefs::WARN_MIN, prefs::WARN_MAX))
}

/// `--snapshot DIR`: the main window with sample devices, every page, in
/// dark and light, with Windows' own fonts (all at `percent` if given).
pub fn snapshot(dir: &std::path::Path, percent: Option<u32>) -> String {
    use crate::hub_model::{Candidate, Found, Range};
    use crate::look::TrayStyle;
    use crate::prefs::Defaults;
    let now = crate::history::now_min();
    let tz = winutil::tz_offset_min();
    let defaults = Defaults { warn: 20, low_alerts: true, charged_alerts: false };
    let mut view = View {
        devices: hm::sample_devices(now),
        now,
        tz,
        updated_secs: 5,
        look: Look { tray: TrayStyle::Ring, ..Look::default() },
        defaults,
        autostart: true,
        overlay: Default::default(),
        add: AddView::default(),
        ask: Default::default(),
        unread: Vec::new(),
        polled: true,
        help: None,
        update: hm::UpdateView::None,
        show: [true; Kind::ALL.len()],
        hide_offline: true,
        fix: fix::sample(&hm::sample_devices(now)),
    };
    hm::arrange(&mut view.devices, &view.look);
    let mut add_view = view.clone();
    add_view.add = AddView {
        found: vec![
            Found { key: hm::SAMPLE_HEADSET.into(), name: "Arctis Nova 5".into(), sub: tr("SteelSeries dongle").into(), kind: Kind::Headset, added: true },
            Found { key: "hid:258a:0150".into(), name: "Gaming KB".into(), sub: trf("{} \u{b7} not known yet", &[&tr("USB receiver")]), kind: Kind::Keyboard, added: false },
        ],
        target: Some("hid:258a:0150".into()),
        step: Step::Pick,
        candidates: vec![
            Candidate { value: 72, title: tr("Changed when it woke up").into(), sub: trf("Seen {}, between {} and {}", &[&trf("{} times", &[&3]), &70, &72]) },
            Candidate { value: 1, title: tr("Always the same").into(), sub: tr("Probably on or off").into() },
        ],
        note: None,
    };
    let mut ask_view = view.clone();
    ask_view.ask = ask::sample(&ask_view.devices);
    let mut unread_view = view.clone();
    let (unread, help) = ask::sample_unread();
    let help_page = Page::Help(unread[0].key.clone());
    (unread_view.unread, unread_view.help) = (unread, Some(help));
    let mut ov_view = view.clone();
    ov_view.overlay.on = true;
    ov_view.overlay.games = vec!["game.exe".into(), "shooter.exe".into(), "racing.exe".into()];
    let mut ov_always = ov_view.clone();
    ov_always.overlay.when = crate::overlay_model::When::Always;
    ov_always.overlay.style = crate::overlay_model::Style::Minimal;
    ov_always.overlay.corner = crate::overlay_model::Corner::TopRight;
    let mut out = String::new();
    for (name, v, dark, page, range, usual) in [
        ("hub-dark", &view, true, Page::List, Range::Day, 100u32),
        ("hub-light", &view, false, Page::List, Range::Day, 125),
        ("hub-device-dark", &view, true, Page::Device("m".into()), Range::Day, 100),
        ("hub-device-light", &view, false, Page::Device(hm::SAMPLE_HEADSET.into()), Range::Week, 100),
        ("hub-look-dark", &view, true, Page::Look, Range::Day, 100),
        ("hub-add-dark", &add_view, true, Page::Add, Range::Day, 100),
        ("hub-ask-dark", &ask_view, true, Page::Ask, Range::Day, 100),
        ("hub-unread-dark", &unread_view, true, Page::List, Range::Day, 100),
        ("hub-help-dark", &unread_view, true, help_page, Range::Day, 100),
        ("hub-alerts-light", &view, false, Page::Alerts, Range::Day, 100),
        ("hub-fix-dark", &view, true, Page::Fix, Range::Day, 100),
        ("hub-settings-dark", &view, true, Page::Settings, Range::Day, 100),
        ("hub-overlay-dark", &ov_view, true, Page::Overlay, Range::Day, 100),
        ("hub-overlay-always-dark", &ov_always, true, Page::Overlay, Range::Day, 125),
        ("hub-overlay-light", &ov_view, false, Page::Overlay, Range::Day, 100),
    ] {
        let percent = percent.unwrap_or(usual);
        let (name, s) = (&format!("{name}-{percent}.bmp"), percent as f32 / 100.0);
        let mut text = GdiText::opaque(s);
        let ui = Ui { page, range, ..Ui::default() };
        let (w, h) = ((SIZE.0 * s) as usize, ((SIZE.1 + 300.0) * s) as usize);
        let frame = hd::render(v, &ui, w, h, s, dark, &mut text);
        text.clear();
        match std::fs::write(dir.join(name), crate::panel::bmp(w as i32, h as i32, &frame.picture.bgra)) {
            Ok(()) => out.push_str(&format!("{name}: {w}x{h}\n")),
            Err(e) => out.push_str(&format!("{name}: {e}\n")),
        }
    }
    out
}
