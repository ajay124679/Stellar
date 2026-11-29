//! Knowing when a newer Stellar is out, and installing it.
//!
//! When the panel starts, Stellar asks GitHub for the latest release of
//! this repository (at most every six hours; `check-updates = false` in
//! `config.toml` turns it off). Nothing is sent but that one request. The
//! answer is kept in `state/update.json`, with the version the user chose to
//! hear about later.
//!
//! Installing (Windows only) downloads that release's setup program and its
//! `SHA256SUMS.txt` from GitHub, checks the program against the sum, and
//! starts it. The installer closes Stellar itself before replacing files.
//! The installer isn't code-signed, so the sum guards against a broken or
//! swapped download, not against a compromised release.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use stellar_loader::{Config, Paths};

const LATEST: &str = "https://api.github.com/repos/ajay124679/Stellar/releases/latest";
const RELEASES: &str = "https://github.com/ajay124679/Stellar/releases/";
const DOWNLOADS: &str = "https://github.com/ajay124679/Stellar/releases/download/";
const RECHECK: Duration = Duration::from_secs(6 * 60 * 60);
const MAX_SETUP: u64 = 256 * 1024 * 1024;

/// The newest published release.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Release {
    pub version: String,
    /// The release page.
    pub url: String,
    pub published: Option<String>,
    /// The release notes' highlights, as plain text.
    pub notes: Vec<String>,
    /// `Stellar-Setup-<version>.exe` and `SHA256SUMS.txt`, when attached.
    pub setup: Option<String>,
    pub sums: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Saved {
    checked_at: Option<u64>,
    latest: Option<Release>,
    /// The version the user said "later" to.
    dismissed: Option<String>,
}

/// What the panel shows.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    pub current: String,
    pub enabled: bool,
    pub checking: bool,
    pub checked_at: Option<u64>,
    pub latest: Option<Release>,
    /// `latest` is newer than this build.
    pub available: bool,
    /// The user chose "later" for `latest`.
    pub dismissed: bool,
    pub error: Option<String>,
    /// Stellar can download and start the installer itself (Windows).
    pub installable: bool,
    pub installing: Option<&'static str>,
}

/// Where release information comes from.
#[derive(Debug, Clone)]
enum Feed {
    GitHub,
    /// `STELLAR_UPDATE_FEED`: a file holding GitHub's JSON, for tests.
    File(PathBuf),
    /// `STELLAR_NO_UPDATE_CHECK` is set.
    Off,
}

#[derive(Debug)]
struct Inner {
    saved: Saved,
    file: PathBuf,
    config: PathBuf,
    dir: PathBuf,
    feed: Feed,
    checking: bool,
    error: Option<String>,
    installing: Option<&'static str>,
}

#[derive(Debug, Clone)]
pub struct Updater(Arc<Mutex<Inner>>);

