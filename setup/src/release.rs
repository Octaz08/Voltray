//! What the setup takes from GitHub's answer about the latest release: which
//! file to download, its version, its size and its SHA-256. Plain Rust, tested
//! on any OS.

use serde_json::Value;
use std::fmt;

/// GitHub's API for the latest release. The only address asked before the
/// download; nothing is sent but the request itself.
pub const LATEST: &str = "https://api.github.com/repos/Octaz08/voltray/releases/latest";

/// Downloads must come from this repository's releases (GitHub then redirects
/// to its file servers).
const DOWNLOADS: &str = "https://github.com/octaz08/voltray/releases/download/";

/// No Voltray setup is anywhere near this big (it's about 1 MB).
pub const MAX_SIZE: u64 = 64 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(pub u32, pub u32, pub u32);

impl Version {
    /// "1.2.3", or "v1.2.3" as in a tag.
    pub fn parse(s: &str) -> Option<Version> {
        let s = s.trim();
        let s = s.strip_prefix(['v', 'V']).unwrap_or(s);
        let mut it = s.split('.');
        let v = Version(num(it.next()?)?, num(it.next()?)?, num(it.next()?)?);
        it.next().is_none().then_some(v)
    }
}

fn num(s: &str) -> Option<u32> {
    if s.is_empty() || s.len() > 6 || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

/// The setup of one version, as found in the latest release.
#[derive(Debug, Clone, PartialEq)]
pub struct Release {
    pub version: Version,
    pub name: String,
    pub url: String,
    pub size: u64,
    pub sha256: [u8; 32],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    /// The release has no `VoltraySetup-x.y.z.exe`.
    NoSetup,
    /// GitHub gave no fingerprint for it, or one we can't read: never run it then.
    NoFingerprint,
    /// Its address isn't this repository's, or it's far too big.
    Odd,
}

/// The version in a versioned setup's file name: `VoltraySetup-1.2.3.exe`.
/// This setup itself (`VoltraySetup.exe`) has none.
pub fn setup_version(name: &str) -> Option<Version> {
    let v = name.strip_prefix("VoltraySetup-")?.strip_suffix(".exe")?;
    if !v.starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    Version::parse(v)
}

/// "sha256:<64 hex digits>", as GitHub gives each release file's digest.
pub fn sha256_digest(s: &str) -> Option<[u8; 32]> {
    let hex = s.strip_prefix("sha256:")?;
    if hex.len() != 64 {
        return None;
    }
    let mut out = [0u8; 32];
    for (i, o) in out.iter_mut().enumerate() {
        *o = u8::from_str_radix(hex.get(i * 2..i * 2 + 2)?, 16).ok()?;
    }
    Some(out)
}

/// The newest versioned setup in GitHub's answer for the latest release.
pub fn pick(json: &Value) -> Result<Release, Problem> {
    let assets = json.get("assets").and_then(Value::as_array).ok_or(Problem::NoSetup)?;
    let (version, asset) = assets
        .iter()
        .filter_map(|a| Some((setup_version(a.get("name")?.as_str()?)?, a)))
        .max_by_key(|(v, _)| *v)
        .ok_or(Problem::NoSetup)?;
    let name = asset["name"].as_str().unwrap_or_default().to_string();
    let url = asset.get("browser_download_url").and_then(Value::as_str).ok_or(Problem::Odd)?;
    let ours = url.get(..DOWNLOADS.len()).is_some_and(|u| u.eq_ignore_ascii_case(DOWNLOADS));
    if !ours || !url.ends_with(&format!("/{name}")) {
        return Err(Problem::Odd);
    }
    let size = asset.get("size").and_then(Value::as_u64).unwrap_or(0);
    if size == 0 || size > MAX_SIZE {
        return Err(Problem::Odd);
    }
    let sha256 = asset.get("digest").and_then(Value::as_str).and_then(sha256_digest).ok_or(Problem::NoFingerprint)?;
    Ok(Release { version, name, url: url.to_string(), size, sha256 })
}

/// Nothing to do when this version, or a newer one, is installed already.
pub fn up_to_date(installed: Option<Version>, latest: Version) -> bool {
    installed.is_some_and(|v| v >= latest)
}

/// "0.6 of 1.0 MB". `words` is "{0} of {1} MB" in the setup's language.
pub fn progress_text(words: &str, got: u64, total: u64) -> String {
    let mb = |b: u64| b as f64 / 1_000_000.0;
    words.replace("{0}", &format!("{:.1}", mb(got.min(total)))).replace("{1}", &format!("{:.1}", mb(total)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const HASH: &str = "sha256:517a3d8db398358965a9b1f487e046c5176bb9c542233d032749042800b7dfd6";

    fn asset(name: &str) -> Value {
        json!({
            "name": name,
            "size": 1038902,
            "digest": HASH,
            "browser_download_url": format!("https://github.com/Octaz08/voltray/releases/download/v0.17.0/{name}"),
        })
    }

    #[test]
    fn versions() {
        assert_eq!(Version::parse("0.17.0"), Some(Version(0, 17, 0)));
        assert_eq!(Version::parse("v1.2.3"), Some(Version(1, 2, 3)));
        assert_eq!(Version::parse(" 0.16.2 "), Some(Version(0, 16, 2)));
        for bad in ["", "1.2", "1.2.3.4", "1.2.x", "1..3", "-1.2.3", "1.2.3-beta", "9999999.0.0"] {
            assert_eq!(Version::parse(bad), None, "{bad}");
        }
        assert!(Version(0, 17, 0) > Version(0, 16, 9));
        assert!(Version(1, 0, 0) > Version(0, 99, 99));
        assert_eq!(Version(0, 17, 0).to_string(), "0.17.0");
    }

    #[test]
    fn only_versioned_setups_count() {
        assert_eq!(setup_version("VoltraySetup-0.17.0.exe"), Some(Version(0, 17, 0)));
        for other in ["VoltraySetup.exe", "VoltraySetup-v0.17.0.exe", "voltray.exe", "VoltraySetup-0.17.0.zip", "SHA256SUMS.txt"] {
            assert_eq!(setup_version(other), None, "{other}");
        }
    }

    #[test]
    fn digests() {
        let d = sha256_digest(HASH).unwrap();
        assert_eq!(d[0], 0x51);
        assert_eq!(d[31], 0xd6);
        assert_eq!(sha256_digest("sha1:517a3d8db398358965a9b1f487e046c5176bb9c5"), None);
        assert_eq!(sha256_digest("sha256:517a"), None);
        assert_eq!(sha256_digest(&HASH.replace('5', "g")), None);
    }

    #[test]
    fn picks_the_versioned_setup_not_this_one() {
        // A release may also carry this setup under its old name, for old links.
        let j = json!({ "tag_name": "v0.17.0", "assets": [
            asset("VoltraySetup.exe"), asset("BatteryTraySetup.exe"), asset("VoltraySetup-0.17.0.exe"), asset("SHA256SUMS.txt"),
        ] });
        let r = pick(&j).unwrap();
        assert_eq!(r.version, Version(0, 17, 0));
        assert_eq!(r.name, "VoltraySetup-0.17.0.exe");
        assert_eq!(r.size, 1038902);
        assert!(r.url.ends_with("/v0.17.0/VoltraySetup-0.17.0.exe"));
        assert_eq!(r.sha256, sha256_digest(HASH).unwrap());
    }

    #[test]
    fn refuses_what_it_cannot_check() {
        assert_eq!(pick(&json!({ "assets": [asset("VoltraySetup.exe")] })), Err(Problem::NoSetup));
        assert_eq!(pick(&json!({ "message": "Not Found" })), Err(Problem::NoSetup));

        let mut a = asset("VoltraySetup-0.17.0.exe");
        a.as_object_mut().unwrap().remove("digest");
        assert_eq!(pick(&json!({ "assets": [a] })), Err(Problem::NoFingerprint));

        let mut a = asset("VoltraySetup-0.17.0.exe");
        a["browser_download_url"] = json!("https://example.com/VoltraySetup-0.17.0.exe");
        assert_eq!(pick(&json!({ "assets": [a] })), Err(Problem::Odd));

        let mut a = asset("VoltraySetup-0.17.0.exe");
        a["browser_download_url"] = json!("https://github.com/someone-else/voltray/releases/download/v1/VoltraySetup-0.17.0.exe");
        assert_eq!(pick(&json!({ "assets": [a] })), Err(Problem::Odd));

        let mut a = asset("VoltraySetup-0.17.0.exe");
        a["size"] = json!(MAX_SIZE + 1);
        assert_eq!(pick(&json!({ "assets": [a] })), Err(Problem::Odd));
    }

    #[test]
    fn up_to_date_only_with_this_version_or_newer() {
        let latest = Version(0, 17, 0);
        assert!(!up_to_date(None, latest));
        assert!(!up_to_date(Some(Version(0, 16, 2)), latest));
        assert!(up_to_date(Some(latest), latest));
        assert!(up_to_date(Some(Version(0, 18, 0)), latest));
    }

    #[test]
    fn progress() {
        assert_eq!(progress_text("{0} of {1} MB", 600_000, 1_038_902), "0.6 of 1.0 MB");
        assert_eq!(progress_text("{0} of {1} MB", 5_000_000, 1_000_000), "1.0 of 1.0 MB");
    }
}
