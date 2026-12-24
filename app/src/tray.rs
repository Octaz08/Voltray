//! The notification-area UI: one icon per device (or just one), the click
//! panel (left click), a menu (right click), battery notifications and
//! reminders, and a worker thread that polls the devices.

use crate::battery_tray;
use crate::catalog;
use crate::i18n::{self, colon, pct, tr, trf};
use crate::estimate::{left_text, Drain};
use crate::guess::Guess;
use crate::history::{self, History};
use crate::hub;
use crate::hub_draw::Page;
use crate::hub_model;
use crate::icon;
use crate::look::{self, Colours, Look, TrayStyle};
use crate::panel;
use crate::panel_model;
use crate::scan;
use crate::health::{self, Health};
use crate::look::Updates;
use crate::release::Release;
use crate::toast;
use crate::toast_xml::{self, NoteLine};
use crate::store;
use crate::update::{self, Failure};
use crate::model::{Buds, Kind, Options, Reading, Side, Status};
use crate::overlay;
use crate::overlay_model;
use crate::prefs::{self, Defaults, Effective, Prefs};
use crate::providers::{self, State};
use crate::report;
use crate::help;
use crate::taskbar;
use crate::winutil::{
    autostart_enabled, copy_wide, get_setting, get_text, light_taskbar, message_box, process_path, refresh_autostart_path,
    set_autostart, set_setting, set_text, tz_offset_min, wide,
};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::{CreateMutexW, WaitForSingleObject};
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const WM_TRAY: u32 = WM_APP + 1;
const WM_READINGS: u32 = WM_APP + 2;
/// The daily check is done (see UPDATE): wParam 0, or a `Failure` code.
const WM_UPDATE: u32 = WM_APP + 8;
/// From a second start of this same exe (Start menu, the setup's "Open
/// Voltray"): open the main window.
const WM_OPEN: u32 = WM_APP + 9;
/// "Update now" (the notification's button, through `--link`, or the main window).
const WM_UPDATE_NOW: u32 = WM_APP + 10;
/// The update moved on (see UPDATE_STEP): wParam 0, or a `Failure` code.
const WM_UPDATE_STEP: u32 = WM_APP + 11;
/// "Fix a problem" has its answer (help::take_checked).
const WM_CHECKED: u32 = WM_APP + 12;
const NIN_KEYSELECT: u32 = NIN_SELECT | 1;
const TIMER_REFRESH: usize = 1;
/// Retries adding icons the taskbar refused (it isn't ready right after sign-in).
const TIMER_READD: usize = 2;
/// Puts new icons on the taskbar once Windows has recorded them.
const TIMER_PROMOTE: usize = 3;
/// While alerts wait for a game to end: is it still running?
const TIMER_GAME: usize = 4;

const ID_REFRESH: usize = 1;
const ID_AUTOSTART: usize = 2;
const ID_REPORT: usize = 3;
const ID_QUIT: usize = 4;
const ID_HIDE_OFFLINE: usize = 5;
const ID_LOW_ALERTS: usize = 6;
const ID_CHARGED_ALERTS: usize = 7;
const ID_OPEN: usize = 8;
const ID_SHOW: usize = 10; // + index in Kind::ALL
const ID_DEVICE: usize = 100;

const PLACEHOLDER: &str = "_none";
/// "Just one icon": the icon that stands for every device.
const ONE: &str = "_one";

/// How long a device that stopped answering keeps its icon, so one missed
/// reply doesn't make it blink out.
const OFFLINE_GRACE: Duration = Duration::from_secs(45);
/// How long a device that stopped answering still shows its level: mice and
/// headsets nap for a moment when they're not used.
const NAP: Duration = Duration::from_secs(120);
/// The last readings, shown at start until the devices answer (12 h at most).
const LAST_SEEN: &str = "LastSeen";
/// Bluetooth devices and PlayStation controllers seen on in the last three
/// days are listed from the start, greyed until they connect.
const KNOWN_MIN: u32 = 3 * 24 * 60;

/// A newer version found by the update check.
static UPDATE: Mutex<Option<Release>> = Mutex::new(None);
/// What the update is doing now ("Downloading", "Checking", "Installing").
static UPDATE_STEP: Mutex<&'static str> = Mutex::new("");
/// The "battery low" and "charged" notifications: a second device joins the one there.
const NOTE_LOW: &str = "low";
const NOTE_FULL: &str = "full";
/// Saving health.tsv at most this often (and at quit).
const HEALTH_SAVE: Duration = Duration::from_secs(10 * 60);

static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);

enum Cmd {
    Refresh,
    Report,
    /// Fix a problem…
    Fix,
    Quit,
}

/// How Windows knows one of our icons: its GUID, or the classic id if
/// Windows refused the GUID.
#[derive(Clone, Copy)]
struct Ident {
    uid: u32,
    guid: Option<u128>,
}

struct Slot {
    ident: Ident,
    /// Position among the icons: headset 100, mouse 200, keyboard 300 (+1 for a second one).
    order: u32,
    reading: Reading,
    hicon: HICON,
    /// What `hicon` currently shows, and at which size.
    drawn: Option<(icon::Spec, u32)>,
    added: bool,
    /// Kept in the tray but hidden (device off, "Hide devices that are off").
    /// Hiding rather than removing keeps the icon's place on the taskbar.
    hidden: bool,
}

struct App {
    hwnd: HWND,
    opts: Options,
    slots: BTreeMap<String, Slot>,
    last_level: HashMap<String, u8>,
    /// Notifications already shown: "key:low", "key:crit", "key:full".
    warned: HashSet<String>,
    /// How fast each device drains, for "about 3 h left".
    drain: HashMap<String, Drain>,
    /// Whether each device was charging at the last reading.
    was_charging: HashMap<String, bool>,
    started: Instant,
    /// When the latest readings came in.
    updated_at: Instant,
    cmd: Sender<Cmd>,
    readings: Receiver<Vec<Reading>>,
    light: bool,
    icon_size: u32,
    /// Which kinds of device get an icon (Show submenu), indexed like Kind::ALL.
    show: [bool; Kind::ALL.len()],
    /// Hide the icon of a device that is off or disconnected.
    hide_offline: bool,
    /// A one-off message to show once an icon is in the tray.
    notice: Option<(String, String)>,
    /// When each device last answered.
    last_online: HashMap<String, Instant>,
    /// Latest readings from the worker, before filtering.
    last_readings: Vec<Reading>,
    readd_attempts: u32,
    /// This exe, for the icon GUIDs.
    exe: String,
    /// Passes left to find new icons in Windows' list and put them on the taskbar.
    promote_passes: u32,
    /// How many times each icon was set to "shown on the taskbar".
    promote_tries: HashMap<u128, u32>,
    /// What the user chose for each device in the hub (name, icon, alerts…).
    prefs: Prefs,
    /// The last 8 days of levels, on this PC only.
    history: History,
    history_path: Option<std::path::PathBuf>,
    /// "Make it yours" and the other app-wide choices.
    look: Look,
    /// Every device, one per key, names and icons applied, hidden ones too.
    all: Vec<Reading>,
    /// The last level each device reported while answering.
    last_status: HashMap<String, (Status, Option<Buds>)>,
    /// Devices whose charging is guessed (level going up).
    guessed: Guess,
    /// Alerts waiting for a game to end: (id, toast).
    queued: Vec<(String, String)>,
    /// The devices answered at least once (until then, the last readings are shown and nothing alerts).
    polled: bool,
    /// "Just one icon": how many other devices, and the tooltip listing them all.
    one_more: usize,
    one_tip: String,
    /// The device it stands for.
    one_for: String,
    /// Every device is off: the one the last icon shows, and its tooltip.
    asleep_for: String,
    asleep_tip: String,
    /// What was last saved as LastSeen.
    last_seen: String,
    /// How long a full charge lasts, month by month (health.tsv, this PC only).
    health: Health,
    health_path: Option<std::path::PathBuf>,
    health_saved: Instant,
    /// The devices in the "battery low" and "charged" notifications, and when each changed.
    notes: HashMap<&'static str, (Vec<NoteLine>, Instant)>,
    /// One-click updates: the new version found, and what's happening to it.
    release: Option<Release>,
    update_state: hub_model::UpdateView,
    /// Install as soon as it's found (Update now before the check was done).
    update_now: bool,
    /// When the daily check for a new version runs.
    daily: update::Daily,
    /// "Automatic": waiting for the game to end before installing.
    auto_pending: bool,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Run `f` on the app state. Returns None if the state is busy (a re-entrant
/// window message) or not created yet.
fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok().and_then(|mut g| g.as_mut().map(f)))
}

fn icon_size() -> u32 {
    let s = unsafe { GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForSystem()) };
    if s >= 16 {
        s as u32
    } else {
        16
    }
}

