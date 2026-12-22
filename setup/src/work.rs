//! The install itself, on its own thread: ask GitHub, download, check, run the
//! versioned setup silently, start the app. Also what the setup reads from the
//! registry (installed version, "Start with Windows").

use crate::autostart::{self, Seen};
use crate::release::{self, Release, Version};
use crate::screen::{Failure, Screen, Step};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::ERROR_SUCCESS;
use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_BINARY, RRF_RT_REG_DWORD, RRF_RT_REG_SZ};
use windows_sys::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, PostMessageW, ASFW_ANY, WM_APP};

pub const WM_UPDATE: u32 = WM_APP + 1;

const UNINST_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Voltray";
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APPROVED_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const SETTINGS_KEY: &str = r"Software\Voltray";
/// The same for Battery Tray, Voltray's name before 0.19.
const OLD_UNINST_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\BatteryTray";
const OLD_SETTINGS_KEY: &str = r"Software\BatteryTray";

/// What the window and the install thread share.
pub struct Shared {
    pub screen: Mutex<Screen>,
    pub cancel: AtomicBool,
    pub hwnd: AtomicIsize,
}

impl Shared {
    pub fn new(screen: Screen) -> Arc<Shared> {
        Arc::new(Shared { screen: Mutex::new(screen), cancel: AtomicBool::new(false), hwnd: AtomicIsize::new(0) })
    }

    pub fn screen(&self) -> Screen {
        self.screen.lock().map(|s| s.clone()).unwrap_or(Screen::Failed(Failure::Disk))
    }

    pub fn set(&self, s: Screen) {
        if let Ok(mut g) = self.screen.lock() {
            *g = s;
        }
        let hwnd = self.hwnd.load(Ordering::Relaxed);
        if hwnd != 0 {
            unsafe { PostMessageW(hwnd as _, WM_UPDATE, 0, 0) };
        }
    }
}

enum Stop {
    Failed(Failure),
    Cancelled,
}

impl From<Failure> for Stop {
    fn from(f: Failure) -> Stop {
        Stop::Failed(f)
    }
}

/// Runs on its own thread from the Install, Install again or Try again click.
pub fn install(sh: Arc<Shared>, again: bool, autostart: bool) {
    sh.cancel.store(false, Ordering::Relaxed);
    sh.set(Screen::Working { version: None, step: Step::Looking, got: 0, total: 0 });
    let end = match run(&sh, again, autostart) {
        Ok(s) => s,
        Err(Stop::Failed(f)) => Screen::Failed(f),
        Err(Stop::Cancelled) => ready(autostart),
    };
    sh.set(end);
}

fn run(sh: &Shared, again: bool, autostart: bool) -> Result<Screen, Stop> {
    let agent = agent();
    let r = latest(&agent)?;
    check_cancel(sh)?;
    if !again && release::up_to_date(installed_version(), r.version) {
        return Ok(Screen::UpToDate { version: r.version });
    }
    let dir = temp_dir().ok_or(Failure::Disk)?;
    let result = download_check_install(sh, &agent, &r, &dir, autostart);
    let _ = std::fs::remove_dir_all(&dir);
    result?;
    start_app(false);
    Ok(Screen::Done { version: r.version })
}

fn check_cancel(sh: &Shared) -> Result<(), Stop> {
    if sh.cancel.load(Ordering::Relaxed) {
        Err(Stop::Cancelled)
    } else {
        Ok(())
    }
}

fn agent() -> ureq::Agent {
    use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
    ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(20)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .timeout_per_read(Some(Duration::from_secs(30)))
        .http_status_as_error(false)
        // Never follow a redirect to plain HTTP.
        .https_only(true)
        .user_agent(concat!("VoltraySetup/", env!("CARGO_PKG_VERSION")))
        .tls_config(TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build())
        .build()
        .into()
}

fn status_failure(code: u16) -> Failure {
    match code {
        404 => Failure::NoSetup,
        _ => Failure::Busy,
    }
}

