//! The Workshop: Millennium's theme catalogue, searchable in Stellar, with a
//! one-click install.
//!
//! The catalogue is Millennium's own: the themes listed in
//! [SteamClientHomebrew/ThemeDatabase](https://github.com/SteamClientHomebrew/ThemeDatabase)
//! (`metadata.json`, CC0), each described by its own `skin.json`. Stellar asks
//! steambrew.app's API for it first (one request, with download counts), and
//! if that can't be reached, reads the database and every theme's `skin.json`
//! from GitHub directly, which is what steambrew.app does itself. The result
//! is kept for six hours in `state/workshop/`.
//!
//! Installing downloads the theme's repository from its author's GitHub, as
//! Millennium does, through the same checked unpacking as `stellar get`.
//! Only themes in the catalogue can be installed this way, and preview
//! images are fetched only for catalogue entries, so the panel can't be used
//! to download anything else. Nothing here talks to Valve.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use stellar_loader::Paths;

const STEAMBREW: &str = "https://steambrew.app/api/v2";
const DATABASE: &str =
    "https://raw.githubusercontent.com/SteamClientHomebrew/ThemeDatabase/main/metadata.json";
const FRESH_FOR: Duration = Duration::from_secs(6 * 60 * 60);
/// Largest theme repository accepted (some carry screenshots).
const MAX_REPO: u64 = 256 * 1024 * 1024;
/// Largest preview image cached.
const MAX_IMAGE: u64 = 16 * 1024 * 1024;

/// One theme in the catalogue.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub owner: String,
    pub repo: String,
    pub name: String,
    pub author: String,
    pub description: String,
    pub version: Option<String>,
    pub tags: Vec<String>,
    pub header_image: Option<String>,
    pub splash_image: Option<String>,
    /// From steambrew.app, when it answered.
    pub downloads: Option<u64>,
    /// steambrew.app's id, for its theme page.
    pub steambrew_id: Option<String>,
    pub branch: Option<String>,
    pub commit: Option<String>,
    pub updated: Option<String>,
    /// Whether it has scripts (which wait for "Allow scripts").
    pub scripts: bool,
    /// How many options it has.
    pub options: usize,
    pub discord: Option<String>,
}

impl Entry {
    pub fn key(&self) -> String {
        format!("{}/{}", self.owner, self.repo)
    }
    pub fn source(&self) -> String {
        format!("https://github.com/{}/{}", self.owner, self.repo)
    }
}

/// The catalogue, as last fetched.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Catalogue {
    pub fetched_at: u64,
    /// "steambrew.app" or "github".
    pub source: String,
    pub themes: Vec<Entry>,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn dir(paths: &Paths) -> PathBuf {
    paths.state().join("workshop")
}

/// A GitHub owner or repository name, as GitHub allows them.
fn gh_name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 100
        && !s.starts_with('.')
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

fn https(s: Option<&str>) -> Option<String> {
    s.map(str::trim)
        .filter(|u| u.starts_with("https://") && u.len() < 2048)
        .map(str::to_owned)
}

fn text(v: &Value, max: usize) -> Option<String> {
    let s = v.as_str()?.trim();
    (!s.is_empty()).then(|| s.chars().take(max).collect())
}

/// Read a theme's `skin.json` into an entry.
pub fn entry_from_skin(owner: &str, repo: &str, skin: &Value) -> Option<Entry> {
    if !gh_name(owner) || !gh_name(repo) || !skin.is_object() {
        return None;
    }
    let tags = skin["tags"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|t| text(t, 32))
                .take(12)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let patches_js = skin["Patches"]
        .as_array()
        .is_some_and(|p| p.iter().any(|x| x["TargetJs"].is_string()));
    let options = skin["Conditions"].as_object().map(|o| o.len()).unwrap_or(0);
    let conditions_js = skin["Conditions"].as_object().is_some_and(|o| {
        o.values().any(|c| {
            c["values"]
                .as_object()
                .is_some_and(|v| v.values().any(|x| !x["TargetJs"].is_null()))
        })
    });
    Some(Entry {
        owner: owner.to_owned(),
        repo: repo.to_owned(),
        name: text(&skin["name"], 80).unwrap_or_else(|| repo.to_owned()),
        author: text(&skin["author"], 80).unwrap_or_else(|| owner.to_owned()),
        description: text(&skin["description"], 600).unwrap_or_default(),
        version: text(&skin["version"], 32),
        tags,
        header_image: https(skin["header_image"].as_str()),
        splash_image: https(skin["splash_image"].as_str()),
        downloads: None,
        steambrew_id: None,
        branch: None,
        commit: None,
        updated: None,
        scripts: patches_js || conditions_js,
        options,
        discord: skin["discord_support"]["inviteCodeExcludingLink"]
            .as_str()
            .filter(|c| gh_name(c))
            .map(|c| format!("https://discord.gg/{c}")),
    })
}

