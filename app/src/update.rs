//! One-click updates: the setup of GitHub's latest release, downloaded into
//! %LOCALAPPDATA%\Voltray\update, checked against the SHA-256 GitHub gives
//! for it, then run silently (tray.rs). Only when the user turned updates on.
//! The release rules (which file, from where, how big) are the online
//! setup's own, in setup/src/release.rs.

use crate::i18n::tr;
use crate::release::{self, Release, Version};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// This version.
pub fn current() -> Version {
    Version::parse(env!("CARGO_PKG_VERSION")).unwrap_or(Version(0, 0, 0))
}

/// Why an update didn't happen. Nothing is installed in any of these cases.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    /// GitHub couldn't be reached, or the download broke off.
    Offline,
    /// The latest release has no setup that can be checked.
    NoSetup,
    /// The file isn't the one GitHub describes (size or SHA-256).
    Mismatch,
    /// It couldn't be saved or read back.
    Disk,
    /// The setup didn't start.
    Install,
}

impl Failure {
    pub fn code(self) -> usize {
        match self {
            Failure::Offline => 1,
            Failure::NoSetup => 2,
            Failure::Mismatch => 3,
            Failure::Disk => 4,
            Failure::Install => 5,
        }
    }

    pub fn from_code(c: usize) -> Failure {
        match c {
            2 => Failure::NoSetup,
            3 => Failure::Mismatch,
            4 => Failure::Disk,
            5 => Failure::Install,
            _ => Failure::Offline,
        }
    }

    /// One plain sentence for the main window and the notification.
    pub fn text(self) -> &'static str {
        match self {
            Failure::Offline => tr("GitHub couldn't be reached. Nothing was installed."),
            Failure::NoSetup => tr("The new version has no setup to check yet. Nothing was installed."),
            Failure::Mismatch => tr("The download didn't match GitHub's fingerprint, so nothing was installed."),
            Failure::Disk => tr("The download couldn't be saved. Nothing was installed."),
            Failure::Install => tr("The setup didn't start. Nothing was installed."),
        }
    }
}

fn agent() -> ureq::Agent {
    #[allow(unused_mut)]
    let mut b = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(20)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .timeout_per_read(Some(Duration::from_secs(30)))
        .http_status_as_error(false)
        // Never follow a redirect to plain HTTP.
        .https_only(true)
        .user_agent(concat!("Voltray/", env!("CARGO_PKG_VERSION")));
    #[cfg(windows)]
    {
        use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
        b = b.tls_config(TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build());
    }
    b.build().into()
}

/// The latest release's setup, when it's newer than this version. Sends
/// nothing but the request.
pub fn check() -> Result<Option<Release>, Failure> {
    let mut resp = agent()
        .get(release::LATEST)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .call()
        .map_err(|_| Failure::Offline)?;
    match resp.status().as_u16() {
        200 => {}
        404 => return Err(Failure::NoSetup),
        _ => return Err(Failure::Offline),
    }
    let body = resp.body_mut().with_config().limit(4 * 1024 * 1024).read_to_string().map_err(|_| Failure::Offline)?;
    let json: serde_json::Value = serde_json::from_str(&body).map_err(|_| Failure::Offline)?;
    newer_than(&json, current())
}

/// From GitHub's answer: the setup to install, if it's newer than `this`.
pub fn newer_than(json: &serde_json::Value, this: Version) -> Result<Option<Release>, Failure> {
    let r = release::pick(json).map_err(|_| Failure::NoSetup)?;
    Ok((r.version > this).then_some(r))
}

/// %LOCALAPPDATA%\Voltray\update: only ever Voltray's setups.
pub fn folder() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from)?;
    Some(base.join("Voltray").join("update"))
}