/// GitHub's latest release and the setup in it.
fn latest(agent: &ureq::Agent) -> Result<Release, Failure> {
    let mut resp = agent
        .get(release::LATEST)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .call()
        .map_err(|_| Failure::Offline)?;
    let code = resp.status().as_u16();
    if code != 200 {
        return Err(status_failure(code));
    }
    let body = resp.body_mut().with_config().limit(4 * 1024 * 1024).read_to_string().map_err(|_| Failure::Offline)?;
    let json: serde_json::Value = serde_json::from_str(&body).map_err(|_| Failure::Busy)?;
    release::pick(&json).map_err(|_| Failure::NoSetup)
}

/// A new, empty folder of our own in %TEMP% for the download.
fn temp_dir() -> Option<PathBuf> {
    let base = std::env::temp_dir();
    for i in 0..8u32 {
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        let dir = base.join(format!("VoltraySetup-{:x}{:x}{i}", t, std::process::id()));
        if std::fs::create_dir(&dir).is_ok() {
            return Some(dir);
        }
    }
    None
}

fn download_check_install(sh: &Shared, agent: &ureq::Agent, r: &Release, dir: &Path, autostart: bool) -> Result<(), Stop> {
    let working = |step, got| Screen::Working { version: Some(r.version), step, got, total: r.size };
    sh.set(working(Step::Download, 0));

    // Download.
    let path = dir.join(&r.name);
    {
        let mut resp = agent.get(&r.url).call().map_err(|_| Failure::Offline)?;
        let code = resp.status().as_u16();
        if code != 200 {
            return Err(status_failure(code).into());
        }
        let mut body = resp.body_mut().with_config().limit(release::MAX_SIZE).reader();
        let mut file = std::fs::File::create(&path).map_err(|_| Failure::Disk)?;
        let mut buf = vec![0u8; 64 * 1024];
        let (mut got, mut shown) = (0u64, Instant::now());
        loop {
            check_cancel(sh)?;
            let n = body.read(&mut buf).map_err(|_| Failure::Offline)?;
            if n == 0 {
                break;
            }
            got += n as u64;
            if got > r.size {
                return Err(Failure::Mismatch.into());
            }
            file.write_all(&buf[..n]).map_err(|_| Failure::Disk)?;
            if shown.elapsed() >= Duration::from_millis(80) {
                sh.set(working(Step::Download, got));
                shown = Instant::now();
            }
        }
        file.sync_all().map_err(|_| Failure::Disk)?;
        sh.set(working(Step::Download, got));
    }

    // Check: read it back through a handle that keeps anyone from changing it
    // until the setup has run, so the file checked is the file that runs.
    sh.set(working(Step::Check, r.size));
    let held = {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_SHARE_READ: u32 = 1;
        std::fs::OpenOptions::new().read(true).share_mode(FILE_SHARE_READ).open(&path).map_err(|_| Failure::Disk)?
    };
    let mut hasher = Sha256::new();
    let mut len = 0u64;
    let mut buf = vec![0u8; 64 * 1024];
    let mut f = &held;
    loop {
        let n = f.read(&mut buf).map_err(|_| Failure::Disk)?;
        if n == 0 {
            break;
        }
        len += n as u64;
        hasher.update(&buf[..n]);
    }
    let sum: [u8; 32] = hasher.finalize().into();
    if len != r.size || sum != r.sha256 {
        return Err(Failure::Mismatch.into());
    }
    check_cancel(sh)?;

    // Install: the versioned setup, silently. It closes a running Voltray first.
    sh.set(working(Step::Install, r.size));
    let status = std::process::Command::new(&path)
        .arg("/S")
        .arg(if autostart { "/AUTOSTART=1" } else { "/AUTOSTART=0" })
        .current_dir(dir)
        .status()
        .map_err(|_| Failure::InstallFailed)?;
    drop(held);
    if !status.success() {
        return Err(Failure::InstallFailed.into());
    }
    Ok(())
}

