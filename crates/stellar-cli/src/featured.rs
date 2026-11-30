//! Featured themes Stellar can fetch for you: `stellar get <name>` and the
//! Library's **Get** button.
//!
//! These are Millennium themes whose authors publish them on GitHub but don't
//! license them for redistribution, so Stellar never ships them. Instead it
//! downloads the author's own latest release, on your computer, straight from
//! the author's GitHub — the same thing as clicking the release's zip
//! yourself and unpacking it into the themes folder.
//!
//! Only release files of the theme's own repository are accepted. The archive
//! is unpacked by the system's own tool (`tar` on Windows, `unzip` elsewhere)
//! into a staging folder, checked to stay inside it, and only then moved into
//! `themes/`. A copy already there is kept in `backups/` first.

use std::path::{Path, PathBuf};

use serde_json::Value;
use stellar_loader::Paths;

/// A theme Stellar knows where to get.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Featured {
    /// What you type: `stellar get aika`.
    pub name: &'static str,
    pub title: &'static str,
    pub author: &'static str,
    /// `owner/repo` on GitHub.
    pub repo: &'static str,
    /// Its folder in `themes/`.
    pub folder: &'static str,
    /// Its Stellar id once installed (from its `skin.json` name).
    pub id: &'static str,
    pub blurb: &'static str,
}

pub const AIKA: Featured = Featured {
    name: "aika",
    title: "Aika",
    author: "hatewxb",
    repo: "hatewxb/Aika",
    folder: "Aika",
    id: "aika",
    blurb: "A warm dark theme with a Fluent structure, soft spots of light and its own style for the library, store, community and chat.",
};

pub const FEATURED: [Featured; 1] = [AIKA];

/// Largest release file accepted.
const MAX_ARCHIVE: u64 = 128 * 1024 * 1024;

pub fn find(name: &str) -> Option<Featured> {
    FEATURED
        .into_iter()
        .find(|f| f.name.eq_ignore_ascii_case(name) || f.folder.eq_ignore_ascii_case(name))
}

/// The installed version, if any (from its `skin.json`).
pub fn installed(paths: &Paths, f: &Featured) -> Option<String> {
    let text = std::fs::read_to_string(paths.themes().join(f.folder).join("skin.json")).ok()?;
    let v: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    Some(v["version"].as_str().unwrap_or("?").to_owned())
}

/// Where a release lives: the release's version and its zip.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    pub zip: String,
}

/// Read GitHub's "latest release" answer for `f`. Only a `.zip` attached to
/// that repository's own release is accepted; without one, the release's
/// source archive.
pub fn parse_release(f: &Featured, v: &Value) -> Result<Release, String> {
    let tag = v["tag_name"].as_str().ok_or("the release has no tag")?;
    let version = tag.trim_start_matches(['v', 'V']).to_owned();
    let downloads = format!("https://github.com/{}/releases/download/", f.repo);
    let asset = v["assets"].as_array().and_then(|assets| {
        assets
            .iter()
            .filter(|a| {
                a["name"]
                    .as_str()
                    .is_some_and(|n| n.to_ascii_lowercase().ends_with(".zip"))
            })
            .filter_map(|a| a["browser_download_url"].as_str())
            .find(|u| u.starts_with(&downloads))
            .map(str::to_owned)
    });
    let source = format!("https://api.github.com/repos/{}/zipball/", f.repo);
    let zip = asset
        .or_else(|| {
            v["zipball_url"]
                .as_str()
                .filter(|u| u.starts_with(&source))
                .map(str::to_owned)
        })
        .ok_or("the release has no zip to download")?;
    Ok(Release { version, zip })
}

/// What `get` did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Got {
    pub version: String,
    pub dir: PathBuf,
    /// Where the copy it replaced went.
    pub backup: Option<PathBuf>,
}