/// steambrew.app's `/api/v2` answer: an array of themes.
pub fn parse_steambrew(v: &Value) -> Vec<Entry> {
    let Some(list) = v.as_array() else {
        return Vec::new();
    };
    list.iter()
        .filter_map(|t| {
            let skin = &t["skin_data"];
            let owner = t["data"]["github"]["owner"]
                .as_str()
                .or_else(|| skin["github"]["owner"].as_str())?;
            let repo = t["data"]["github"]["repo"]
                .as_str()
                .or_else(|| skin["github"]["repo_name"].as_str())?;
            let mut e = entry_from_skin(owner, repo, skin)?;
            // The API's own fields win over the raw skin.json where present.
            if let Some(n) = text(&t["name"], 80) {
                e.name = n;
            }
            if let Some(d) = text(&t["description"], 600) {
                e.description = d;
            }
            if let Some(v) = text(&t["version"], 32).filter(|v| v != "none") {
                e.version = Some(v);
            }
            e.header_image = https(t["header_image"].as_str()).or(e.header_image);
            e.splash_image = https(t["splash_image"].as_str()).or(e.splash_image);
            e.downloads = t["data"]["download"].as_u64();
            e.steambrew_id = text(&t["data"]["id"], 64).filter(|i| gh_name(i));
            e.commit = text(&t["commit_data"]["oid"], 64)
                .filter(|c| c.chars().all(|c| c.is_ascii_hexdigit()));
            e.updated = text(&t["commit_data"]["committedDate"], 40);
            e.branch = t["download"]
                .as_str()
                .and_then(|u| u.split("/archive/refs/heads/").nth(1))
                .and_then(|b| b.strip_suffix(".zip"))
                .filter(|b| gh_name(b))
                .map(str::to_owned);
            Some(e)
        })
        .collect()
}

fn fetch_steambrew() -> Result<Vec<Entry>, String> {
    // `STELLAR_WORKSHOP_FEED`: a file holding steambrew.app's JSON, for tests.
    let (status, body) = match std::env::var_os("STELLAR_WORKSHOP_FEED") {
        Some(f) => (200, std::fs::read_to_string(f).map_err(|e| e.to_string())?),
        None => stellar_runtime::https_get(STEAMBREW, &[("Accept", "application/json")])?,
    };
    if status != 200 {
        return Err(format!("steambrew.app answered {status}"));
    }
    let v: Value = serde_json::from_str(&body).map_err(|_| "steambrew.app's answer wasn't JSON")?;
    let list = parse_steambrew(&v);
    if list.is_empty() {
        return Err("steambrew.app listed no themes".into());
    }
    Ok(list)
}

/// The database's `metadata.json`: `{"themes": [{"owner", "repo"}]}`.
pub fn parse_database(v: &Value) -> Vec<(String, String)> {
    v["themes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|t| {
            Some((
                t["owner"].as_str()?.to_owned(),
                t["repo"].as_str()?.to_owned(),
            ))
        })
        .filter(|(o, r)| gh_name(o) && gh_name(r))
        .take(500)
        .collect()
}