// ---------------------------------------------------------------- the installed app

fn reg_str(key: &str, value: &str) -> Option<String> {
    let (k, v) = (wide(key), wide(value));
    let mut buf = vec![0u16; 1024];
    let mut size = (buf.len() * 2) as u32;
    let rc = unsafe { RegGetValueW(HKEY_CURRENT_USER, k.as_ptr(), v.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), buf.as_mut_ptr() as _, &mut size) };
    if rc != ERROR_SUCCESS {
        return None;
    }
    let n = (size as usize / 2).min(buf.len());
    let s = String::from_utf16_lossy(&buf[..n]);
    Some(s.trim_end_matches('\0').to_string())
}

fn reg_dword(key: &str, value: &str) -> Option<u32> {
    let (k, v) = (wide(key), wide(value));
    let mut out = 0u32;
    let mut size = 4u32;
    let rc = unsafe { RegGetValueW(HKEY_CURRENT_USER, k.as_ptr(), v.as_ptr(), RRF_RT_REG_DWORD, std::ptr::null_mut(), &mut out as *mut u32 as _, &mut size) };
    (rc == ERROR_SUCCESS).then_some(out)
}

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

pub fn installed_version() -> Option<Version> {
    reg_str(UNINST_KEY, "DisplayVersion").and_then(|v| Version::parse(&v))
}

/// Battery Tray, Voltray's name before 0.19, is installed: the versioned setup
/// takes it out, and the app brings its settings and history along.
fn battery_tray_installed() -> bool {
    reg_str(OLD_UNINST_KEY, "DisplayVersion").is_some()
}

pub fn ready(autostart: bool) -> Screen {
    Screen::Ready { autostart, renamed: battery_tray_installed() }
}

/// "Start with Windows" starts as it was on this PC (under Voltray's name, or
/// Battery Tray's), else ticked: the same rule as the full setup's last page.
pub fn autostart_default() -> bool {
    autostart::ticked(seen("Voltray", SETTINGS_KEY), seen("BatteryTray", OLD_SETTINGS_KEY))
}

fn seen(name: &str, settings: &str) -> Seen {
    // StartupApproved holds 12 bytes; an odd first byte means "disabled".
    let (key, value) = (wide(APPROVED_KEY), wide(name));
    let mut data = [0u8; 12];
    let mut size = data.len() as u32;
    let rc = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), value.as_ptr(), RRF_RT_REG_BINARY, std::ptr::null_mut(), data.as_mut_ptr() as _, &mut size)
    };
    Seen {
        entry: reg_str(RUN_KEY, name).is_some(),
        disabled: rc == ERROR_SUCCESS && size > 0 && data[0] & 1 == 1,
        chosen: reg_dword(settings, "AutostartDefaultApplied").is_some(),
    }
}

fn installed_exe() -> Option<PathBuf> {
    let dir = reg_str(UNINST_KEY, "InstallLocation").map(PathBuf::from).or_else(|| {
        std::env::var_os("LOCALAPPDATA").map(|l| PathBuf::from(l).join("Programs").join("Voltray"))
    })?;
    let exe = dir.join("voltray.exe");
    exe.is_file().then_some(exe)
}

/// Starts Voltray; `open` also opens its main window (if it's already
/// running, the new copy asks the running one to). Versions before 0.17.0
/// don't know `--open`.
pub fn start_app(open: bool) -> bool {
    let Some(exe) = installed_exe() else { return false };
    let mut cmd = std::process::Command::new(&exe);
    if open && installed_version().is_some_and(|v| v >= Version(0, 17, 0)) {
        cmd.arg("--open");
    }
    if let Some(dir) = exe.parent() {
        cmd.current_dir(dir);
    }
    unsafe { AllowSetForegroundWindow(ASFW_ANY) };
    cmd.spawn().is_ok()
}