/// Download `f`'s latest release from GitHub and install it.
pub fn get(paths: &Paths, f: &Featured) -> Result<Got, String> {
    let api = format!("https://api.github.com/repos/{}/releases/latest", f.repo);
    let (status, body) =
        stellar_runtime::https_get(&api, &[("Accept", "application/vnd.github+json")])?;
    match status {
        200 => {}
        404 => return Err(format!("{} has no published release yet", f.title)),
        403 | 429 => return Err("GitHub is limiting requests; try again in a while".into()),
        s => return Err(format!("GitHub answered {s}")),
    }
    let v: Value = serde_json::from_str(&body).map_err(|_| "GitHub's answer wasn't JSON")?;
    let release = parse_release(f, &v)?;
    let work = paths.state().join("downloads");
    std::fs::create_dir_all(&work).map_err(|e| format!("could not prepare the download: {e}"))?;
    let zip = work.join(format!("{}.zip", f.folder));
    let _ = std::fs::remove_file(&zip);
    stellar_runtime::download(&release.zip, &zip, MAX_ARCHIVE)?;
    let got = install_zip(paths, f, &zip, &release.version);
    let _ = std::fs::remove_file(&zip);
    got
}

/// Unpack `zip` and put the theme in `themes/<folder>`.
pub fn install_zip(paths: &Paths, f: &Featured, zip: &Path, version: &str) -> Result<Got, String> {
    install_zip_as(paths, f.folder, f.title, zip, version)
}

/// Unpack `zip` (a theme, its `skin.json` at the top or one folder down)
/// into `themes/<folder>`, keeping any copy already there in `backups/`.
pub fn install_zip_as(
    paths: &Paths,
    folder: &str,
    title: &str,
    zip: &Path,
    version: &str,
) -> Result<Got, String> {
    // A new folder gets a plain name; one already in themes/ (updating a
    // theme you named "Aika Theme") is fine as it is.
    let existing = plain_component(folder) && paths.themes().join(folder).is_dir();
    if !safe_folder(folder) && !existing {
        return Err(format!("`{folder}` isn't a usable folder name"));
    }
    let staging = paths
        .state()
        .join("downloads")
        .join(format!("{folder}.unpacked"));
    let _ = std::fs::remove_dir_all(&staging);
    std::fs::create_dir_all(&staging).map_err(|e| e.to_string())?;
    let result = (|| {
        unpack(zip, &staging)?;
        let staging_real = staging.canonicalize().map_err(|e| e.to_string())?;
        check_inside(&staging_real)?;
        let root = theme_root(&staging_real)
            .ok_or_else(|| format!("the download has no skin.json: it isn't a {title} theme"))?;
        let target = paths.themes().join(folder);
        std::fs::create_dir_all(paths.themes()).map_err(|e| e.to_string())?;
        let backup = if target.exists() {
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let b = paths
                .home
                .join("backups")
                .join("themes")
                .join(format!("{folder}-{stamp}"));
            std::fs::create_dir_all(b.parent().unwrap_or(&paths.home))
                .map_err(|e| e.to_string())?;
            std::fs::rename(&target, &b)
                .map_err(|e| format!("could not set the old {title} aside: {e}"))?;
            Some(b)
        } else {
            None
        };
        if let Err(e) = std::fs::rename(&root, &target) {
            // Put the old copy back rather than leave nothing.
            if let Some(b) = &backup {
                let _ = std::fs::rename(b, &target);
            }
            return Err(format!("could not install {title}: {e}"));
        }
        Ok(Got {
            version: version.to_owned(),
            dir: target,
            backup,
        })
    })();
    let _ = std::fs::remove_dir_all(&staging);
    result
}