pub fn run(opts: Options) {
    if opts.link && !opts.update_now {
        // Not the update link: it does nothing, not even start Voltray.
        return;
    }
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);

        let mutex_name = wide("Local\\Voltray.SingleInstance");
        let mutex = CreateMutexW(null(), 1, mutex_name.as_ptr());
        let mut replaced: Option<String> = None;
        let running = !mutex.is_null() && GetLastError() == ERROR_ALREADY_EXISTS;
        if running && opts.link {
            // Started from the update notification's button: the running copy
            // does it (whichever file it runs from). Nothing else happens here.
            let class = wide("VoltrayWindow");
            let other = FindWindowW(class.as_ptr(), null());
            if !other.is_null() {
                PostMessageW(other, WM_UPDATE_NOW, 0, 0);
            }
            return;
        }
        if running {
            // Another copy is running. If it's this same file, say so; if it's
            // another copy (an older version somewhere else), close it and take
            // over. Every version closes on WM_CLOSE.
            let class = wide("VoltrayWindow");
            let other = FindWindowW(class.as_ptr(), null());
            let other_path = if other.is_null() { None } else { process_path(other) };
            let me = std::env::current_exe().ok().map(|p| p.display().to_string());
            let same_file = match (&other_path, &me) {
                (Some(a), Some(b)) => a.eq_ignore_ascii_case(b),
                _ => false,
            };
            // A Store copy stays in charge: the Store keeps it up to date.
            let store_runs = !store::packaged() && other_path.as_deref().is_some_and(store::is_store_path);
            if (same_file || store_runs) && !other.is_null() {
                AllowSetForegroundWindow(ASFW_ANY);
                PostMessageW(other, WM_OPEN, 0, 0);
                return;
            }
            if other.is_null() {
                message_box(
                    "Voltray",
                    tr("Voltray is already running.\n\nIf you can't see its icons, open Settings > Personalization > Taskbar > \
                     Other system tray icons and turn them on (or drag them out of the ^ overflow menu)."),
                );
                return;
            }
            PostMessageW(other, WM_CLOSE, 0, 0);
            let w = WaitForSingleObject(mutex, 8000);
            if w != WAIT_OBJECT_0 && w != WAIT_ABANDONED {
                message_box("Voltray", tr("Another copy of Voltray is running and didn't close. Quit it from its tray icon, then start this one again."));
                return;
            }
            replaced = Some(other_path.unwrap_or_else(|| tr("another folder").to_string()));
        }
        // The same for a Battery Tray, Voltray's name before 0.19. Its settings
        // and history come along the first time.
        let Ok(old) = battery_tray::close_running() else {
            message_box("Voltray", tr("Battery Tray is still running and didn't close. Quit it from its tray icon, then start Voltray again."));
            return;
        };
        let moved = if store::packaged() {
            store::bring_along();
            store::restart_after_update(&opts.to_args());
            None
        } else {
            battery_tray::move_in(old.as_deref())
        };
        if moved.is_some() || store::packaged() {
            // The language chosen in the copy the settings came from.
            i18n::apply(look::load().language);
        }

        let hinst = GetModuleHandleW(null());
        let class = wide("VoltrayWindow");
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
        // A hidden top-level window (not message-only) so it also receives the
        // broadcasts we need: device changes, theme changes, TaskbarCreated.
        let title = wide("Voltray");
        let hwnd = CreateWindowExW(0, class.as_ptr(), title.as_ptr(), WS_OVERLAPPED, 0, 0, 0, 0, null_mut(), null_mut(), hinst, null());
        if hwnd.is_null() {
            message_box("Voltray", tr("Could not create the tray window."));
            return;
        }
        toast::register();
        let tc = wide("TaskbarCreated");
        TASKBAR_CREATED.store(RegisterWindowMessageW(tc.as_ptr()), Ordering::Relaxed);

        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (rd_tx, rd_rx) = mpsc::channel();
        let interval = Duration::from_secs(opts.interval);
        let open_now = opts.open;
        let update_now = opts.update_now;
        let hwnd_val = hwnd as usize;
        let history_path = history::path();
        let history = history_path.as_deref().map(|p| history::load(p, history::now_min())).unwrap_or_default();
        let known = history.recent(history::now_min(), KNOWN_MIN);
        std::thread::spawn(move || worker(cmd_rx, rd_tx, hwnd_val, interval, known));

        // "Start with Windows" is on by default: switched on at the first run,
        // after which the menu choice is respected.
        if get_setting("AutostartDefaultApplied").is_none() {
            set_autostart(true, &opts.to_args());
            set_setting("AutostartDefaultApplied", 1);
        }
        refresh_autostart_path(&opts.to_args());
        let health_path = health::path();
        let health = health_path.as_deref().map(|p| health::load(p, history::now_min(), tz_offset_min())).unwrap_or_default();
        APP.with(|a| {
            *a.borrow_mut() = Some(App {
                hwnd,
                opts,
                slots: BTreeMap::new(),
                last_level: HashMap::new(),
                warned: HashSet::new(),
                drain: HashMap::new(),
                was_charging: HashMap::new(),
                started: Instant::now(),
                updated_at: Instant::now(),
                cmd: cmd_tx,
                readings: rd_rx,
                light: light_taskbar(),
                icon_size: icon_size(),
                show: help::shown_kinds(),
                notice: moved.map(moved_notice).or_else(both_installed).or_else(|| {
                    replaced.or(old).filter(|_| !store::packaged()).map(|p| {
                        (
                            tr("Voltray updated").to_string(),
                            trf("Closed an older copy running from {}. You can delete that file.", &[&p]),
                        )
                    })
                }),
                hide_offline: help::hide_offline(),
                last_online: HashMap::new(),
                last_readings: Vec::new(),
                readd_attempts: 0,
                exe: if store::packaged() {
                    // Its folder has the version in its name: the icons keep their identity.
                    "Microsoft Store".to_string()
                } else {
                    std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default()
                },
                promote_passes: 0,
                promote_tries: HashMap::new(),
                prefs: prefs::load(),
                history,
                history_path,
                look: look::load(),
                all: Vec::new(),
                last_status: HashMap::new(),
                guessed: Guess::default(),
                queued: Vec::new(),
                polled: false,
                one_more: 0,
                one_tip: String::new(),
                one_for: String::new(),
                asleep_for: String::new(),
                asleep_tip: String::new(),
                last_seen: String::new(),
                health,
                health_path,
                health_saved: Instant::now(),
                notes: HashMap::new(),
                release: None,
                update_state: hub_model::UpdateView::None,
                update_now: false,
                daily: update::Daily::default(),
                auto_pending: false,
            })
        });
        overlay::init();
        with_app(|a| {
            a.settings_to_others();
            if update::just_updated() {
                a.notify("updated", toast_xml::updated(env!("CARGO_PKG_VERSION"), toast_xml::UPDATES_PAGE), false);
            }
        });
        if open_now {
            PostMessageW(hwnd, WM_OPEN, 0, 0);
        }
        if update_now {
            PostMessageW(hwnd, WM_UPDATE_NOW, 0, 0);
        }
        // Instant start: the last readings until the devices answer.
        with_app(|a| {
            a.last_readings = load_last_seen(history::now_min());
            if !a.last_readings.is_empty() {
                a.render();
            }
        });

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if hub::pre_translate(&msg) {
                continue;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        if let Some(app) = APP.with(|a| a.borrow_mut().take()) {
            app.shutdown();
        }
    }
}