/// Download the setup into `dir` (emptied of older setups first). `step` is
/// told when the download is done and the check starts.
pub fn download(r: &Release, dir: &Path) -> Result<PathBuf, Failure> {
    std::fs::create_dir_all(dir).map_err(|_| Failure::Disk)?;
    if let Ok(list) = std::fs::read_dir(dir) {
        for e in list.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if release::setup_version(&name).is_some() {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
    let path = dir.join(&r.name);
    let mut resp = agent().get(&r.url).call().map_err(|_| Failure::Offline)?;
    if resp.status().as_u16() != 200 {
        return Err(Failure::Offline);
    }
    let mut body = resp.body_mut().with_config().limit(release::MAX_SIZE).reader();
    let mut file = std::fs::File::create(&path).map_err(|_| Failure::Disk)?;
    let mut buf = vec![0u8; 64 * 1024];
    let mut got = 0u64;
    loop {
        let n = body.read(&mut buf).map_err(|_| Failure::Offline)?;
        if n == 0 {
            break;
        }
        got += n as u64;
        if got > r.size {
            drop(file);
            let _ = std::fs::remove_file(&path);
            return Err(Failure::Mismatch);
        }
        file.write_all(&buf[..n]).map_err(|_| Failure::Disk)?;
    }
    file.sync_all().map_err(|_| Failure::Disk)?;
    Ok(path)
}

/// Does what `f` reads match the release (size and SHA-256)?
pub fn matches(mut f: impl Read, r: &Release) -> Result<bool, Failure> {
    let mut hasher = Sha256::new();
    let mut len = 0u64;
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = f.read(&mut buf).map_err(|_| Failure::Disk)?;
        if n == 0 {
            break;
        }
        len += n as u64;
        hasher.update(&buf[..n]);
    }
    let sum: [u8; 32] = hasher.finalize().into();
    Ok(len == r.size && sum == r.sha256)
}

/// Download, check and start the setup of `r`, silently. The setup closes
/// this copy, installs, and starts the new version (`/START`); "Start with
/// Windows" stays as it is. `step` is told what's happening ("Downloading",
/// "Checking", "Installing"). Nothing runs unless the file is exactly the
/// one GitHub describes. Gives the running setup.
#[cfg(windows)]
pub fn install(r: &Release, autostart: bool, step: impl Fn(&'static str)) -> Result<std::process::Child, Failure> {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = folder().ok_or(Failure::Disk)?;
    step(tr("Downloading"));
    let path = download(r, &dir)?;
    // Read back through a handle that keeps anyone from changing the file
    // until the setup has started, so the file checked is the file that runs.
    step(tr("Checking"));
    const FILE_SHARE_READ: u32 = 1;
    let held = std::fs::OpenOptions::new().read(true).share_mode(FILE_SHARE_READ).open(&path).map_err(|_| Failure::Disk)?;
    if !matches(&held, r)? {
        drop(held);
        let _ = std::fs::remove_file(&path);
        return Err(Failure::Mismatch);
    }
    step(tr("Installing"));
    // The new version says "You're on …" once, at its first start.
    crate::winutil::set_text(UPDATED_TO, &r.version.to_string());
    let started = std::process::Command::new(&path)
        .arg("/S")
        .arg(if autostart { "/AUTOSTART=1" } else { "/AUTOSTART=0" })
        .arg("/START")
        .current_dir(&dir)
        .spawn();
    drop(held);
    started.map_err(|_| {
        crate::winutil::delete_setting(UPDATED_TO);
        Failure::Install
    })
}

/// Set just before the setup runs: the version being installed.
pub const UPDATED_TO: &str = "UpdatedTo";

/// At start: was this copy just installed by an update? Then say so once.
#[cfg(windows)]
pub fn just_updated() -> bool {
    let Some(v) = crate::winutil::get_text(UPDATED_TO) else { return false };
    crate::winutil::delete_setting(UPDATED_TO);
    let done = Version::parse(&v) == Some(current());
    if done {
        // The setup that ran is no longer needed (once it has quit).
        std::thread::spawn(|| {
            std::thread::sleep(Duration::from_secs(60));
            if let Some(dir) = folder() {
                let _ = std::fs::remove_dir_all(dir);
            }
        });
    }
    done
}

/// The "Update now" button's link (voltray:update): registered for
/// this user while updates are on, gone when they're off. It starts this exe
/// with `--link`, which only hands the click to the running copy.
#[cfg(windows)]
pub fn register_link(on: bool) {
    use crate::winutil::wide;
    use windows_sys::Win32::System::Registry::*;
    let root = format!(r"Software\Classes\{}", crate::model::SCHEME);
    unsafe {
        let k = wide(&root);
        if !on {
            RegDeleteTreeW(HKEY_CURRENT_USER, k.as_ptr());
            return;
        }
        let Ok(exe) = std::env::current_exe() else { return };
        let set = |key: &str, name: Option<&str>, value: &str| {
            let (k, v) = (wide(key), wide(value));
            let n = name.map(wide);
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                k.as_ptr(),
                n.as_ref().map_or(std::ptr::null(), |n| n.as_ptr()),
                REG_SZ,
                v.as_ptr() as *const _,
                (v.len() * 2) as u32,
            );
        };
        set(&root, None, "URL:Voltray");
        set(&root, Some("URL Protocol"), "");
        set(&format!(r"{root}\shell\open\command"), None, &format!("\"{}\" --link \"%1\"", exe.display()));
    }
}

/// When the daily check runs. A check that fails (no network yet at sign-in)
/// doesn't count: it's tried again after 10 minutes, then 20, then every 40.
#[derive(Default, Debug)]
pub struct Daily {
    /// The last try, in minutes, and how many failed in a row before it.
    last: Option<(u32, u32)>,
    failed: u32,
}

impl Daily {
    const RETRY_MIN: u32 = 10;

    /// Is it time to ask? `done`: the day of the last check that worked.
    pub fn due(&mut self, done: Option<u32>, today: u32, now: u32) -> bool {
        if done == Some(today) {
            return false;
        }
        if let Some((at, failed)) = self.last {
            if now.saturating_sub(at) < Self::RETRY_MIN << failed.saturating_sub(1).min(2) {
                return false;
            }
        }
        self.last = Some((now, self.failed + 1));
        true
    }

    /// GitHub answered, or not. True: today's check is done.
    pub fn answered(&mut self, worked: bool) -> bool {
        if worked {
            *self = Daily::default();
        } else {
            self.failed += 1;
        }
        worked
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_check_is_tried_again_the_same_day() {
        let mut d = Daily::default();
        // Sign-in, before the Wi-Fi is up.
        assert!(d.due(Some(19), 20, 1000));
        assert!(!d.due(Some(19), 20, 1001), "one at a time");
        assert!(!d.answered(false), "a failure isn't today's check");
        assert!(!d.due(Some(19), 20, 1009));
        assert!(d.due(Some(19), 20, 1010));
        d.answered(false);
        assert!(!d.due(Some(19), 20, 1029));
        assert!(d.due(Some(19), 20, 1030));
        for _ in 0..40 {
            d.answered(false);
        }
        assert!(d.due(Some(19), 20, 1070), "never more than 40 minutes apart");
        assert!(d.answered(true));
        assert!(!d.due(Some(20), 20, 1071), "once a day when it works");
        assert!(d.due(Some(20), 21, 2500), "and again the next day");
    }
    use serde_json::json;

    fn answer(version: &str, data: &[u8]) -> serde_json::Value {
        let sum: [u8; 32] = Sha256::digest(data).into();
        let hex: String = sum.iter().map(|b| format!("{b:02x}")).collect();
        let name = format!("VoltraySetup-{version}.exe");
        json!({ "tag_name": format!("v{version}"), "assets": [{
            "name": name,
            "size": data.len(),
            "digest": format!("sha256:{hex}"),
            "browser_download_url": format!("https://github.com/Octaz08/voltray/releases/download/v{version}/{name}"),
        }]})
    }

    #[test]
    fn only_a_newer_version_is_offered() {
        let j = answer("0.19.0", b"setup");
        assert_eq!(newer_than(&j, Version(0, 18, 0)).unwrap().map(|r| r.version), Some(Version(0, 19, 0)));
        assert_eq!(newer_than(&j, Version(0, 19, 0)).unwrap(), None);
        assert_eq!(newer_than(&j, Version(1, 0, 0)).unwrap(), None);
        assert_eq!(newer_than(&json!({ "assets": [] }), Version(0, 18, 0)), Err(Failure::NoSetup));
        assert!(current() >= Version(0, 18, 0));
    }

    #[test]
    fn the_file_must_match_size_and_fingerprint() {
        let data = b"MZ pretend setup";
        let r = release::pick(&answer("0.19.0", data)).unwrap();
        assert_eq!(matches(&data[..], &r), Ok(true));
        assert_eq!(matches(&b"MZ pretend setuP"[..], &r), Ok(false));
        assert_eq!(matches(&b"MZ pretend setup!"[..], &r), Ok(false));
        assert_eq!(matches(&data[..4], &r), Ok(false));
    }

    #[test]
    fn failures_round_trip() {
        for f in [Failure::Offline, Failure::NoSetup, Failure::Mismatch, Failure::Disk, Failure::Install] {
            assert_eq!(Failure::from_code(f.code()), f);
            assert!(f.text().ends_with("installed.") || f.text().ends_with('.'));
        }
    }
}