/// A folder name that stays one plain folder inside `themes/`.
pub fn safe_folder(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 100
        && !name.starts_with('.')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// One path component, never a way out of its folder: no separators, no
/// drive letters, not `.` or `..`, nothing hidden or invisible.
fn plain_component(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 255
        && !name.starts_with('.')
        && !name
            .chars()
            .any(|c| matches!(c, '/' | '\\' | ':') || c.is_control())
}

/// Unpack with the system's own tool: Windows' `tar` (bsdtar) reads zips;
/// elsewhere `unzip`, or `bsdtar` if that's what there is.
fn unpack(zip: &Path, into: &Path) -> Result<(), String> {
    let mut tries: Vec<std::process::Command> = Vec::new();
    if cfg!(windows) {
        // Windows' own tar, by absolute path, so one planted earlier on PATH
        // isn't picked up.
        let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
        let mut c = std::process::Command::new(Path::new(&root).join("System32").join("tar.exe"));
        c.arg("-xf").arg(zip).arg("-C").arg(into);
        tries.push(c);
    } else {
        let mut c = std::process::Command::new("unzip");
        c.args(["-q", "-o"]).arg(zip).arg("-d").arg(into);
        tries.push(c);
        let mut c = std::process::Command::new("bsdtar");
        c.arg("-xf").arg(zip).arg("-C").arg(into);
        tries.push(c);
    }
    let mut last = String::from("no tool to unpack zip files was found");
    for mut c in tries {
        c.stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        match c.status() {
            Ok(s) if s.success() => return Ok(()),
            Ok(s) => last = format!("unpacking failed ({s})"),
            Err(_) => {}
        }
    }
    Err(last)
}

/// Every unpacked entry is a plain file or folder inside `root`.
fn check_inside(root: &Path) -> Result<(), String> {
    let mut stack = vec![root.to_path_buf()];
    let mut n = 0usize;
    while let Some(dir) = stack.pop() {
        for e in std::fs::read_dir(&dir)
            .map_err(|e| e.to_string())?
            .flatten()
        {
            n += 1;
            if n > 20_000 {
                return Err("the download has too many files".into());
            }
            let kind = e.file_type().map_err(|e| e.to_string())?;
            if kind.is_symlink() {
                return Err("the download contains links, which themes never need".into());
            }
            let real = e.path().canonicalize().map_err(|e| e.to_string())?;
            if !real.starts_with(root) {
                return Err("the download tried to write outside its folder".into());
            }
            if kind.is_dir() {
                stack.push(real);
            }
        }
    }
    Ok(())
}

/// The folder holding `skin.json`: the archive's top, or one level down
/// (release zips and GitHub's source archives wrap the theme in a folder).
fn theme_root(dir: &Path) -> Option<PathBuf> {
    if dir.join("skin.json").is_file() {
        return Some(dir.to_path_buf());
    }
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .find(|p| p.is_dir() && p.join("skin.json").is_file())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn takes_the_release_zip_from_the_authors_repository_only() {
        let r = parse_release(
            &AIKA,
            &json!({
                "tag_name": "v0.1.8",
                "zipball_url": "https://api.github.com/repos/hatewxb/Aika/zipball/v0.1.8",
                "assets": [
                    {"name": "notes.txt", "browser_download_url": "https://github.com/hatewxb/Aika/releases/download/v0.1.8/notes.txt"},
                    {"name": "Aika-evil.zip", "browser_download_url": "https://example.com/Aika.zip"},
                    {"name": "Aika-0.1.8.zip", "browser_download_url": "https://github.com/hatewxb/Aika/releases/download/v0.1.8/Aika-0.1.8.zip"}
                ]
            }),
        )
        .unwrap();
        assert_eq!(r.version, "0.1.8");
        assert_eq!(
            r.zip,
            "https://github.com/hatewxb/Aika/releases/download/v0.1.8/Aika-0.1.8.zip"
        );
        // No zip attached: the release's source archive, from the same repository.
        let r = parse_release(
            &AIKA,
            &json!({"tag_name": "0.2.0", "assets": [], "zipball_url": "https://api.github.com/repos/hatewxb/Aika/zipball/0.2.0"}),
        )
        .unwrap();
        assert!(r.zip.ends_with("/zipball/0.2.0"));
        assert!(
            parse_release(
                &AIKA,
                &json!({"tag_name": "1", "assets": [], "zipball_url": "https://api.github.com/repos/someone/else/zipball/1"})
            )
            .is_err()
        );
    }

    #[test]
    fn only_plain_folder_names_are_used() {
        assert!(plain_component("Aika Theme") && plain_component("Ünïcode"));
        for bad in ["", ".", "..", ".hidden", "a/b", "a\\b", "C:", "x\u{0}"] {
            assert!(!plain_component(bad), "{bad:?}");
        }
    }

    /// Zip `name` (a folder or file in `dir`) into `out` with whatever this
    /// machine has: `zip`, or on Windows its own `tar -a`, which writes zips.
    /// False if neither is there.
    pub(crate) fn make_zip(dir: &Path, name: &str, out: &Path) -> bool {
        let zip = std::process::Command::new("zip")
            .current_dir(dir)
            .args(["-qr"])
            .arg(out)
            .arg(name)
            .status();
        if zip.is_ok_and(|s| s.success()) {
            return true;
        }
        if !cfg!(windows) {
            return false;
        }
        let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
        std::process::Command::new(Path::new(&root).join("System32").join("tar.exe"))
            .current_dir(dir)
            .args(["-a", "-c", "-f"])
            .arg(out)
            .arg(name)
            .status()
            .is_ok_and(|s| s.success())
    }

    /// Whether this machine can unpack zips the way Stellar does.
    pub(crate) fn can_unpack() -> bool {
        cfg!(windows)
            || std::process::Command::new("unzip")
                .arg("-v")
                .output()
                .is_ok()
            || std::process::Command::new("bsdtar")
                .arg("--version")
                .output()
                .is_ok()
    }

    #[test]
    fn installs_from_a_zip_and_keeps_the_old_copy() {
        if !can_unpack() {
            return; // nothing to unpack zips with on this machine
        }
        let home = tempfile::tempdir().unwrap();
        let paths = Paths::new(home.path());
        paths.ensure().unwrap();
        // A release zip wraps the theme in a folder, as Aika's does.
        let src = tempfile::tempdir().unwrap();
        let theme = src.path().join("Aika");
        std::fs::create_dir_all(theme.join("js")).unwrap();
        std::fs::write(
            theme.join("skin.json"),
            r#"{"name": "Aika", "version": "0.1.8"}"#,
        )
        .unwrap();
        std::fs::write(theme.join("main.css"), "html{}").unwrap();
        std::fs::write(theme.join("js/a.js"), "1").unwrap();
        let zip = src.path().join("Aika-0.1.8.zip");
        if !make_zip(src.path(), "Aika", &zip) {
            // Windows always has its own tar: there, this must not be skipped.
            if cfg!(windows) {
                panic!("Windows' tar couldn't make a zip");
            }
            return; // no zip tool to build the fixture
        }
        // An older copy is there already.
        std::fs::create_dir_all(paths.themes().join("Aika")).unwrap();
        std::fs::write(
            paths.themes().join("Aika/skin.json"),
            r#"{"name": "Aika", "version": "0.1.0"}"#,
        )
        .unwrap();

        let got = install_zip(&paths, &AIKA, &zip, "0.1.8").unwrap();
        assert_eq!(installed(&paths, &AIKA).as_deref(), Some("0.1.8"));
        assert!(got.dir.join("js/a.js").is_file());
        let backup = got.backup.unwrap();
        assert!(backup.join("skin.json").is_file());
        assert!(!paths.state().join("downloads/Aika.unpacked").exists());

        // Not a theme: refused, and the installed one is left alone.
        let junk = src.path().join("junk.zip");
        std::fs::write(src.path().join("readme.txt"), "x").unwrap();
        assert!(make_zip(src.path(), "readme.txt", &junk));
        assert!(install_zip(&paths, &AIKA, &junk, "9").is_err());
        assert_eq!(installed(&paths, &AIKA).as_deref(), Some("0.1.8"));
    }
}