impl Updater {
    pub fn new(paths: &Paths) -> Self {
        let file = paths.state().join("update.json");
        let saved = std::fs::read_to_string(&file)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        let feed = if std::env::var_os("STELLAR_NO_UPDATE_CHECK").is_some() {
            Feed::Off
        } else if let Some(f) = std::env::var_os("STELLAR_UPDATE_FEED") {
            Feed::File(f.into())
        } else {
            Feed::GitHub
        };
        Self(Arc::new(Mutex::new(Inner {
            saved,
            file,
            config: paths.config_file(),
            dir: paths.state().join("updates"),
            feed,
            checking: false,
            error: None,
            installing: None,
        })))
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn enabled(inner: &Inner) -> bool {
        !matches!(inner.feed, Feed::Off)
            && Config::load(&inner.config).is_ok_and(|c| c.check_updates)
    }

    pub fn view(&self) -> View {
        let inner = self.lock();
        let current = env!("CARGO_PKG_VERSION");
        let latest = inner.saved.latest.clone();
        let available = latest.as_ref().is_some_and(|r| newer(&r.version, current));
        View {
            current: current.into(),
            enabled: Self::enabled(&inner),
            checking: inner.checking,
            checked_at: inner.saved.checked_at,
            dismissed: available
                && inner.saved.dismissed.as_deref() == latest.as_ref().map(|r| r.version.as_str()),
            available,
            installable: cfg!(windows)
                && latest
                    .as_ref()
                    .is_some_and(|r| r.setup.is_some() && r.sums.is_some()),
            latest,
            error: inner.error.clone(),
            installing: inner.installing,
        }
    }

    /// Ask for the latest release. Without `force`, only when checks are on
    /// and the last answer is more than six hours old.
    pub async fn check(&self, force: bool) -> View {
        let feed = {
            let mut inner = self.lock();
            let fresh = inner
                .saved
                .checked_at
                .is_some_and(|t| now().saturating_sub(t) < RECHECK.as_secs());
            if inner.checking
                || matches!(inner.feed, Feed::Off)
                || (!force && (fresh || !Self::enabled(&inner)))
            {
                drop(inner);
                return self.view();
            }
            inner.checking = true;
            inner.feed.clone()
        };
        let result = tokio::task::spawn_blocking(move || fetch(&feed))
            .await
            .unwrap_or_else(|_| Err("the check failed".into()));
        {
            let mut inner = self.lock();
            inner.checking = false;
            match result {
                Ok(release) => {
                    inner.error = None;
                    inner.saved.checked_at = Some(now());
                    inner.saved.latest = Some(release);
                    save(&inner);
                }
                Err(e) => {
                    tracing::debug!(%e, "update check failed");
                    inner.error = Some(e);
                }
            }
        }
        self.view()
    }

    /// Hear about the current latest version again only when a newer one is out.
    pub fn dismiss(&self) -> View {
        {
            let mut inner = self.lock();
            inner.saved.dismissed = inner.saved.latest.as_ref().map(|r| r.version.clone());
            save(&inner);
        }
        self.view()
    }

    pub fn set_enabled(&self, on: bool) -> Result<View, String> {
        {
            let inner = self.lock();
            let mut cfg = Config::load(&inner.config).map_err(|e| e.to_string())?;
            cfg.check_updates = on;
            cfg.save(&inner.config).map_err(|e| e.to_string())?;
        }
        Ok(self.view())
    }

    /// Download, verify and start the installer for the latest release.
    pub async fn install(&self) -> Result<(), String> {
        if !cfg!(windows) {
            return Err("Stellar can install updates itself only on Windows".into());
        }
        let (release, dir) = {
            let mut inner = self.lock();
            if inner.installing.is_some() {
                return Err("the update is already being installed".into());
            }
            let release = inner
                .saved
                .latest
                .clone()
                .filter(|r| newer(&r.version, env!("CARGO_PKG_VERSION")))
                .ok_or("there's no newer version to install")?;
            inner.installing = Some("downloading");
            (release, inner.dir.clone())
        };
        let this = self.clone();
        let step = move |s: &'static str| this.lock().installing = Some(s);
        let result =
            tokio::task::spawn_blocking(move || download_and_start(&release, &dir, step)).await;
        let result = result.unwrap_or_else(|_| Err("the update failed".into()));
        if result.is_err() {
            self.lock().installing = None;
        } else {
            self.lock().installing = Some("started");
        }
        result
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn save(inner: &Inner) {
    if let Some(parent) = inner.file.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(text) = serde_json::to_string_pretty(&inner.saved) {
        let _ = std::fs::write(&inner.file, text);
    }
}

/// `latest` is a newer release than `current` (pre-releases never count).
pub fn newer(latest: &str, current: &str) -> bool {
    match (
        semver::Version::parse(latest),
        semver::Version::parse(current),
    ) {
        (Ok(l), Ok(c)) => l.pre.is_empty() && l > c,
        _ => false,
    }
}

fn fetch(feed: &Feed) -> Result<Release, String> {
    let text = match feed {
        Feed::Off => return Err("update checks are off".into()),
        Feed::File(path) => std::fs::read_to_string(path).map_err(|e| e.to_string())?,
        Feed::GitHub => {
            let (status, body) =
                stellar_runtime::https_get(LATEST, &[("Accept", "application/vnd.github+json")])?;
            match status {
                200 => body,
                404 => return Err("no release has been published yet".into()),
                403 | 429 => return Err("GitHub is limiting requests; try again later".into()),
                s => return Err(format!("GitHub answered {s}")),
            }
        }
    };
    parse_release(&serde_json::from_str(&text).map_err(|_| "GitHub's answer wasn't JSON")?)
}

/// Read GitHub's "latest release" answer. Only links into this repository's
/// releases are accepted.
pub fn parse_release(v: &Value) -> Result<Release, String> {
    let tag = v["tag_name"].as_str().ok_or("the release has no tag")?;
    let version = tag.trim_start_matches(['v', 'V']).to_owned();
    semver::Version::parse(&version).map_err(|_| format!("`{tag}` isn't a version"))?;
    let url = v["html_url"]
        .as_str()
        .filter(|u| u.starts_with(RELEASES))
        .ok_or("the release page isn't on this repository")?
        .to_owned();
    let asset = |name: &str| {
        v["assets"].as_array().and_then(|assets| {
            assets
                .iter()
                .find(|a| a["name"].as_str() == Some(name))
                .and_then(|a| a["browser_download_url"].as_str())
                .filter(|u| u.starts_with(DOWNLOADS))
                .map(str::to_owned)
        })
    };
    Ok(Release {
        setup: asset(&format!("Stellar-Setup-{version}.exe")),
        sums: asset("SHA256SUMS.txt"),
        notes: highlights(v["body"].as_str().unwrap_or_default()),
        published: v["published_at"].as_str().map(str::to_owned),
        version,
        url,
    })
}

/// The bullet points under "What's in …" (or the first ones anywhere), as
/// plain text: Markdown emphasis, code, keys and links reduced to words.
fn highlights(body: &str) -> Vec<String> {
    let lines: Vec<&str> = body.lines().collect();
    let start = lines
        .iter()
        .position(|l| l.trim_start().starts_with('#') && l.to_lowercase().contains("what's in"))
        .map_or(0, |i| i + 1);
    let mut out = Vec::new();
    for line in &lines[start..] {
        let t = line.trim();
        if start > 0 && t.starts_with('#') {
            break;
        }
        if let Some(item) = t.strip_prefix("- ").or_else(|| t.strip_prefix("* ")) {
            let text = plain(item);
            if !text.is_empty() {
                out.push(text);
            }
            if out.len() == 5 {
                break;
            }
        }
    }
    out
}

fn plain(md: &str) -> String {
    let mut s = String::new();
    let mut rest = md;
    // [text](url) → text
    while let Some(open) = rest.find('[') {
        let Some(close) = rest[open..].find("](").map(|i| open + i) else {
            break;
        };
        let Some(end) = rest[close..].find(')').map(|i| close + i) else {
            break;
        };
        s.push_str(&rest[..open]);
        s.push_str(&rest[open + 1..close]);
        rest = &rest[end + 1..];
    }
    s.push_str(rest);
    let s = s
        .replace("**", "")
        .replace("<kbd>", "")
        .replace("</kbd>", "")
        .replace('`', "");
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.chars().count() > 220 {
        let cut: String = s.chars().take(219).collect();
        format!("{}…", cut.trim_end())
    } else {
        s
    }
}

fn download_and_start(
    release: &Release,
    dir: &Path,
    step: impl Fn(&'static str),
) -> Result<(), String> {
    let (Some(setup), Some(sums)) = (&release.setup, &release.sums) else {
        return Err("this release has no installer attached".into());
    };
    std::fs::create_dir_all(dir).map_err(|e| format!("could not prepare the download: {e}"))?;
    let name = format!("Stellar-Setup-{}.exe", release.version);
    let sums_file = dir.join("SHA256SUMS.txt");
    stellar_runtime::download(sums, &sums_file, 64 * 1024)?;
    let expected = std::fs::read_to_string(&sums_file)
        .ok()
        .and_then(|t| sum_for(&t, &name))
        .ok_or("the release's checksums don't list the installer")?;
    let part = dir.join(format!("{name}.part"));
    let _ = std::fs::remove_file(&part);
    stellar_runtime::download(setup, &part, MAX_SETUP)?;
    step("verifying");
    let actual = sha256(&part)?;
    if !actual.eq_ignore_ascii_case(&expected) {
        let _ = std::fs::remove_file(&part);
        return Err("the downloaded installer doesn't match the release's checksum".into());
    }
    let exe = dir.join(&name);
    let _ = std::fs::remove_file(&exe);
    std::fs::rename(&part, &exe).map_err(|e| e.to_string())?;
    step("starting");
    std::process::Command::new(&exe)
        .spawn()
        .map(drop)
        .map_err(|e| format!("could not start the installer: {e}"))
}

/// The hash `SHA256SUMS.txt` lists for `name` ("<hex>  <name>" per line).
pub fn sum_for(sums: &str, name: &str) -> Option<String> {
    sums.lines().find_map(|l| {
        let mut parts = l.split_whitespace();
        let (hash, file) = (parts.next()?, parts.next()?);
        (file.trim_start_matches('*') == name
            && hash.len() == 64
            && hash.chars().all(|c| c.is_ascii_hexdigit()))
        .then(|| hash.to_ascii_lowercase())
    })
}

/// SHA-256 of a file, by the system's own tool (`certutil` on Windows).
fn sha256(path: &Path) -> Result<String, String> {
    let mut cmd = if cfg!(windows) {
        let mut c = std::process::Command::new("certutil");
        c.arg("-hashfile").arg(path).arg("SHA256");
        c
    } else {
        let mut c = std::process::Command::new("sha256sum");
        c.arg(path);
        c
    };
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let out = cmd
        .output()
        .map_err(|e| format!("could not check the download: {e}"))?;
    let text = String::from_utf8_lossy(&out.stdout);
    // certutil: a header line, then the hash (older Windows spaces it out);
    // sha256sum: "<hash>  <file>".
    text.lines()
        .map(|l| l.replace(' ', ""))
        .find(|l| l.len() >= 64 && l[..64].chars().all(|c| c.is_ascii_hexdigit()))
        .map(|l| l[..64].to_ascii_lowercase())
        .ok_or_else(|| "could not check the download".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn github(tag: &str) -> Value {
        json!({
            "tag_name": tag,
            "html_url": format!("https://github.com/ajay124679/Stellar/releases/tag/{tag}"),
            "published_at": "2026-12-01T10:00:00Z",
            "body": "## Install on Windows\n\n1. Download it\n- not a highlight\n\n## What's in 0.5.0\n\n- **Shiny:** a [guide](https://x) and <kbd>Ctrl</kbd>+<kbd>K</kbd>\n- `stellar.net` works\n\nSee the changelog.\n## Other\n- nope\n",
            "assets": [
                { "name": "Stellar-Setup-0.5.0.exe", "browser_download_url": "https://github.com/ajay124679/Stellar/releases/download/v0.5.0/Stellar-Setup-0.5.0.exe" },
                { "name": "SHA256SUMS.txt", "browser_download_url": "https://github.com/ajay124679/Stellar/releases/download/v0.5.0/SHA256SUMS.txt" },
                { "name": "Stellar-0.5.0-windows-x64.zip", "browser_download_url": "https://evil.example/zip" }
            ]
        })
    }

    #[test]
    fn reads_githubs_latest_release() {
        let r = parse_release(&github("v0.5.0")).unwrap();
        assert_eq!(r.version, "0.5.0");
        assert_eq!(
            r.notes,
            vec![
                "Shiny: a guide and Ctrl+K".to_owned(),
                "stellar.net works".to_owned()
            ]
        );
        assert!(r.setup.unwrap().ends_with("/Stellar-Setup-0.5.0.exe"));
        assert!(r.sums.unwrap().ends_with("/SHA256SUMS.txt"));
        assert_eq!(parse_release(&github("V0.5.0")).unwrap().version, "0.5.0");
    }

    #[test]
    fn refuses_links_outside_this_repository() {
        let mut v = github("v0.5.0");
        v["html_url"] = json!("https://evil.example/release");
        assert!(parse_release(&v).is_err());
        let mut v = github("v0.5.0");
        v["assets"][0]["browser_download_url"] = json!("https://evil.example/setup.exe");
        assert_eq!(parse_release(&v).unwrap().setup, None);
        assert!(parse_release(&github("nightly")).is_err());
    }

    #[test]
    fn only_newer_final_releases_count() {
        assert!(newer("0.5.0", "0.4.0"));
        assert!(newer("1.0.0", "0.9.9"));
        assert!(!newer("0.4.0", "0.4.0"));
        assert!(!newer("0.3.9", "0.4.0"));
        assert!(!newer("0.5.0-rc.1", "0.4.0"));
        assert!(!newer("garbage", "0.4.0"));
    }

    #[test]
    fn finds_the_installers_checksum() {
        let h = "a".repeat(64);
        let sums = format!(
            "{}  Stellar-0.5.0-windows-x64.zip\n{h}  Stellar-Setup-0.5.0.exe\n",
            "b".repeat(64)
        );
        assert_eq!(sum_for(&sums, "Stellar-Setup-0.5.0.exe"), Some(h));
        assert_eq!(sum_for(&sums, "Stellar-Setup-0.6.0.exe"), None);
        assert_eq!(
            sum_for("zz  Stellar-Setup-0.5.0.exe", "Stellar-Setup-0.5.0.exe"),
            None
        );
    }

    #[cfg(unix)]
    #[test]
    fn hashes_files_with_the_system_tool() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("x");
        std::fs::write(&f, "abc").unwrap();
        assert_eq!(
            sha256(&f).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[tokio::test]
    async fn checks_dismisses_and_remembers() {
        let home = tempfile::tempdir().unwrap();
        let paths = Paths::new(home.path());
        paths.ensure().unwrap();
        let feed = home.path().join("latest.json");
        std::fs::write(&feed, github("v99.0.0").to_string()).unwrap();
        let u = Updater::new(&paths);
        u.lock().feed = Feed::File(feed.clone());

        let v = u.check(false).await;
        assert!(
            v.available && !v.dismissed && v.checked_at.is_some(),
            "{v:?}"
        );
        assert_eq!(v.latest.unwrap().version, "99.0.0");

        // Fresh answer: no second request unless forced.
        std::fs::write(&feed, "not json").unwrap();
        assert!(u.check(false).await.error.is_none());
        assert!(u.check(true).await.error.is_some());

        assert!(u.dismiss().dismissed);
        let again = Updater::new(&paths);
        assert!(again.view().dismissed, "remembered across runs");

        assert!(!u.set_enabled(false).unwrap().enabled);
        assert!(
            std::fs::read_to_string(paths.config_file())
                .unwrap()
                .contains("check-updates = false")
        );
        assert!(u.set_enabled(true).unwrap().enabled);
    }
}