/// Background thread: polls every device, hands the readings to the UI thread.
fn worker(cmd: Receiver<Cmd>, out: Sender<Vec<Reading>>, hwnd: usize, interval: Duration, known: Vec<String>) {
    let mut api = loop {
        match hidapi::HidApi::new() {
            Ok(a) => break a,
            Err(_) => match cmd.recv_timeout(Duration::from_secs(5)) {
                Ok(Cmd::Quit) | Err(RecvTimeoutError::Disconnected) => return,
                _ => {}
            },
        }
    };
    let mut state = State::default();
    state.remember(&known);
    loop {
        let _ = api.refresh_devices();
        let (readings, _log) = providers::poll_all(&api, &mut state);
        if out.send(readings).is_err() {
            return;
        }
        unsafe { PostMessageW(hwnd as HWND, WM_READINGS, 0, 0) };

        let mut next = cmd.recv_timeout(interval);
        loop {
            match next {
                Ok(Cmd::Quit) | Err(RecvTimeoutError::Disconnected) => return,
                Ok(Cmd::Report) => {
                    let _ = api.refresh_devices();
                    report::save_and_open(&report::build_safe(&api, &mut state));
                }
                Ok(Cmd::Fix) => {
                    let _ = api.refresh_devices();
                    let (readings, _log) = providers::poll_all(&api, &mut state);
                    help::checked(crate::fix::Seen { readings: readings.clone(), hid: report::hid_list(&api), bt: crate::bluetooth::found() });
                    // The icons and the lists follow what was just read.
                    if out.send(readings).is_err() {
                        return;
                    }
                    unsafe {
                        PostMessageW(hwnd as HWND, WM_READINGS, 0, 0);
                        PostMessageW(hwnd as HWND, WM_CHECKED, 0, 0);
                    }
                }
                Ok(Cmd::Refresh) | Err(RecvTimeoutError::Timeout) => {}
            }
            // Several refresh requests in a row only need one poll.
            match cmd.try_recv() {
                Ok(c) => next = Ok(c),
                Err(_) => break,
            }
        }
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_TRAY => {
            let event = (lp as u32) & 0xffff;
            // NOTIFYICON_VERSION_4 passes the anchor point in wParam.
            let x = (wp & 0xffff) as u16 as i16 as i32;
            let y = ((wp >> 16) & 0xffff) as u16 as i16 as i32;
            if event == NIN_SELECT || event == NIN_KEYSELECT {
                let mut anchor = (x, y);
                if anchor == (0, 0) {
                    let mut pt = POINT { x: 0, y: 0 };
                    GetCursorPos(&mut pt);
                    anchor = (pt.x, pt.y);
                }
                if let Some((view, dark, updated)) = with_app(|a| {
                    let _ = a.cmd.send(Cmd::Refresh);
                    (a.hub_view(), a.look.dark(a.light), a.updated_at)
                }) {
                    panel::toggle(hwnd, anchor, view, dark, updated);
                }
            } else if event == WM_CONTEXTMENU {
                panel::close();
                show_menu(hwnd, x, y);
            }
            0
        }
        panel::WM_PANEL => {
            match wp {
                panel::ACTION_OPEN => open_hub(hwnd, None),
                panel::ACTION_SETTINGS => open_hub(hwnd, Some(Page::Settings)),
                panel::ACTION_DEVICE => open_hub(hwnd, panel::take_clicked().map(Page::Device)),
                _ => {}
            }
            0
        }
        WM_OPEN => {
            open_hub(hwnd, None);
            0
        }
        hub::WM_HUB => {
            match wp {
                hub::HUB_PREFS | hub::HUB_LOOK => {
                    if with_app(|a| {
                        a.prefs = prefs::load();
                        if wp == hub::HUB_LOOK {
                            a.look = look::load();
                            a.settings_to_others();
                            a.restyle();
                        }
                        a.render();
                    })
                    .is_none()
                    {
                        PostMessageW(hwnd, msg, wp, lp);
                    }
                }
                hub::HUB_REFRESH | hub::HUB_LEARNED => {
                    with_app(|a| a.cmd.send(Cmd::Refresh));
                }
                hub::HUB_FIX => {
                    with_app(|a| a.cmd.send(Cmd::Fix));
                }
                hub::HUB_SHOW => {
                    if with_app(|a| {
                        a.show = help::shown_kinds();
                        a.hide_offline = help::hide_offline();
                        a.render();
                    })
                    .is_none()
                    {
                        PostMessageW(hwnd, msg, wp, lp);
                    }
                }
                hub::HUB_REPORT => {
                    with_app(|a| a.cmd.send(Cmd::Report));
                }
                hub::HUB_AUTOSTART => on_command(hwnd, ID_AUTOSTART, &[]),
                hub::HUB_UPDATE_NOW => {
                    PostMessageW(hwnd, WM_UPDATE_NOW, 0, 0);
                }
                _ => {}
            }
            0
        }
        WM_UPDATE => {
            let found = UPDATE.lock().unwrap_or_else(|e| e.into_inner()).take();
            if with_app(|a| a.update_checked(found.clone(), wp)).is_none() {
                *UPDATE.lock().unwrap_or_else(|e| e.into_inner()) = found;
                PostMessageW(hwnd, msg, wp, lp);
            }
            0
        }
        WM_UPDATE_NOW => {
            with_app(|a| a.update_clicked());
            0
        }
        WM_UPDATE_STEP => {
            if with_app(|a| a.update_step(wp)).is_none() {
                PostMessageW(hwnd, msg, wp, lp);
            }
            0
        }
        WM_CHECKED => {
            if let Some(seen) = help::take_checked() {
                if let Err(seen) = hub::checked(seen) {
                    // Busy (a menu is open): try again shortly.
                    help::checked(seen);
                    PostMessageW(hwnd, msg, wp, lp);
                }
            }
            0
        }
        WM_READINGS => {
            if with_app(|a| a.apply()).is_none() {
                // State busy (re-entrant call): try again shortly.
                PostMessageW(hwnd, WM_READINGS, 0, 0);
            }
            0
        }
        WM_DEVICECHANGE => {
            if wp as u32 == DBT_DEVNODES_CHANGED {
                // A dongle or Bluetooth device came or went; wait for it to settle.
                SetTimer(hwnd, TIMER_REFRESH, 2500, None);
            }
            1
        }
        WM_POWERBROADCAST => {
            if wp as u32 == PBT_APMRESUMEAUTOMATIC {
                SetTimer(hwnd, TIMER_REFRESH, 5000, None);
            }
            1
        }
        WM_TIMER if wp == TIMER_REFRESH => {
            KillTimer(hwnd, TIMER_REFRESH);
            with_app(|a| a.cmd.send(Cmd::Refresh));
            0
        }
        WM_TIMER if wp == TIMER_READD => {
            KillTimer(hwnd, TIMER_READD);
            with_app(|a| a.add_missing());
            0
        }
        WM_TIMER if wp == TIMER_PROMOTE => {
            KillTimer(hwnd, TIMER_PROMOTE);
            with_app(|a| a.promote_new_icons());
            0
        }
        WM_TIMER if wp == TIMER_GAME => {
            with_app(|a| a.flush_queued());
            0
        }
        WM_SETTINGCHANGE | WM_DPICHANGED | WM_DISPLAYCHANGE => {
            with_app(|a| a.restyle());
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        m if m != 0 && m == TASKBAR_CREATED.load(Ordering::Relaxed) => {
            // Explorer restarted: our icons are gone, add them again.
            with_app(|a| a.readd_all());
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

unsafe fn append(menu: HMENU, flags: u32, id: usize, text: &str) {
    let w = wide(text);
    AppendMenuW(menu, flags, id, w.as_ptr());
}

unsafe fn show_menu(hwnd: HWND, x: i32, y: i32) {
    // Build the menu without holding the state: TrackPopupMenu runs a modal
    // loop that keeps dispatching our window messages.
    let Some((lines, show, hide_offline, dark)) = with_app(|a| {
        let _ = a.cmd.send(Cmd::Refresh); // fresh values for next time
        (a.menu_lines(), a.show, a.hide_offline, a.look.dark(a.light))
    }) else {
        return;
    };

    let menu = CreatePopupMenu();
    append(menu, MF_STRING, ID_OPEN, tr("Open Voltray"));
    SetMenuDefaultItem(menu, ID_OPEN as u32, 0);
    AppendMenuW(menu, MF_SEPARATOR, 0, null());
    if lines.is_empty() {
        append(menu, MF_STRING | MF_GRAYED, 0, tr("No supported device found yet"));
    }
    for (i, (_, line)) in lines.iter().enumerate() {
        append(menu, MF_STRING, ID_DEVICE + i, line);
    }
    AppendMenuW(menu, MF_SEPARATOR, 0, null());
    let show_menu = CreatePopupMenu();
    for (i, kind) in Kind::ALL.iter().enumerate() {
        let check = if show[i] { MF_CHECKED } else { MF_UNCHECKED };
        append(show_menu, MF_STRING | check, ID_SHOW + i, kind.show_setting().2);
    }
    append(menu, MF_POPUP, show_menu as usize, tr("Show"));
    append(
        menu,
        MF_STRING | if hide_offline { MF_CHECKED } else { MF_UNCHECKED },
        ID_HIDE_OFFLINE,
        tr("Hide devices that are off"),
    );
    let checked = |name: &str| if get_setting(name) == Some(1) { MF_CHECKED } else { MF_UNCHECKED };
    append(menu, MF_STRING | checked("LowAlerts"), ID_LOW_ALERTS, tr("Low battery alerts"));
    append(menu, MF_STRING | checked("ChargedAlerts"), ID_CHARGED_ALERTS, tr("Alert when charged"));
    overlay::append_menu(menu);
    append(menu, MF_STRING, ID_REFRESH, tr("Refresh now"));
    append(menu, MF_STRING | if autostart_enabled() { MF_CHECKED } else { MF_UNCHECKED }, ID_AUTOSTART, tr("Start with Windows"));
    AppendMenuW(menu, MF_SEPARATOR, 0, null());
    help::append_menu(menu);
    append(menu, MF_STRING, ID_REPORT, tr("Diagnostics report\u{2026}"));
    AppendMenuW(menu, MF_SEPARATOR, 0, null());
    append(menu, MF_STRING | MF_GRAYED, 0, concat!("Voltray ", env!("CARGO_PKG_VERSION")));
    append(menu, MF_STRING, ID_QUIT, tr("Quit"));

    let (mut px, mut py) = (x, y);
    if px == 0 && py == 0 {
        let mut pt = POINT { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        (px, py) = (pt.x, pt.y);
    }
    SetForegroundWindow(hwnd);
    crate::winutil::menu_theme(dark);
    let chosen = TrackPopupMenu(
        menu,
        TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON | TPM_RIGHTALIGN | TPM_BOTTOMALIGN,
        px,
        py,
        0,
        hwnd,
        null(),
    ) as usize;
    PostMessageW(hwnd, WM_NULL, 0, 0);
    DestroyMenu(menu);
    on_command(hwnd, chosen, &lines);
}

/// A menu choice from the tray menu.
unsafe fn on_command(hwnd: HWND, chosen: usize, lines: &[(String, String)]) {
    match chosen {
        ID_OPEN => open_hub(hwnd, None),
        id if id >= ID_DEVICE && id < ID_DEVICE + lines.len() => open_hub(hwnd, Some(Page::Device(lines[id - ID_DEVICE].0.clone()))),
        ID_REFRESH => {
            with_app(|a| a.cmd.send(Cmd::Refresh));
        }
        ID_AUTOSTART => {
            let ok = with_app(|a| set_autostart(!autostart_enabled(), &a.opts.to_args())).unwrap_or(false);
            if !ok {
                message_box("Voltray", tr("Could not change the \"Start with Windows\" setting."));
            }
            with_app(|a| a.update_windows());
        }
        ID_REPORT => {
            with_app(|a| a.cmd.send(Cmd::Report));
        }
        ID_LOW_ALERTS | ID_CHARGED_ALERTS => {
            let name = if chosen == ID_LOW_ALERTS { "LowAlerts" } else { "ChargedAlerts" };
            set_setting(name, (get_setting(name) != Some(1)) as u32);
            with_app(|a| a.update_windows());
        }
        ID_HIDE_OFFLINE => {
            with_app(|a| {
                a.hide_offline = !a.hide_offline;
                set_setting("HideOffline", a.hide_offline as u32);
                a.render();
            });
        }
        ID_QUIT => {
            DestroyWindow(hwnd);
        }
        help::ID_FIX => open_hub(hwnd, Some(Page::Fix)),
        help::ID_NOT_RECOGNISED => open_hub(hwnd, Some(Page::Ask)),
        id if overlay::owns(id) => {
            overlay::on_menu(id);
            with_app(|a| a.update_windows());
        }
        id if (ID_SHOW..ID_SHOW + Kind::ALL.len()).contains(&id) => {
            with_app(|a| a.toggle_show(id - ID_SHOW));
        }
        _ => {}
    }
}

/// The main window, on a page if one is given.
fn open_hub(hwnd: HWND, page: Option<Page>) {
    let Some(view) = with_app(|a| {
        let _ = a.cmd.send(Cmd::Refresh);
        a.hub_view()
    }) else {
        return;
    };
    hub::open(hwnd, view, page);
}

/// The readings saved at the last poll, if they're recent: shown at start.
fn load_last_seen(now: u32) -> Vec<Reading> {
    let Some(Value::Array(list)) = get_text(LAST_SEEN).and_then(|t| serde_json::from_str::<Value>(&t).ok()) else {
        return Vec::new();
    };
    list.iter()
        .filter(|v| v.get("t").and_then(Value::as_u64).is_some_and(|t| (now as u64).saturating_sub(t) <= 12 * 60))
        .filter_map(|v| {
            let key = v.get("key")?.as_str()?.to_string();
            let kind = v.get("kind").and_then(Value::as_str).and_then(prefs::kind_from)?;
            let name = v.get("name")?.as_str()?.chars().take(64).collect();
            let level = v.get("level")?.as_u64().filter(|l| *l <= 100)? as u8;
            let charging = v.get("charging").and_then(Value::as_bool).unwrap_or(false);
            let source = static_source(v.get("source").and_then(Value::as_str).unwrap_or(""));
            Some(Reading { key, kind, name, status: Status::Online { level, charging }, source, buds: None, check: None })
        })
        .take(16)
        .collect()
}

/// The source names readings use (they're `&'static str`).
fn static_source(s: &str) -> &'static str {
    const KNOWN: [&str; 12] = [
        "SteelSeries dongle",
        "SteelSeries GG",
        "Logitech G HUB",
        "Logitech receiver",
        "Logitech (USB cable)",
        "Razer (USB cable)",
        "Bluetooth (Windows)",
        "Bluetooth (PlayStation)",
        "USB cable",
        "Xbox wireless",
        "Razer (dongle)",
        scan::SOURCE,
    ];
    KNOWN.iter().find(|k| **k == s).copied().or_else(|| catalog::known_source(s)).unwrap_or("")
}

/// Ask GitHub for the latest version, on a thread; WM_UPDATE if it's newer.
/// Show a notification: "battery low" and "charged" take the place of the
/// one with their tag (it lists every device), the others are shown as they are.
fn pop(id: &str, xml: &str) -> bool {
    if id == NOTE_LOW || id == NOTE_FULL {
        toast::show_tagged(xml, id, false).is_ok()
    } else {
        toast::show(xml).is_ok()
    }
}

/// Ask GitHub for the latest release (only when updates are on); the answer
/// comes back as WM_UPDATE.
fn check_updates(hwnd: HWND) {
    let hwnd = hwnd as usize;
    std::thread::spawn(move || {
        let code = match update::check() {
            Ok(found) => {
                *UPDATE.lock().unwrap_or_else(|e| e.into_inner()) = found;
                0
            }
            Err(f) => f.code(),
        };
        unsafe { PostMessageW(hwnd as HWND, WM_UPDATE, code, 0) };
    });
}

/// Shown once, when Battery Tray's settings came along.
fn moved_notice(m: battery_tray::Moved) -> (String, String) {
    let came = tr("Same app, new name. Your settings and battery history came along.");
    let then = match m {
        battery_tray::Moved { installed: true, .. } => Some(tr("You can uninstall Battery Tray in Settings > Apps.").to_string()),
        battery_tray::Moved { exe: Some(p), .. } => Some(trf("You can delete the old file: {}", &[&p])),
        _ => None,
    };
    let text = then.map_or(came.to_string(), |t| format!("{came} {t}"));
    (tr("Battery Tray is now Voltray").to_string(), text)
}

/// The Store's copy, while the normal version is still installed: Windows
/// would start both.
fn both_installed() -> Option<(String, String)> {
    (store::packaged() && store::normal_installed()).then(|| {
        (
            tr("You have Voltray twice").to_string(),
            tr("The version from the website is still installed next to the one from the Microsoft Store. Uninstall it in Settings > Apps. \
                Your settings and battery history are already here.")
            .to_string(),
        )
    })
}

fn base_nid(hwnd: HWND, id: Ident) -> NOTIFYICONDATAW {
    let mut n: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    n.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    n.hWnd = hwnd;
    n.uID = id.uid;
    if let Some(g) = id.guid {
        n.uFlags = NIF_GUID;
        n.guidItem = windows_sys::core::GUID::from_u128(g);
    }
    n
}

fn balloon(hwnd: HWND, id: Ident, title: &str, text: &str, flags: u32) {
    let mut n = base_nid(hwnd, id);
    n.uFlags |= NIF_INFO;
    copy_wide(&mut n.szInfoTitle, title);
    copy_wide(&mut n.szInfo, text);
    n.dwInfoFlags = flags | NIIF_RESPECT_QUIET_TIME;
    unsafe { Shell_NotifyIconW(NIM_MODIFY, &n) };
}

/// Build an HICON from RGBA pixels.
fn make_hicon(size: u32, rgba: &[u8]) -> HICON {
    unsafe {
        let n = size as i32;
        let mut bi: BITMAPINFO = std::mem::zeroed();
        bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bi.bmiHeader.biWidth = n;
        bi.bmiHeader.biHeight = -n; // top-down
        bi.bmiHeader.biPlanes = 1;
        bi.bmiHeader.biBitCount = 32;
        bi.bmiHeader.biCompression = BI_RGB;

        let hdc = GetDC(null_mut());
        let mut bits: *mut c_void = null_mut();
        let color = CreateDIBSection(hdc, &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        ReleaseDC(null_mut(), hdc);
        if color.is_null() || bits.is_null() {
            return null_mut();
        }
        let dst = std::slice::from_raw_parts_mut(bits as *mut u8, (n * n * 4) as usize);
        for (d, s) in dst.chunks_exact_mut(4).zip(rgba.chunks_exact(4)) {
            d.copy_from_slice(&[s[2], s[1], s[0], s[3]]); // RGBA -> BGRA
        }
        // All-zero AND mask: transparency comes from the alpha channel.
        let stride = (((n + 15) / 16) * 2) as usize;
        let mask_bits = vec![0u8; stride * n as usize];
        let mask = CreateBitmap(n, n, 1, 1, mask_bits.as_ptr() as *const c_void);
        let info = ICONINFO { fIcon: 1, xHotspot: 0, yHotspot: 0, hbmMask: mask, hbmColor: color };
        let h = CreateIconIndirect(&info);
        DeleteObject(color);
        DeleteObject(mask);
        h
    }
}

fn escape_menu(s: &str) -> String {
    s.replace('&', "&&")
}

/// A device that doesn't say when it's charging: Windows' Bluetooth battery
/// level, learned devices and a few dongles. (Xbox controllers do, through Windows.)
fn guesses_charging(r: &Reading) -> bool {
    (r.source == "Bluetooth (Windows)" && !r.name.to_lowercase().contains("xbox"))
        || r.source == scan::SOURCE
        || catalog::never_says_charging(&r.key)
}

/// Lowest first; a charging device after those on battery, one that's off last.
fn urgency(r: &Reading) -> (u8, u16) {
    match r.status {
        Status::Online { level, charging } => (0, if charging { 200 + level as u16 } else { level as u16 }),
        Status::Offline => (1, 0),
        Status::Silent => (2, 0),
    }
}

impl App {
    /// The user's choices for a device, from the name and kind it reports.
    fn eff(&self, key: &str) -> Effective {
        let raw = self.last_readings.iter().find(|r| r.key == key).or_else(|| self.all.iter().find(|r| r.key == key));
        match raw {
            Some(r) => self.effective(key, &r.name, r.kind),
            None => self.effective(key, "", Kind::Other),
        }
    }

    fn hidden_pref(&self, key: &str) -> bool {
        self.prefs.get(key).hidden == Some(true)
    }

    /// The last level a device gave, since Voltray started or in its history.
    fn last_known(&self, key: &str) -> Option<u8> {
        self.last_level.get(key).copied().or_else(|| history::last_seen(self.history.samples(key)).map(|(_, l)| l))
    }

    /// What one tray icon shows, in the chosen style and colours.
    fn spec(&self, r: &Reading) -> icon::Spec {
        // "Just one icon" stands for the device that needs it most.
        let key = match r.key.as_str() {
            ONE => self.one_key(),
            // Everything is off: the last level of one of them, in grey.
            PLACEHOLDER => self.asleep_for.as_str(),
            k => k,
        };
        let warn = self.warn(key);
        let (level, charging, online) = match r.status {
            Status::Online { level, charging } => (Some(level), charging, true),
            Status::Offline => (self.last_known(key), false, false),
            Status::Silent => (None, false, false),
        };
        let own = (self.look.colours == Colours::Device && r.key != PLACEHOLDER).then(|| icon::device_rgb(self.eff(key).color, self.light));
        let color = if online { icon::color_with(level, charging, warn, self.light, own) } else { icon::color_for(None, false, warn, self.light) };
        let style = match (r.key == ONE, self.look.tray) {
            (true, _) => TrayStyle::One,
            (false, TrayStyle::One) => TrayStyle::Number,
            (false, s) => s,
        };
        // Earbuds with a level each: each side in its own colour.
        let side = |s: Side| (s.level, icon::color_with(Some(s.level), s.charging, warn, self.light, own));
        let sides = r.buds.filter(|_| online && r.kind == Kind::Earbuds).map(|b| [b.left.map(side), b.right.map(side)]);
        icon::Spec {
            style,
            kind: r.kind,
            sides,
            text: level.map_or_else(|| "--".to_string(), |l| l.to_string()),
            level,
            color,
            device: icon::device_color(color, online && charging, self.light, own),
            charging: online && charging,
            light: self.light,
            more: if r.key == ONE { self.one_more } else { 0 },
            icon_size: self.look.icon_size,
        }
    }

    /// The device "Just one icon" shows.
    fn one_key(&self) -> &str {
        &self.one_for
    }

    fn state_text(&self, r: &Reading) -> String {
        if let (Status::Online { .. }, Some(b)) = (r.status, &r.buds) {
            return hub_model::buds_text(b);
        }
        match r.status {
            Status::Online { level, charging: true } => trf("{} \u{2013} charging", &[&pct(level)]),
            Status::Online { level, charging: false } => pct(level),
            Status::Offline => match self.last_known(&r.key) {
                Some(l) => trf("off or asleep (last {})", &[&pct(l)]),
                None => tr("off or asleep").to_string(),
            },
            Status::Silent => tr("connected, level not shown yet").to_string(),
        }
    }

    fn tooltip(&self, r: &Reading) -> String {
        if r.key == PLACEHOLDER {
            if !self.asleep_tip.is_empty() {
                return self.asleep_tip.clone();
            }
            return tr("Voltray \u{2013} no device connected.\nRight-click for options").to_string();
        }
        if r.key == ONE {
            return self.one_tip.clone();
        }
        format!("{}\n{}", r.name, self.state_text(r))
    }

    /// The devices that aren't hidden, in the order they're listed.
    fn visible(&self) -> Vec<&Reading> {
        let order: Vec<String> = self.hub_devices(false).into_iter().filter(|d| !d.e.hidden).map(|d| d.key).collect();
        let mut v: Vec<&Reading> = self.all.iter().filter(|r| !self.hidden_pref(&r.key)).collect();
        v.sort_by_key(|r| order.iter().position(|k| *k == r.key).unwrap_or(usize::MAX));
        v
    }

    /// One menu line per device, with its key (a click opens its page).
    fn menu_lines(&self) -> Vec<(String, String)> {
        self.visible()
            .iter()
            .map(|r| {
                let text = format!("{}{}{} \u{2014} {}", r.kind.label(), colon(), r.name, self.state_text(r));
                (r.key.clone(), escape_menu(&text))
            })
            .collect()
    }

    fn defaults(&self) -> Defaults {
        Defaults {
            warn: hub::default_warn(self.opts.low),
            low_alerts: get_setting("LowAlerts") == Some(1),
            charged_alerts: get_setting("ChargedAlerts") == Some(1),
        }
    }

    /// A device's settings: the user's choices, the app-wide ones otherwise.
    fn effective(&self, key: &str, name: &str, kind: Kind) -> Effective {
        self.prefs.get(key).effective(name, kind, self.defaults())
    }

    /// Amber (and the low alert) at or below this level.
    fn warn(&self, key: &str) -> u8 {
        self.prefs.get(key).warn.unwrap_or_else(|| self.defaults().warn)
    }

    /// Time left on battery: from the last few hours' readings, or else
    /// from the saved history.
    fn hours_left(&self, key: &str, level: u8) -> Option<f64> {
        self.drain.get(key).and_then(Drain::hours_left).or_else(|| {
            history::drain_per_hour(self.history.samples(key)).map(|r| (level as f64 / r as f64).min(999.0))
        })
    }

    /// Every device as the main window lists it, in its order; `full` adds
    /// the history and the time left (only the order is needed otherwise).
    fn hub_devices(&self, full: bool) -> Vec<hub_model::Device> {
        let mut devices: Vec<hub_model::Device> = self
            .all
            .iter()
            .map(|r| {
                let raw = self.last_readings.iter().find(|x| x.key == r.key);
                let (model, kind) = raw.map_or((r.name.clone(), r.kind), |x| (x.name.clone(), x.kind));
                let (level, online, charging) = match r.status {
                    Status::Online { level, charging } => (Some(level), true, charging),
                    Status::Offline => (self.last_known(&r.key), false, false),
                    Status::Silent => (None, false, false),
                };
                hub_model::Device {
                    key: r.key.clone(),
                    e: self.effective(&r.key, &model, kind),
                    model,
                    kind,
                    source: panel_model::source_label(r.source).to_string(),
                    level,
                    online,
                    silent: r.status == Status::Silent,
                    asks: raw
                        .filter(|x| crate::playstation::waits_for_switch(&x.key, x.source))
                        .map(|_| get_setting(crate::playstation::ALLOWED) == Some(1)),
                    charging,
                    charging_guessed: charging && self.guessed.guessed(&r.key),
                    hours_left: level.filter(|_| full && online && !charging).and_then(|l| self.hours_left(&r.key, l)),
                    history: if full { self.history.samples(&r.key).to_vec() } else { Vec::new() },
                    buds: r.buds.filter(|_| online),
                    check: r.check,
                    health: full.then(|| self.health.summary(&r.key, panel_model::source_label(r.source), history::now_min(), tz_offset_min())),
                }
            })
            .collect();
        hub_model::arrange(&mut devices, &self.look);
        devices
    }

    /// Everything the main window and the panel show.
    fn hub_view(&self) -> hub_model::View {
        let devices = self.hub_devices(true);
        hub_model::View {
            devices,
            now: history::now_min(),
            tz: tz_offset_min(),
            updated_secs: self.updated_at.elapsed().as_secs(),
            look: self.look.clone(),
            defaults: self.defaults(),
            autostart: autostart_enabled(),
            overlay: overlay::settings(),
            add: hub_model::AddView::default(),
            ask: Default::default(),
            unread: Vec::new(),
            polled: self.polled,
            help: None,
            update: if self.look.updates.on() { self.update_state.clone() } else { hub_model::UpdateView::None },
            show: self.show,
            hide_offline: self.hide_offline,
            fix: Default::default(),
        }
    }

    /// The panel and the main window, after a choice changed.
    fn update_windows(&self) {
        if panel::is_open() {
            panel::update(self.hub_view(), self.updated_at);
        }
        if hub::is_open() {
            hub::update(self.hub_view());
        }
    }

    fn apply(&mut self) {
        let mut latest = None;
        while let Ok(r) = self.readings.try_recv() {
            latest = Some(r);
        }
        let Some(readings) = latest else { return };
        let t = self.started.elapsed().as_secs_f64();
        for r in &readings {
            if let Status::Online { level, charging } = r.status {
                self.drain.entry(r.key.clone()).or_default().push(t, level, charging);
            }
        }
        // The history, one entry per device (the one that answered, if it's seen twice).
        let mut latest: BTreeMap<&str, Option<(u8, bool)>> = BTreeMap::new();
        for r in &readings {
            let now = match r.status {
                Status::Online { level, charging } => Some((level, charging)),
                Status::Offline | Status::Silent => None,
            };
            let e = latest.entry(r.key.as_str()).or_insert(now);
            if e.is_none() {
                *e = now;
            }
        }
        let minute = history::now_min();
        let lines: Vec<String> = latest
            .into_iter()
            .filter(|(k, _)| *k != PLACEHOLDER)
            .filter_map(|(k, v)| self.history.record(k, minute, v.map(|x| x.0), v.is_some_and(|x| x.1)))
            .collect();
        if let Some(p) = &self.history_path {
            history::append(p, &lines);
        }
        if !self.polled {
            // The readings shown at start were only the last ones seen.
            self.polled = true;
            self.last_online.clear();
            self.last_status.clear();
        }
        self.last_readings = readings;
        self.updated_at = Instant::now();
        self.render();
        self.feed_health(minute);
        self.save_last_seen(minute);
        self.clock(minute);
        self.flush_queued();
        if self.auto_pending && self.look.updates == Updates::Auto && !overlay::game_running() {
            self.install_update();
        }
    }

    /// The readings of devices that answered, for the next start (written when they change).
    fn save_last_seen(&mut self, minute: u32) {
        let t = minute / 10 * 10;
        let list: Vec<Value> = self
            .last_readings
            .iter()
            .filter_map(|r| match r.status {
                Status::Online { level, charging } if r.key != PLACEHOLDER => Some(json!({
                    "key": r.key, "kind": prefs::kind_code(r.kind), "name": r.name,
                    "level": level, "charging": charging, "source": r.source, "t": t,
                })),
                _ => None,
            })
            .collect();
        let text = Value::Array(list).to_string();
        if text != self.last_seen {
            set_text(LAST_SEEN, &text);
            self.last_seen = text;
        }
    }

    /// Time-based things: the reminder, the evening check, new versions.
    fn clock(&mut self, now: u32) {
        if let Some(t) = self.look.remind_at {
            if now >= t {
                self.look.remind_at = None;
                look::save(&self.look);
                let v = self.hub_view();
                if let Some(d) = hub_model::empty_first(v.shown()) {
                    let left = d.hours_left.map(left_text);
                    let xml = toast_xml::reminder(d.e.kind.your(), &d.e.name, d.level.unwrap_or(0), left.as_deref());
                    self.notify("remind", xml, true);
                }
                self.update_windows();
            }
        }
        let local = now as i64 + tz_offset_min() as i64;
        let (day, minute) = (local.div_euclid(1440) as u32, local.rem_euclid(1440));
        if self.look.evening && minute >= 22 * 60 && get_setting("EveningDone") != Some(day) {
            set_setting("EveningDone", day);
            let v = self.hub_view();
            let lines: Vec<String> = v
                .shown()
                .filter(|d| d.online && !d.charging)
                .filter_map(|d| {
                    let l = d.level?;
                    let short = d.hours_left.is_some_and(|h| h < 12.0) || l <= d.e.warn.saturating_add(10);
                    short.then(|| match d.hours_left {
                        Some(h) => trf("{}: {}, {}", &[&d.e.name, &pct(l), &i18n::lower_first(&left_text(h))]),
                        None => format!("{}{}{}", d.e.name, colon(), pct(l)),
                    })
                })
                .collect();
            if !lines.is_empty() {
                self.notify("evening", toast_xml::evening(&lines), false);
            }
        }
        if self.look.updates.on() {
            let today = crate::found::day_number();
            if self.daily.due(get_setting("UpdateChecked"), today, now) {
                check_updates(self.hwnd);
            }
        }
    }

    /// Notifications that wait for the game to end: all of them with "Quiet
    /// while a game is full screen", and the update ones always.
    fn waits(&self, id: &str) -> bool {
        self.look.quiet_games || id == "update"
    }

    /// Show a notification, or keep it for after the game unless it's
    /// urgent. One per id: the newest says it all.
    fn notify(&mut self, id: &str, xml: String, urgent: bool) -> bool {
        self.queued.retain(|(i, _)| i != id);
        if self.waits(id) && !urgent && overlay::game_running() {
            self.queued.push((id.to_string(), xml));
            unsafe { SetTimer(self.hwnd, TIMER_GAME, 20_000, None) };
            return true;
        }
        pop(id, &xml)
    }

    /// The game ended: the alerts that waited.
    fn flush_queued(&mut self) {
        if self.queued.is_empty() {
            unsafe { KillTimer(self.hwnd, TIMER_GAME) };
            return;
        }
        let in_game = overlay::game_running();
        let (wait, now): (Vec<_>, Vec<_>) = std::mem::take(&mut self.queued).into_iter().partition(|(id, _)| in_game && self.waits(id));
        for (id, xml) in now {
            pop(&id, &xml);
        }
        self.queued = wait;
        if self.queued.is_empty() {
            unsafe { KillTimer(self.hwnd, TIMER_GAME) };
        }
    }

    /// Add a device to the "battery low" or "charged" notification: to the
    /// devices already in it while it's still there (on screen, in the
    /// notification centre, or waiting for a game to end), or alone.
    fn note(&mut self, which: &'static str, line: NoteLine) -> Vec<NoteLine> {
        let queued = self.queued.iter().any(|(i, _)| i == which);
        let entry = self.notes.entry(which).or_insert_with(|| (Vec::new(), Instant::now()));
        // If Windows doesn't say, a notification from the last half hour counts as there.
        let there = toast::present(which).unwrap_or_else(|| entry.1.elapsed() < Duration::from_secs(30 * 60));
        toast_xml::merge(&mut entry.0, queued || there, line);
        entry.1 = Instant::now();
        entry.0.clone()
    }

    /// A device that charges leaves the "battery low" notification: the
    /// others stay in it, quietly; with none left, it goes.
    fn unnote_low(&mut self, key: &str) {
        let Some((list, at)) = self.notes.get_mut(NOTE_LOW) else { return };
        if !list.iter().any(|l| l.key == key) {
            return;
        }
        list.retain(|l| l.key != key);
        *at = Instant::now();
        let list = list.clone();
        let xml = list.first().map(|l| toast_xml::low_list(&list, self.eff(&l.key).sound));
        match &xml {
            Some(x) => {
                for q in self.queued.iter_mut().filter(|(i, _)| i == NOTE_LOW) {
                    q.1 = x.clone();
                }
            }
            None => self.queued.retain(|(i, _)| i != NOTE_LOW),
        }
        if toast::present(NOTE_LOW) == Some(true) {
            match xml {
                Some(x) => {
                    let _ = toast::show_tagged(&x, NOTE_LOW, true);
                }
                None => toast::remove(NOTE_LOW),
            }
        }
    }

    /// The overlay (charge reminder) and the update link follow the choices.
    fn settings_to_others(&mut self) {
        overlay::set_reminder(self.look.start_reminder.then_some(self.look.start_below));
        if !store::packaged() {
            update::register_link(self.look.updates.on());
        }
        if !self.look.updates.on() {
            self.auto_pending = false;
        }
    }

    /// The daily check answered: `found` is a newer version (None: up to
    /// date), `code` a `Failure` code (0: it worked).
    fn update_checked(&mut self, found: Option<Release>, code: usize) {
        let now = std::mem::take(&mut self.update_now);
        if self.daily.answered(code == 0) {
            set_setting("UpdateChecked", crate::found::day_number());
        }
        if code != 0 {
            // Only said when asked for (Update now); the daily check stays quiet.
            if now {
                let v = self.release.as_ref().map_or_else(|| tr("The new version").to_string(), |r| r.version.to_string());
                self.notify("update", toast_xml::update_failed(&v, Failure::from_code(code).text()), false);
            }
            return;
        }
        let Some(r) = found else { return };
        let v = r.version.to_string();
        self.release = Some(r);
        if !matches!(self.update_state, hub_model::UpdateView::Working(..)) {
            self.update_state = hub_model::UpdateView::Ready(v.clone());
        }
        if now {
            self.install_update();
        } else {
            match self.look.updates {
                Updates::Auto if overlay::game_running() => self.auto_pending = true,
                Updates::Auto => self.install_update(),
                // Once per version; the main window keeps showing it.
                Updates::Ask if get_text("UpdateOffered").as_deref() != Some(v.as_str()) => {
                    set_text("UpdateOffered", &v);
                    self.notify("update", toast_xml::update_ready(&v), false);
                }
                _ => {}
            }
        }
        self.update_windows();
    }

    /// "Update now", from the notification or the main window.
    fn update_clicked(&mut self) {
        if !self.look.updates.on() {
            return;
        }
        if self.release.is_some() {
            self.install_update();
        } else {
            self.update_now = true;
            check_updates(self.hwnd);
        }
    }

    /// Download, check and run the new version's setup, on its own thread.
    /// The setup closes Voltray and starts the new version.
    fn install_update(&mut self) {
        let Some(r) = self.release.clone() else { return };
        if matches!(self.update_state, hub_model::UpdateView::Working(..)) {
            return;
        }
        self.auto_pending = false;
        self.update_state = hub_model::UpdateView::Working(r.version.to_string(), tr("Downloading"));
        let (hwnd, autostart) = (self.hwnd as usize, autostart_enabled());
        std::thread::spawn(move || {
            let step = |s: &'static str| {
                *UPDATE_STEP.lock().unwrap_or_else(|e| e.into_inner()) = s;
                unsafe { PostMessageW(hwnd as HWND, WM_UPDATE_STEP, 0, 0) };
            };
            let code = match update::install(&r, autostart, step) {
                // Done: the setup closes this copy before it gets here.
                Ok(mut setup) => match setup.wait() {
                    Ok(s) if s.success() => return,
                    _ => Failure::Install.code(),
                },
                Err(f) => f.code(),
            };
            unsafe { PostMessageW(hwnd as HWND, WM_UPDATE_STEP, code, 0) };
        });
        self.update_windows();
    }

    /// The update moved on a step, or stopped (`code`: a `Failure` code).
    fn update_step(&mut self, code: usize) {
        let v = match &self.update_state {
            hub_model::UpdateView::Ready(v) | hub_model::UpdateView::Working(v, _) | hub_model::UpdateView::Failed(v, _) => v.clone(),
            hub_model::UpdateView::None => return,
        };
        if code == 0 {
            let step = *UPDATE_STEP.lock().unwrap_or_else(|e| e.into_inner());
            self.update_state = hub_model::UpdateView::Working(v, step);
        } else {
            let why = Failure::from_code(code).text();
            self.update_state = hub_model::UpdateView::Failed(v.clone(), why);
            self.notify("update", toast_xml::update_failed(&v, why), false);
        }
        self.update_windows();
    }

    /// A full charge, month by month: each reading (charging guessed
    /// included) goes to health.tsv, saved now and then.
    fn feed_health(&mut self, minute: u32) {
        let tz = tz_offset_min();
        for r in self.all.iter().filter(|r| r.key != PLACEHOLDER) {
            let (level, charging) = match r.status {
                Status::Online { level, charging } => (Some(level), charging),
                Status::Offline | Status::Silent => (None, false),
            };
            self.health.feed(&r.key, minute, level, charging, tz);
        }
        if self.health.dirty && self.health_saved.elapsed() >= HEALTH_SAVE {
            self.save_health();
        }
    }

    fn save_health(&mut self) {
        if let Some(p) = &self.health_path {
            health::save(p, &mut self.health);
        }
        self.health_saved = Instant::now();
    }

    fn shown(&self, kind: Kind) -> bool {
        Kind::ALL.iter().position(|&k| k == kind).is_some_and(|i| self.show[i])
    }

    /// Show/hide one kind of device (menu > Show) and remember the choice.
    fn toggle_show(&mut self, i: usize) {
        self.show[i] = !self.show[i];
        set_setting(Kind::ALL[i].show_setting().0, self.show[i] as u32);
        self.render();
    }

    /// Bring the tray icons in line with the latest readings.
    fn render(&mut self) {
        // One reading per key; a device seen twice (receiver + charging cable)
        // keeps the one that answered.
        let mut by_key: BTreeMap<String, Reading> = BTreeMap::new();
        for r in self.last_readings.iter().filter(|r| self.shown(r.kind)).cloned() {
            let keep_prev = by_key.get(&r.key).is_some_and(|p| matches!(p.status, Status::Online { .. }));
            if !keep_prev {
                by_key.insert(r.key.clone(), r);
            }
        }

        // A device that stops answering keeps its level while it naps; a
        // level going up on one that doesn't say it's charging is charging.
        let now = Instant::now();
        self.guessed.keep(|k| by_key.contains_key(k));
        for r in by_key.values_mut() {
            match r.status {
                Status::Online { level, charging } => {
                    if self.polled {
                        self.last_online.insert(r.key.clone(), now);
                        self.last_status.insert(r.key.clone(), (r.status, r.buds));
                    }
                    // Not from the levels shown at start: they're old.
                    if charging || !guesses_charging(r) || !self.polled {
                        self.guessed.forget(&r.key);
                        continue;
                    }
                    if self.guessed.read(&r.key, level, now) {
                        r.status = Status::Online { level, charging: true };
                    }
                }
                Status::Silent => {
                    self.guessed.forget(&r.key);
                }
                Status::Offline => {
                    self.guessed.forget(&r.key);
                    if self.last_online.get(&r.key).is_some_and(|t| now.duration_since(*t) < NAP) {
                        if let Some(&(status, buds)) = self.last_status.get(&r.key) {
                            (r.status, r.buds) = (status, buds);
                        }
                    }
                }
            }
        }

        // The user's name and icon for each device (main window > device page).
        let mut all: Vec<Reading> = by_key.into_values().collect();
        let mut no_icon: HashSet<String> = HashSet::new();
        for r in &mut all {
            let e = self.effective(&r.key, &r.name, r.kind);
            r.name = e.name;
            r.kind = e.kind;
            if !e.tray || e.hidden {
                no_icon.insert(r.key.clone());
            }
            if let Status::Online { level, .. } = r.status {
                self.last_level.insert(r.key.clone(), level);
            }
        }
        all.sort_by(|a, b| (a.kind, &a.name, &a.key).cmp(&(b.kind, &b.name, &b.key)));
        self.all = all;

        // Which icons to hide: devices that are off, once the grace period is over.
        let visible: Vec<Reading> = self.all.iter().filter(|r| !self.hidden_pref(&r.key)).cloned().collect();
        let mut hidden: HashSet<String> = visible
            .iter()
            .filter(|r| {
                no_icon.contains(&r.key)
                    || (self.hide_offline
                        && r.status == Status::Offline
                        && !self.last_online.get(&r.key).is_some_and(|t| now.duration_since(*t) < OFFLINE_GRACE)
                        && self.polled)
            })
            .map(|r| r.key.clone())
            .collect();

        let mut ordered: Vec<Reading> = if self.look.tray == TrayStyle::One {
            // Just one icon: the device that needs it most, "+2" for the others.
            let with_icon: Vec<&Reading> = visible.iter().filter(|r| !hidden.contains(&r.key)).collect();
            let first = with_icon.iter().min_by_key(|r| urgency(r)).map(|r| (*r).clone());
            self.one_more = with_icon.len().saturating_sub(1);
            let mut tip = String::from("Voltray");
            for r in &with_icon {
                tip.push_str(&format!("\n{}: {}", r.name, self.state_text(r)));
            }
            self.one_tip = tip.chars().take(127).collect();
            hidden.clear();
            self.one_for = first.as_ref().map(|f| f.key.clone()).unwrap_or_default();
            first
                .map(|f| Reading { key: ONE.to_string(), kind: f.kind, name: "Voltray".to_string(), status: f.status, source: f.source, buds: None, check: None })
                .into_iter()
                .collect()
        } else {
            visible.clone()
        };

        if ordered.iter().all(|r| hidden.contains(&r.key)) {
            // Keep one icon so the menu (settings, quit) stays reachable. It
            // shows the last level of a device that's off.
            let off: Vec<hub_model::Asleep> = visible
                .iter()
                .filter(|r| !no_icon.contains(&r.key))
                .map(|r| hub_model::Asleep {
                    key: r.key.clone(),
                    kind: r.kind,
                    name: r.name.clone(),
                    level: self.last_known(&r.key),
                    paired: r.source.starts_with("Bluetooth"),
                })
                .collect();
            let first = hub_model::asleep_first(&off);
            self.asleep_for = first.map(|d| d.key.clone()).unwrap_or_default();
            self.asleep_tip = hub_model::asleep_tip(&off);
            ordered.push(Reading {
                key: PLACEHOLDER.to_string(),
                kind: first.map_or(Kind::Other, |d| d.kind),
                name: "Voltray".to_string(),
                status: Status::Offline,
                source: "",
                buds: None,
                check: None,
            });
        }

        // Icon order: headset 100, mouse 200, keyboard 300 (+1 for a second one).
        let mut per_kind: HashMap<Kind, u32> = HashMap::new();
        let assigned: Vec<(Reading, u32)> = ordered
            .into_iter()
            .map(|r| {
                let n = per_kind.entry(r.kind).or_insert(0);
                let order = r.kind.order_base() + *n;
                *n += 1;
                (r, order)
            })
            .collect();

        // Remove icons for devices that are gone, before adding any.
        let stale: Vec<String> =
            self.slots.keys().filter(|k| !assigned.iter().any(|(r, _)| &r.key == *k)).cloned().collect();
        for k in stale {
            if let Some(s) = self.slots.remove(&k) {
                self.delete_icon(&s);
            }
        }

        for (r, order) in assigned {
            let key = r.key.clone();
            let hide = hidden.contains(&key);
            match self.slots.get_mut(&key) {
                Some(slot) => {
                    slot.reading = r;
                    slot.hidden = hide;
                    slot.order = order;
                }
                None => {
                    // Each device keeps its own icon identity, so Windows
                    // remembers where the user put it.
                    let ident = Ident { uid: taskbar::icon_uid(&key), guid: Some(taskbar::icon_guid(&self.exe, &key)) };
                    self.slots.insert(
                        key.clone(),
                        Slot { ident, order, reading: r, hicon: null_mut(), drawn: None, added: false, hidden: hide },
                    );
                }
            }
            self.sync(&key);
        }
        for r in &visible {
            self.maybe_warn(&r.key);
        }
        self.maybe_welcome();
        self.readd_attempts = 0;
        self.schedule_readd();
        if self.promote_passes == 0 {
            // In case Windows recorded an icon late: cheap when there's nothing left to do.
            self.promote_new_icons();
        }
        overlay::update(self.overlay_devices());
        self.update_windows();
    }

    /// What the in-game overlay can show: the devices that aren't hidden, in the user's order.
    fn overlay_devices(&self) -> Vec<overlay_model::Device> {
        self.visible()
            .iter()
            .map(|r| {
                let (level, charging) = match r.status {
                    Status::Online { level, charging } => (Some(level), charging),
                    Status::Offline | Status::Silent => (None, false),
                };
                let left = match level {
                    Some(l) if !charging => self.hours_left(&r.key, l).map(left_text),
                    _ => None,
                };
                let low = self.warn(&r.key);
                overlay_model::Device { key: r.key.clone(), kind: r.kind, name: r.name.clone(), level, charging, left, low }
            })
            .collect()
    }

    /// Right after sign-in the taskbar may refuse icons: retry every 3 s for a minute.
    fn schedule_readd(&mut self) {
        if self.slots.values().any(|s| !s.added) && self.readd_attempts < 20 {
            self.readd_attempts += 1;
            unsafe { SetTimer(self.hwnd, TIMER_READD, 3000, None) };
        }
    }

    fn add_missing(&mut self) {
        let keys: Vec<String> = self.slots.iter().filter(|(_, s)| !s.added).map(|(k, _)| k.clone()).collect();
        for k in &keys {
            self.sync(k);
        }
        self.maybe_welcome();
        self.schedule_readd();
    }

    /// Draw (if needed) and add/update the icon for one slot.
    fn sync(&mut self, key: &str) {
        let Some(slot) = self.slots.get(key) else { return };
        let spec = self.spec(&slot.reading);
        let tip = self.tooltip(&slot.reading);
        let (hwnd, size) = (self.hwnd, self.icon_size);
        let slot = self.slots.get_mut(key).unwrap();

        let wanted = (spec, size);
        if slot.hicon.is_null() || slot.drawn.as_ref() != Some(&wanted) {
            let h = make_hicon(size, &icon::render_spec(size, &wanted.0));
            if !h.is_null() {
                if !slot.hicon.is_null() {
                    unsafe { DestroyIcon(slot.hicon) };
                }
                slot.hicon = h;
                slot.drawn = Some(wanted);
            }
        }

        let (hidden, hicon) = (slot.hidden, slot.hicon);
        let fill = |id: Ident| {
            let mut n = base_nid(hwnd, id);
            n.uFlags |= NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP | NIF_STATE;
            n.dwStateMask = NIS_HIDDEN;
            n.dwState = if hidden { NIS_HIDDEN } else { 0 };
            n.uCallbackMessage = WM_TRAY;
            n.hIcon = hicon;
            copy_wide(&mut n.szTip, &tip);
            n
        };
        let mut n = fill(slot.ident);
        let mut added_now = false;
        unsafe {
            if slot.added && Shell_NotifyIconW(NIM_MODIFY, &n) == 0 {
                slot.added = false;
            }
            if !slot.added {
                if slot.ident.guid.is_some() {
                    // A copy that crashed can leave its icon behind, and the
                    // same GUID can't be added twice.
                    Shell_NotifyIconW(NIM_DELETE, &base_nid(hwnd, slot.ident));
                }
                let mut ok = Shell_NotifyIconW(NIM_ADD, &n) != 0;
                if !ok && slot.ident.guid.is_some() {
                    // Windows refused the GUID (it's tied to the exe path that
                    // first used it): fall back to a classic icon id.
                    let classic = Ident { uid: slot.ident.uid, guid: None };
                    let m = fill(classic);
                    if Shell_NotifyIconW(NIM_ADD, &m) != 0 {
                        slot.ident = classic;
                        n = m;
                        ok = true;
                    }
                }
                if ok {
                    n.Anonymous.uVersion = NOTIFYICON_VERSION_4;
                    Shell_NotifyIconW(NIM_SETVERSION, &n);
                    slot.added = true;
                    added_now = slot.ident.guid.is_some();
                }
            }
        }
        if added_now {
            self.promote_passes = 20;
            unsafe { SetTimer(hwnd, TIMER_PROMOTE, 1000, None) };
        }
    }

    /// Windows 11 puts new icons in the ^ menu. Put each of ours on the
    /// taskbar once; after that, wherever the user moves it, it stays.
    fn promote_new_icons(&mut self) {
        if store::packaged() {
            self.promote_passes = 0;
            return;
        }
        let pending: Vec<(u128, u32)> = self
            .slots
            .values()
            .filter(|s| s.added)
            .filter_map(|s| s.ident.guid.map(|g| (g, s.ident.uid)))
            .filter(|(g, _)| !taskbar::win::done(*g))
            .collect();
        // Nothing left to do, or no list of icons (Windows 10).
        let entries = if pending.is_empty() { None } else { taskbar::win::entries() };
        let Some(entries) = entries else {
            self.promote_passes = 0;
            return;
        };
        for (g, uid) in pending {
            // Windows may not have recorded a brand-new icon yet: try again on the next pass.
            let Some((sub, e)) = entries.iter().find(|(_, e)| taskbar::is_ours(e, &self.exe, Some(g), uid)) else { continue };
            let tries = self.promote_tries.entry(g).or_insert(0);
            match taskbar::step(e, *tries) {
                taskbar::Step::Done => taskbar::win::mark_done(g),
                taskbar::Step::Promote => {
                    taskbar::win::promote(sub);
                    *tries += 1;
                }
            }
        }
        if self.promote_passes > 0 {
            self.promote_passes -= 1;
            unsafe { SetTimer(self.hwnd, TIMER_PROMOTE, 2000, None) };
        }
    }

    /// Low battery and charging-done notifications, each off until turned on.
    /// One per state change: low, then very low; done once per charge. None
    /// for hidden devices, none before the devices first answered, and while
    /// a game fills the screen they wait (unless the device is about to die).
    fn maybe_warn(&mut self, key: &str) {
        if !self.polled || key == PLACEHOLDER || self.hidden_pref(key) {
            return;
        }
        let Some(r) = self.all.iter().find(|r| r.key == key) else { return };
        let Status::Online { level, charging } = r.status else { return };
        let (kind, name) = (r.kind.label(), r.name.clone());
        let was_charging = self.was_charging.insert(key.to_string(), charging).unwrap_or(charging);
        // A classic balloon on the first icon, if notifications can't be shown.
        let first = self.slots.values().filter(|s| s.added).min_by_key(|s| s.order).map(|s| s.ident);
        let e = self.eff(key);
        let low = e.warn;

        if !charging && level <= low {
            let tag = if level <= panel_model::CRITICAL { "crit" } else { "low" };
            let id = format!("{key}:{tag}");
            if !self.warned.contains(&id) && e.low_alert {
                let hours = self.hours_left(key, level);
                let left = hours.map(left_text);
                let urgent = level <= 5 || hours.is_some_and(|h| h < 0.25);
                // A second device joins the notification that's there.
                let line = NoteLine { key: key.to_string(), kind, name: name.clone(), level, left };
                let list = self.note(NOTE_LOW, line);
                let xml = toast_xml::low_list(&list, e.sound);
                if !self.notify(NOTE_LOW, xml, urgent) {
                    if let Some(icon) = first {
                        balloon(self.hwnd, icon, &trf("{} battery low", &[&kind]), &trf("{} is at {}.", &[&name, &pct(level)]), NIIF_WARNING);
                    }
                }
                self.warned.insert(id);
            }
        } else if charging || level > low.saturating_add(5) {
            self.warned.remove(&format!("{key}:low"));
            self.warned.remove(&format!("{key}:crit"));
            self.unnote_low(key);
        }

        // Done: 100% while charging, or unplugged from the charger at 95% or more.
        let done = (charging && level >= 100) || (was_charging && !charging && level >= 95);
        let full = format!("{key}:full");
        if done && !self.warned.contains(&full) {
            let line = NoteLine { key: key.to_string(), kind, name: name.clone(), level: 100, left: None };
            let list = if e.charged_alert { self.note(NOTE_FULL, line) } else { Vec::new() };
            if e.charged_alert && !self.notify(NOTE_FULL, toast_xml::charged_list(&list, e.sound), false) {
                if let Some(icon) = first {
                    balloon(self.hwnd, icon, &trf("{} charged", &[&kind]), &trf("{} is at {}.", &[&name, &pct(100)]), NIIF_INFO);
                }
            }
            self.warned.insert(full);
        } else if !charging && level < 90 {
            self.warned.remove(&full);
        }
    }

    /// First run only: explain where the icons are on Windows 11. Also shows
    /// a pending one-off notice.
    fn maybe_welcome(&mut self) {
        if self.notice.is_some() {
            if let Some(first) = self.slots.values().filter(|s| s.added && !s.hidden).min_by_key(|s| s.order) {
                let (title, text) = self.notice.take().unwrap();
                balloon(self.hwnd, first.ident, &title, &text, NIIF_INFO);
                return;
            }
        }
        if get_setting("Welcomed").is_some() {
            return;
        }
        let Some(first) = self.slots.values().filter(|s| s.added && !s.hidden).min_by_key(|s| s.order) else { return };
        balloon(
            self.hwnd,
            first.ident,
            tr("Voltray is running"),
            if store::packaged() {
                tr("It starts with Windows (right-click an icon to change). Windows puts new icons in the ^ menu: \
                    drag them next to the clock to always see them.")
            } else {
                tr("It starts with Windows (right-click an icon to change). Each device has its own icon on the taskbar: \
                    drag one into the ^ menu to hide it, and it stays where you put it.")
            },
            NIIF_INFO,
        );
        set_setting("Welcomed", 1);
    }

    fn restyle(&mut self) {
        self.light = light_taskbar();
        self.icon_size = icon_size();
        let keys: Vec<String> = self.slots.keys().cloned().collect();
        for k in keys {
            self.sync(&k);
        }
    }

    fn readd_all(&mut self) {
        let keys: Vec<String> = self.slots.keys().cloned().collect();
        for k in keys {
            if let Some(s) = self.slots.get_mut(&k) {
                s.added = false;
            }
            self.sync(&k);
        }
    }

    fn delete_icon(&self, s: &Slot) {
        let n = base_nid(self.hwnd, s.ident);
        unsafe {
            Shell_NotifyIconW(NIM_DELETE, &n);
            if !s.hicon.is_null() {
                DestroyIcon(s.hicon);
            }
        }
    }

    fn shutdown(mut self) {
        if self.health.dirty {
            self.save_health();
        }
        panel::close();
        hub::close();
        overlay::shutdown();
        for s in self.slots.values() {
            self.delete_icon(s);
        }
        let _ = self.cmd.send(Cmd::Quit);
    }
}