fn fetch_github() -> Result<Vec<Entry>, String> {
    let (status, body) = stellar_runtime::https_get(DATABASE, &[])?;
    if status != 200 {
        return Err(format!(
            "GitHub answered {status} for Millennium's theme list"
        ));
    }
    let v: Value =
        serde_json::from_str(&body).map_err(|_| "Millennium's theme list wasn't JSON")?;
    let repos = parse_database(&v);
    // Each theme's skin.json, a few at a time.
    let found: Vec<Option<Entry>> = std::thread::scope(|s| {
        repos
            .chunks(repos.len().div_ceil(8).max(1))
            .map(|chunk| {
                s.spawn(move || {
                    chunk
                        .iter()
                        .map(|(o, r)| {
                            let url =
                                format!("https://raw.githubusercontent.com/{o}/{r}/HEAD/skin.json");
                            let (status, body) = stellar_runtime::https_get(&url, &[]).ok()?;
                            if status != 200 {
                                return None;
                            }
                            let skin: Value =
                                serde_json::from_str(body.trim_start_matches('\u{feff}')).ok()?;
                            entry_from_skin(o, r, &skin)
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect::<Vec<_>>()
            .into_iter()
            .flat_map(|h| h.join().unwrap_or_default())
            .collect()
    });
    let list: Vec<Entry> = found.into_iter().flatten().collect();
    if list.is_empty() {
        return Err("couldn't read any theme from GitHub".into());
    }
    Ok(list)
}

fn load_cached(paths: &Paths) -> Option<Catalogue> {
    let text = std::fs::read_to_string(dir(paths).join("catalogue.json")).ok()?;
    serde_json::from_str(&text).ok()
}

/// The catalogue: the cached one while it's fresh (unless `refresh`), else
/// fetched again. A failed fetch falls back to the cache, however old.
pub fn catalogue(paths: &Paths, refresh: bool) -> Result<Catalogue, String> {
    let cached = load_cached(paths);
    if let Some(c) = &cached
        && !refresh
        && now().saturating_sub(c.fetched_at) < FRESH_FOR.as_secs()
        && !c.themes.is_empty()
    {
        return Ok(c.clone());
    }
    let fetched = fetch_steambrew()
        .map(|t| ("steambrew.app", t))
        .or_else(|e| {
            tracing::info!(%e, "steambrew.app unavailable; reading Millennium's theme list from GitHub");
            fetch_github().map(|t| ("github", t))
        });
    match fetched {
        Ok((source, mut themes)) => {
            themes.sort_by(|a, b| {
                b.downloads
                    .unwrap_or(0)
                    .cmp(&a.downloads.unwrap_or(0))
                    .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            });
            let c = Catalogue {
                fetched_at: now(),
                source: source.into(),
                themes,
            };
            let _ = std::fs::create_dir_all(dir(paths));
            if let Ok(text) = serde_json::to_string(&c) {
                let _ = std::fs::write(dir(paths).join("catalogue.json"), text);
            }
            Ok(c)
        }
        Err(e) => cached.ok_or(e),
    }
}

/// A theme already in `themes/`, matched to the catalogue by the GitHub
/// repository its `skin.json` names, or by what the Workshop recorded when
/// it installed it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Installed {
    pub folder: String,
    pub version: Option<String>,
    /// Its Stellar id, to switch it on.
    pub id: Option<String>,
    pub commit: Option<String>,
    /// The catalogue's version when the Workshop installed it (its own
    /// `skin.json` may spell the version differently).
    #[serde(skip)]
    pub listed: Option<String>,
}

/// What Stellar recorded about themes it installed from the Workshop.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Record {
    folder: String,
    commit: Option<String>,
    version: Option<String>,
    at: u64,
}

fn records(paths: &Paths) -> BTreeMap<String, Record> {
    std::fs::read_to_string(dir(paths).join("installed.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn save_records(paths: &Paths, r: &BTreeMap<String, Record>) {
    let _ = std::fs::create_dir_all(dir(paths));
    if let Ok(text) = serde_json::to_string_pretty(r) {
        let _ = std::fs::write(dir(paths).join("installed.json"), text);
    }
}

/// Installed Millennium themes by `owner/repo` (lowercase).
pub fn installed(paths: &Paths) -> BTreeMap<String, Installed> {
    let recs = records(paths);
    let mut out = BTreeMap::new();
    for e in std::fs::read_dir(paths.themes())
        .into_iter()
        .flatten()
        .flatten()
    {
        let folder = e.file_name().to_string_lossy().into_owned();
        let Ok(text) = std::fs::read_to_string(e.path().join("skin.json")) else {
            continue;
        };
        let Ok(skin) = serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')) else {
            continue;
        };
        // The repository its skin.json names, else the one the Workshop
        // installed into this folder.
        let named = match (
            skin["github"]["owner"].as_str(),
            skin["github"]["repo_name"].as_str(),
        ) {
            (Some(owner), Some(repo)) => Some(format!("{owner}/{repo}").to_lowercase()),
            _ => None,
        };
        let Some(key) = named.or_else(|| {
            recs.iter()
                .find(|(_, r)| r.folder == folder)
                .map(|(k, _)| k.clone())
        }) else {
            continue;
        };
        let rec = recs.get(&key).filter(|r| r.folder == folder);
        out.insert(
            key,
            Installed {
                id: skin["name"]
                    .as_str()
                    .and_then(stellar_loader::millennium::slug)
                    .or_else(|| stellar_loader::millennium::slug(&folder)),
                version: text_opt(&skin["version"]),
                folder,
                commit: rec.and_then(|r| r.commit.clone()),
                listed: rec.and_then(|r| r.version.clone()),
            },
        );
    }
    out
}

fn text_opt(v: &Value) -> Option<String> {
    text(v, 32)
}

/// Whether the catalogue has something newer than what's installed: a
/// different commit when both are known, else a newer version than the one
/// the Workshop installed, else than the one in the theme's `skin.json`.
pub fn has_update(e: &Entry, i: &Installed) -> bool {
    if let (Some(a), Some(b)) = (&e.commit, &i.commit) {
        return a != b;
    }
    match (&e.version, i.listed.as_ref().or(i.version.as_ref())) {
        (Some(new), Some(old)) => newer(new, old),
        _ => false,
    }
}

/// `new` is a later version than `old`. Versions are compared as numbers
/// when both look like versions ("v1.2", "1.2.0"); otherwise any difference
/// counts.
fn newer(new: &str, old: &str) -> bool {
    let norm = |v: &str| v.trim().trim_start_matches(['v', 'V']).to_owned();
    let parse = |v: &str| -> Option<Vec<u64>> {
        let core = v.split(['-', '+', ' ']).next()?;
        core.split('.').map(|p| p.parse().ok()).collect()
    };
    let (n, o) = (norm(new), norm(old));
    match (parse(&n), parse(&o)) {
        (Some(mut a), Some(mut b)) => {
            let len = a.len().max(b.len());
            a.resize(len, 0);
            b.resize(len, 0);
            a > b
        }
        _ => !n.eq_ignore_ascii_case(&o),
    }
}

/// Install (or update) a catalogue theme from its author's GitHub.
pub fn install(paths: &Paths, owner: &str, repo: &str) -> Result<crate::featured::Got, String> {
    let cat = catalogue(paths, false)?;
    let e = cat
        .themes
        .iter()
        .find(|t| t.owner.eq_ignore_ascii_case(owner) && t.repo.eq_ignore_ascii_case(repo))
        .ok_or("that theme isn't in Millennium's catalogue")?
        .clone();
    let key = e.key().to_lowercase();
    // Update in place when it's already here, under whatever folder.
    let folder = installed(paths)
        .get(&key)
        .map(|i| i.folder.clone())
        .unwrap_or_else(|| e.repo.clone());
    // The exact commit steambrew.app listed, else the default branch; a
    // couple of GitHub's own archive addresses in turn.
    let mut urls = Vec::new();
    if let Some(c) = &e.commit {
        urls.push(format!(
            "https://codeload.github.com/{}/{}/zip/{c}",
            e.owner, e.repo
        ));
    }
    if let Some(b) = &e.branch {
        urls.push(format!(
            "https://codeload.github.com/{}/{}/zip/refs/heads/{b}",
            e.owner, e.repo
        ));
    }
    urls.push(format!(
        "https://github.com/{}/{}/archive/HEAD.zip",
        e.owner, e.repo
    ));
    urls.push(format!(
        "https://api.github.com/repos/{}/{}/zipball",
        e.owner, e.repo
    ));
    let work = paths.state().join("downloads");
    std::fs::create_dir_all(&work).map_err(|e| format!("could not prepare the download: {e}"))?;
    let zip = work.join(format!("{folder}.zip"));
    let mut last = String::new();
    let mut ok = false;
    for url in &urls {
        let _ = std::fs::remove_file(&zip);
        match stellar_runtime::download(url, &zip, MAX_REPO) {
            Ok(()) => {
                ok = true;
                break;
            }
            Err(err) => last = err,
        }
    }
    if !ok {
        return Err(format!("couldn't download {} from GitHub: {last}", e.name));
    }
    let got = place(paths, &e, &folder, &zip);
    let _ = std::fs::remove_file(&zip);
    got
}

/// Unpack a downloaded theme into `themes/<folder>` and note which commit
/// it came from, so the Workshop can tell when a newer one is out.
fn place(
    paths: &Paths,
    e: &Entry,
    folder: &str,
    zip: &Path,
) -> Result<crate::featured::Got, String> {
    let got = crate::featured::install_zip_as(
        paths,
        folder,
        &e.name,
        zip,
        e.version.as_deref().unwrap_or(""),
    )?;
    let mut recs = records(paths);
    recs.insert(
        e.key().to_lowercase(),
        Record {
            folder: folder.to_owned(),
            commit: e.commit.clone(),
            version: e.version.clone(),
            at: now(),
        },
    );
    save_records(paths, &recs);
    Ok(got)
}

/// A catalogue entry's preview image (`header` or `splash`), cached under
/// `state/workshop/images/`. Only images the catalogue names are fetched,
/// and only real image files are kept.
pub fn image(
    paths: &Paths,
    owner: &str,
    repo: &str,
    which: &str,
) -> Result<(&'static str, Vec<u8>), String> {
    let cat = load_cached(paths).ok_or("the Workshop hasn't loaded yet")?;
    let e = cat
        .themes
        .iter()
        .find(|t| t.owner == owner && t.repo == repo)
        .ok_or("no such theme")?;
    let url = match which {
        "header" => e.header_image.as_ref(),
        "splash" => e.splash_image.as_ref(),
        _ => None,
    }
    .ok_or("no such image")?;
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    url.hash(&mut h);
    let cache = dir(paths).join("images");
    let file = cache.join(format!("{:016x}", h.finish()));
    if !file.is_file() {
        std::fs::create_dir_all(&cache).map_err(|e| e.to_string())?;
        // Its own temporary file: a card and the details dialog may ask for
        // the same preview at once.
        static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let part = file.with_extension(format!("part{n}"));
        let got = stellar_runtime::download(url, &part, MAX_IMAGE)
            .and_then(|()| std::fs::rename(&part, &file).map_err(|e| e.to_string()));
        if let Err(e) = got {
            let _ = std::fs::remove_file(&part);
            // The other request got there first.
            if !file.is_file() {
                return Err(e);
            }
        }
        prune_images(&cache, IMAGE_CACHE);
    }
    let bytes = std::fs::read(&file).map_err(|e| e.to_string())?;
    let mime = sniff(&bytes).ok_or_else(|| {
        let _ = std::fs::remove_file(&file);
        "that preview isn't an image".to_owned()
    })?;
    Ok((mime, bytes))
}

/// How much space cached previews may take before the oldest go.
const IMAGE_CACHE: u64 = 200 * 1024 * 1024;

/// Keep the preview cache under `limit` bytes, dropping the least recently
/// written first. Only Stellar's own cache files live here.
fn prune_images(dir: &Path, limit: u64) {
    let Ok(list) = std::fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<(SystemTime, u64, PathBuf)> = list
        .flatten()
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            m.is_file()
                .then(|| (m.modified().unwrap_or(UNIX_EPOCH), m.len(), e.path()))
        })
        .collect();
    let mut total: u64 = files.iter().map(|f| f.1).sum();
    if total <= limit {
        return;
    }
    files.sort_by_key(|f| f.0);
    for (_, len, path) in files {
        if total <= limit {
            break;
        }
        if std::fs::remove_file(&path).is_ok() {
            total = total.saturating_sub(len);
        }
    }
}

/// The image type from a file's first bytes (never from the URL).
fn sniff(b: &[u8]) -> Option<&'static str> {
    if b.starts_with(&[0x89, b'P', b'N', b'G']) {
        Some("image/png")
    } else if b.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if b.starts_with(b"GIF8") {
        Some("image/gif")
    } else if b.len() > 12 && &b[0..4] == b"RIFF" && &b[8..12] == b"WEBP" {
        Some("image/webp")
    } else if b.len() > 12 && &b[4..8] == b"ftyp" && (&b[8..12] == b"avif" || &b[8..12] == b"avis")
    {
        Some("image/avif")
    } else {
        None
    }
}

/// What the panel shows: the catalogue with each theme's state here.
pub fn view(paths: &Paths, refresh: bool) -> Result<Value, String> {
    let cat = catalogue(paths, refresh)?;
    let here = installed(paths);
    let themes: Vec<Value> = cat
        .themes
        .iter()
        .map(|e| {
            let i = here.get(&e.key().to_lowercase());
            let mut v = serde_json::to_value(e).unwrap_or(Value::Null);
            v["source"] = Value::String(e.source());
            v["installed"] = serde_json::to_value(i).unwrap_or(Value::Null);
            v["update"] = Value::Bool(i.is_some_and(|i| has_update(e, i)));
            v
        })
        .collect();
    Ok(serde_json::json!({
        "fetchedAt": cat.fetched_at,
        "from": cat.source,
        "themes": themes,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn aika_skin() -> Value {
        json!({
            "name": "Aika", "author": "hatewxb", "version": "0.1.8",
            "description": "A warm dark theme.",
            "tags": ["Dark", "Warm"],
            "github": {"owner": "hatewxb", "repo_name": "Aika"},
            "header_image": "https://raw.githubusercontent.com/hatewxb/Aika/main/screenshots/preview.gif",
            "splash_image": "http://insecure.example/x.png",
            "Patches": [{"MatchRegexString": "^Steam$", "TargetCss": "main.css", "TargetJs": "js/a.js"}],
            "Conditions": {"Top bar": {"default": "Center", "values": {"Center": {}, "Left": {}}}},
            "discord_support": {"inviteCodeExcludingLink": "abc123"}
        })
    }

    #[test]
    fn reads_a_skin_json() {
        let e = entry_from_skin("hatewxb", "Aika", &aika_skin()).unwrap();
        assert_eq!((e.name.as_str(), e.author.as_str()), ("Aika", "hatewxb"));
        assert_eq!(e.version.as_deref(), Some("0.1.8"));
        assert_eq!(e.tags, vec!["Dark", "Warm"]);
        assert!(
            e.header_image
                .as_ref()
                .unwrap()
                .starts_with("https://raw.githubusercontent.com/")
        );
        assert_eq!(e.splash_image, None, "only https images");
        assert!(e.scripts);
        assert_eq!(e.options, 1);
        assert_eq!(e.discord.as_deref(), Some("https://discord.gg/abc123"));
        assert_eq!(e.source(), "https://github.com/hatewxb/Aika");
        assert!(entry_from_skin("../x", "Aika", &aika_skin()).is_none());
    }

    #[test]
    fn reads_steambrews_api_and_the_database() {
        let list = parse_steambrew(&json!([{
            "header_image": "https://i.imgur.com/a.png", "splash_image": "https://i.imgur.com/b.png",
            "tags": ["Dark"], "name": "Aika", "description": "Warm.", "version": "0.1.8",
            "download": "https://github.com/hatewxb/Aika/archive/refs/heads/main.zip",
            "commit_data": {"oid": "2620365abc", "commitUrl": "https://github.com/x", "committedDate": "2026-11-03T00:00:00Z"},
            "data": {"github": {"owner": "hatewxb", "repo": "Aika"}, "download": 4210, "id": "uV8M1eg45Hh662blPuyD"},
            "skin_data": aika_skin()
        }, {"name": "broken"}]));
        assert_eq!(list.len(), 1);
        let e = &list[0];
        assert_eq!(e.downloads, Some(4210));
        assert_eq!(e.branch.as_deref(), Some("main"));
        assert_eq!(e.commit.as_deref(), Some("2620365abc"));
        assert_eq!(e.steambrew_id.as_deref(), Some("uV8M1eg45Hh662blPuyD"));
        assert_eq!(e.splash_image.as_deref(), Some("https://i.imgur.com/b.png"));
        let db = parse_database(
            &json!({"themes": [{"owner": "a", "repo": "b"}, {"owner": "../x", "repo": "y"}, {"owner": "c"}]}),
        );
        assert_eq!(db, vec![("a".to_owned(), "b".to_owned())]);
    }

    #[test]
    fn knows_when_an_update_is_out() {
        let e = entry_from_skin("hatewxb", "Aika", &aika_skin()).unwrap();
        let mut i = Installed {
            folder: "Aika".into(),
            version: Some("0.1.8".into()),
            id: Some("aika".into()),
            commit: None,
            listed: None,
        };
        assert!(!has_update(&e, &i));
        i.version = Some("0.1.7".into());
        assert!(has_update(&e, &i));
        // Spelled differently, or newer here: not an update.
        i.version = Some("v0.1.8".into());
        assert!(!has_update(&e, &i));
        i.version = Some("0.1.10".into());
        assert!(!has_update(&e, &i));
        // What the Workshop installed counts over the skin.json's spelling.
        i.version = Some("0.1".into());
        i.listed = Some("0.1.8".into());
        assert!(!has_update(&e, &i));
        i.listed = None;
        // Same version, but a newer commit than the one installed.
        let mut e2 = e.clone();
        e2.commit = Some("bbb".into());
        i.version = Some("0.1.8".into());
        i.commit = Some("aaa".into());
        assert!(has_update(&e2, &i));
    }

    #[test]
    fn an_installed_theme_is_known_until_a_new_commit_lands() {
        let zip_tool = std::process::Command::new("zip").arg("-v").output().is_ok();
        let unzip_tool = std::process::Command::new("unzip")
            .arg("-v")
            .output()
            .is_ok();
        if !zip_tool || !unzip_tool {
            return; // no zip tools to build the fixture
        }
        let home = tempfile::tempdir().unwrap();
        let paths = Paths::new(home.path());
        paths.ensure().unwrap();
        // GitHub's archive wraps the repository in `<repo>-<commit>/`.
        let src = tempfile::tempdir().unwrap();
        let root = src.path().join("Aika-aaa");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("skin.json"), aika_skin().to_string()).unwrap();
        std::fs::write(root.join("main.css"), "html{}").unwrap();
        let zip = src.path().join("a.zip");
        let ok = std::process::Command::new("zip")
            .current_dir(src.path())
            .args(["-qr", zip.to_str().unwrap(), "Aika-aaa"])
            .status();
        if !ok.is_ok_and(|s| s.success()) {
            return;
        }
        let mut e = entry_from_skin("hatewxb", "Aika", &aika_skin()).unwrap();
        e.commit = Some("aaa".into());
        place(&paths, &e, "Aika", &zip).unwrap();

        let here = installed(&paths);
        let i = here.get("hatewxb/aika").expect("found by its skin.json");
        assert_eq!(i.folder, "Aika");
        assert_eq!(i.commit.as_deref(), Some("aaa"));
        assert!(!has_update(&e, i));
        e.commit = Some("bbb".into());
        assert!(has_update(&e, i));
    }

    #[test]
    fn a_theme_without_a_github_entry_is_known_by_what_was_installed() {
        let home = tempfile::tempdir().unwrap();
        let paths = Paths::new(home.path());
        paths.ensure().unwrap();
        let dir = paths.themes().join("Plain");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("skin.json"),
            r#"{"name": "Plain", "version": "2"}"#,
        )
        .unwrap();
        assert!(installed(&paths).is_empty());
        let mut recs = BTreeMap::new();
        recs.insert(
            "someone/plain".to_owned(),
            Record {
                folder: "Plain".into(),
                commit: None,
                version: Some("2.0".into()),
                at: 0,
            },
        );
        save_records(&paths, &recs);
        let here = installed(&paths);
        let i = here
            .get("someone/plain")
            .expect("recognised from the record");
        assert_eq!(i.listed.as_deref(), Some("2.0"));
    }

    #[test]
    fn the_preview_cache_stays_small() {
        let d = tempfile::tempdir().unwrap();
        for (i, n) in ["a", "b", "c"].iter().enumerate() {
            std::fs::write(d.path().join(n), vec![0u8; 100]).unwrap();
            let t = UNIX_EPOCH + Duration::from_secs(1_000 + i as u64);
            std::fs::File::options()
                .write(true)
                .open(d.path().join(n))
                .unwrap()
                .set_modified(t)
                .unwrap();
        }
        prune_images(d.path(), 250);
        // The oldest goes first.
        assert!(!d.path().join("a").exists());
        assert!(d.path().join("b").exists() && d.path().join("c").exists());
    }

    #[test]
    fn only_real_images_are_served() {
        assert_eq!(sniff(b"\x89PNG\r\n"), Some("image/png"));
        assert_eq!(sniff(b"GIF89a"), Some("image/gif"));
        assert_eq!(sniff(b"<html>"), None);
    }
}
