//! The plugin Workshop: plugins other people made, found, checked and
//! installed from GitHub.
//!
//! There are two ways in:
//!
//! - **The catalogue**, `workshop/plugins.json` in Stellar's own repository.
//!   Someone has read each plugin in it, and each entry names the exact commit
//!   that was read, so what's installed is what was reviewed even if the
//!   repository changes later. A new version is offered once it's listed.
//! - **Any public GitHub repository**, by address. Stellar first shows what the
//!   plugin is, what it asks for and what its code uses ([`look`]), pinned to
//!   the commit it looked at, and installs only that commit.
//!
//! A Stellar plugin is `stellar.toml` and the files it lists, so that is all
//! Stellar fetches, one by one: there's no archive to unpack and nothing runs
//! during an install. A new plugin always arrives switched off, with no
//! permission granted, and an update that asks for more than the version
//! before is switched off until the user has seen it. The permission rules and
//! the sandbox are the same as for any other plugin.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use stellar_loader::{Config, Library, Package, Paths};
use stellar_manifest::{FILE_NAME, Kind, Manifest, Permission};
use stellar_runtime::scan::{Finding, Severity};

/// Stellar's own repository, home of the catalogue and of its own plugins.
const HOME: &str = "ajay124679/Stellar";
const CATALOGUE: &str =
    "https://raw.githubusercontent.com/ajay124679/Stellar/main/workshop/plugins.json";
/// The catalogue this version shipped with, for when GitHub can't be reached.
const SHIPPED: &str = include_str!("../../../workshop/plugins.json");
const FRESH_FOR: Duration = Duration::from_secs(6 * 60 * 60);
/// Most files one plugin may list, and most they may add up to.
const MAX_FILES: usize = 40;
const MAX_TOTAL: usize = 8 * 1024 * 1024;

/// Where a plugin lives on GitHub: `owner/repo`, and the folder inside it.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Place {
    pub repo: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub path: String,
}

impl Place {
    fn url(&self, commit: &str) -> String {
        match self.path.as_str() {
            "" => format!("https://github.com/{}/tree/{commit}", self.repo),
            p => format!("https://github.com/{}/tree/{commit}/{p}", self.repo),
        }
    }
    /// Stellar's own repository.
    fn is_home(&self) -> bool {
        self.repo.eq_ignore_ascii_case(HOME)
    }
    fn same(&self, other: &Place) -> bool {
        self.repo.eq_ignore_ascii_case(&other.repo) && self.path == other.path
    }
}

/// One plugin in the catalogue.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub id: String,
    #[serde(flatten)]
    pub place: Place,
    /// The reviewed commit. Without one the plugin only comes with Stellar
    /// itself (FACEIT Stats, whose release copy carries a key that can't be
    /// in the repository).
    #[serde(default)]
    pub commit: Option<String>,
    pub name: String,
    pub author: String,
    pub description: String,
    pub version: semver::Version,
    #[serde(default)]
    pub permissions: Vec<Permission>,
    #[serde(default)]
    pub tags: Vec<String>,
    /// The Stellar versions it runs on.
    #[serde(default)]
    pub stellar: Option<semver::VersionReq>,
    #[serde(default)]
    pub license: Option<String>,
    /// Day it was listed or last updated, `2026-12-24`.
    #[serde(default)]
    pub updated: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Catalogue {
    #[serde(default)]
    pub fetched_at: u64,
    /// "github", or "stellar" for the copy that shipped.
    #[serde(default)]
    pub source: String,
    pub plugins: Vec<Entry>,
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

// ── Names and addresses ────────────────────────────────────────────────

fn gh_name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 100
        && !s.starts_with('.')
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

fn repo_name(s: &str) -> bool {
    s.split_once('/')
        .is_some_and(|(o, r)| gh_name(o) && !o.contains('.') && gh_name(r))
}

/// A path of plain names, safe to put in an address and to join to a folder.
fn plain_path(s: &str) -> bool {
    s.len() <= 300
        && s.split('/').all(|p| {
            !p.is_empty()
                && !p.starts_with('.')
                && !p.ends_with('.')
                && p.chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        })
}

fn is_commit(s: &str) -> bool {
    s.len() == 40 && s.chars().all(|c| c.is_ascii_hexdigit())
}

/// Read what someone typed or pasted: `owner/repo`, `owner/repo/folder`, or a
/// github.com address (with `/tree/<branch>/<folder>`). Returns the place and
/// the branch, if the address named one.
pub fn parse_address(text: &str) -> Result<(Place, Option<String>), String> {
    let t = text.trim();
    let t = t
        .strip_prefix("https://")
        .or_else(|| t.strip_prefix("http://"))
        .unwrap_or(t);
    let t = t.strip_prefix("www.").unwrap_or(t);
    let (t, web) = match t.strip_prefix("github.com/") {
        Some(rest) => (rest, true),
        None => (t, false),
    };
    let t = t.split(['?', '#']).next().unwrap_or(t).trim_matches('/');
    let bad = || {
        "that isn't a GitHub repository. Use owner/repo, or the address of its page on github.com"
            .to_owned()
    };
    let mut parts = t.split('/');
    let (owner, repo) = (parts.next().ok_or_else(bad)?, parts.next().ok_or_else(bad)?);
    let repo = repo.strip_suffix(".git").unwrap_or(repo);
    // Owners have no dots, so another site's address isn't read as one.
    if !repo_name(&format!("{owner}/{repo}")) {
        return Err(bad());
    }
    let mut rest: Vec<&str> = parts.collect();
    let mut branch = None;
    if web && matches!(rest.first(), Some(&("tree" | "blob"))) {
        rest.remove(0);
        if !rest.is_empty() {
            branch = Some(rest.remove(0).to_owned());
            if !branch.as_deref().is_some_and(gh_name) {
                return Err(bad());
            }
        }
    }
    if rest.last() == Some(&FILE_NAME) {
        rest.pop();
    }
    let path = rest.join("/");
    if !path.is_empty() && !plain_path(&path) {
        return Err(bad());
    }
    Ok((
        Place {
            repo: format!("{owner}/{repo}"),
            path,
        },
        branch,
    ))
}

/// The address [`parse_address`] reads back as this place and branch.
fn address(place: &Place, branch: Option<&str>) -> String {
    let sub = |s: &str| {
        if s.is_empty() {
            String::new()
        } else {
            format!("/{s}")
        }
    };
    match branch {
        Some(b) => format!("github.com/{}/tree/{b}{}", place.repo, sub(&place.path)),
        None => format!("{}{}", place.repo, sub(&place.path)),
    }
}

// ── GitHub ─────────────────────────────────────────────────────────────

/// `STELLAR_WORKSHOP_GITHUB`: a folder standing in for GitHub in tests, laid
/// out `<owner>/<repo>/<commit>/<path>`, with the newest commit in
/// `<owner>/<repo>/HEAD`.
fn stand_in() -> Option<PathBuf> {
    std::env::var_os("STELLAR_WORKSHOP_GITHUB").map(PathBuf::from)
}

/// The commit a branch (or the default one) is at.
fn head(repo: &str, branch: Option<&str>) -> Result<String, String> {
    let sha = if let Some(d) = stand_in() {
        std::fs::read_to_string(d.join(repo).join("HEAD"))
            .map_err(|_| format!("there's no public repository {repo} on GitHub"))?
    } else {
        let url = format!(
            "https://api.github.com/repos/{repo}/commits/{}",
            branch.unwrap_or("HEAD")
        );
        let (status, body) =
            stellar_runtime::https_get(&url, &[("Accept", "application/vnd.github.sha")])?;
        match status {
            200 => body,
            404 | 422 => {
                return Err(match branch {
                    Some(b) => {
                        format!("{repo} has no branch called {b} on GitHub, or it isn't public")
                    }
                    None => format!("there's no public repository {repo} on GitHub"),
                });
            }
            409 => return Err(format!("{repo} is empty")),
            403 | 429 => return Err("GitHub is limiting requests; try again in a while".into()),
            s => return Err(format!("GitHub answered {s}")),
        }
    };
    let sha = sha.trim().to_ascii_lowercase();
    if !is_commit(&sha) {
        return Err("GitHub's answer wasn't a commit".into());
    }
    Ok(sha)
}

/// One text file of a repository at a commit; `None` if it isn't there.
fn file(place: &Place, commit: &str, name: &str) -> Result<Option<String>, String> {
    let path = match place.path.as_str() {
        "" => name.to_owned(),
        p => format!("{p}/{name}"),
    };
    if !repo_name(&place.repo) || !is_commit(commit) || !plain_path(&path) {
        return Err(format!(
            "`{name}`: only plain file names (letters, digits, - _ .) can be installed"
        ));
    }
    if let Some(d) = stand_in() {
        return Ok(std::fs::read_to_string(d.join(&place.repo).join(commit).join(path)).ok());
    }
    let url = format!(
        "https://raw.githubusercontent.com/{}/{commit}/{path}",
        place.repo
    );
    let (status, body) = stellar_runtime::https_get(&url, &[])
        .map_err(|e| format!("couldn't download {name} from GitHub: {e}"))?;
    match status {
        200 => Ok(Some(body)),
        404 => Ok(None),
        403 | 429 => Err("GitHub is limiting requests; try again in a while".into()),
        s => Err(format!("GitHub answered {s} for {name}")),
    }
}

/// A plugin as downloaded, not yet installed.
struct Fetched {
    manifest: Manifest,
    toml: String,
    files: BTreeMap<String, String>,
}

/// A plugin's manifest, or what's wrong with it, for its reader.
fn read_manifest(toml: &str) -> Result<Manifest, String> {
    let m = Manifest::parse(toml.trim_start_matches('\u{feff}'))
        .map_err(|e| format!("its {FILE_NAME} has a mistake: {e}"))?;
    if m.kind != Kind::Plugin {
        return Err(format!(
            "{} is a theme, not a plugin. Download it and put its folder in your themes folder",
            m.name
        ));
    }
    Ok(m)
}

fn fetch(place: &Place, commit: &str) -> Result<Fetched, String> {
    let toml = file(place, commit, FILE_NAME)?.ok_or_else(|| {
        if place.path.is_empty() {
            format!(
                "{} has no {FILE_NAME} at the top, so it isn't a Stellar plugin. If the plugin is in a folder, add it: {}/folder",
                place.repo, place.repo
            )
        } else {
            format!("{}/{} has no {FILE_NAME}, so it isn't a Stellar plugin", place.repo, place.path)
        }
    })?;
    let manifest = read_manifest(&toml)?;
    let mut names: Vec<String> = manifest.files().map(str::to_owned).collect();
    names.sort();
    names.dedup();
    if names.len() > MAX_FILES {
        return Err(format!(
            "it lists {} files; {MAX_FILES} is the most Stellar installs",
            names.len()
        ));
    }
    let mut files = BTreeMap::new();
    let mut total = toml.len();
    for n in names {
        let text = file(place, commit, &n)?
            .ok_or_else(|| format!("its {FILE_NAME} lists `{n}`, which isn't in the repository"))?;
        total += text.len();
        if total > MAX_TOTAL {
            return Err("its files are too big to be a plugin".into());
        }
        files.insert(n, text);
    }
    Ok(Fetched {
        manifest,
        toml,
        files,
    })
}

// ── The catalogue ──────────────────────────────────────────────────────

/// Read a catalogue, leaving out entries that make no sense rather than
/// failing on them, so one newer kind of entry doesn't hide the rest.
fn parse(text: &str) -> Result<Vec<Entry>, String> {
    let v: Value = serde_json::from_str(text).map_err(|_| "the plugin list wasn't JSON")?;
    let list = v["plugins"].as_array().ok_or("the plugin list was empty")?;
    let mut seen = std::collections::BTreeSet::new();
    Ok(list
        .iter()
        .filter_map(|e| serde_json::from_value::<Entry>(e.clone()).ok())
        .filter(|e| {
            repo_name(&e.place.repo)
                && (e.place.path.is_empty() || plain_path(&e.place.path))
                && e.commit.as_deref().is_none_or(is_commit)
                && (e.commit.is_some() || e.place.is_home())
                && plain_path(&e.id)
                && !e.id.contains('/')
                && seen.insert(e.id.clone())
        })
        .collect())
}

fn shipped() -> Catalogue {
    Catalogue {
        fetched_at: 0,
        source: "stellar".into(),
        plugins: parse(SHIPPED).unwrap_or_default(),
    }
}

/// The catalogue: the cached one while it's fresh (unless `refresh`), else
/// fetched again; then the cache however old; then the one that shipped.
/// The second value says what went wrong, if a fetch did.
pub fn catalogue(paths: &Paths, refresh: bool) -> (Catalogue, Option<String>) {
    let at = dir(paths).join("plugins.json");
    let cached: Option<Catalogue> = std::fs::read_to_string(&at)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok());
    if let Some(c) = &cached
        && !refresh
        && now().saturating_sub(c.fetched_at) < FRESH_FOR.as_secs()
    {
        return (c.clone(), None);
    }
    // `STELLAR_PLUGIN_FEED`: a file holding the catalogue, for tests.
    let got = match std::env::var_os("STELLAR_PLUGIN_FEED") {
        Some(f) => std::fs::read_to_string(f).map_err(|e| e.to_string()),
        None => stellar_runtime::https_get(CATALOGUE, &[]).and_then(|(status, body)| {
            (status == 200)
                .then_some(body)
                .ok_or_else(|| format!("GitHub answered {status}"))
        }),
    }
    .and_then(|t| parse(&t));
    match got {
        Ok(plugins) => {
            let c = Catalogue {
                fetched_at: now(),
                source: "github".into(),
                plugins,
            };
            let _ = std::fs::create_dir_all(dir(paths));
            if let Ok(text) = serde_json::to_string(&c) {
                let _ = std::fs::write(&at, text);
            }
            (c, None)
        }
        Err(e) => (cached.unwrap_or_else(shipped), Some(e)),
    }
}

// ── What's installed ───────────────────────────────────────────────────

/// Where an installed plugin came from.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Record {
    #[serde(flatten)]
    place: Place,
    /// The branch its address named, if not the default one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    branch: Option<String>,
    #[serde(default)]
    commit: Option<String>,
    /// Installed as the Workshop lists it, rather than from an address.
    #[serde(default)]
    reviewed: bool,
    at: u64,
}

impl Record {
    /// Its address, to look at it again.
    fn address(&self) -> String {
        address(&self.place, self.branch.as_deref())
    }
}

fn records(paths: &Paths) -> BTreeMap<String, Record> {
    std::fs::read_to_string(dir(paths).join("plugins-installed.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn save_records(paths: &Paths, r: &BTreeMap<String, Record>) {
    let _ = std::fs::create_dir_all(dir(paths));
    if let Ok(text) = serde_json::to_string_pretty(r) {
        let _ = std::fs::write(dir(paths).join("plugins-installed.json"), text);
    }
}

/// Forget where a plugin came from, once it's been removed.
pub fn forget(paths: &Paths, qualified_id: &str) {
    let Some(id) = qualified_id.strip_prefix("plugin:") else {
        return;
    };
    let mut r = records(paths);
    if r.remove(id).is_some() {
        save_records(paths, &r);
    }
}

/// Whether `stellar add` (which Stellar's installer uses for the plugins that
/// come with it) may put `new` where an installed plugin with its id is.
/// `Err` says why not; `Ok(false)`: the one there is newer, so leave it.
pub fn may_replace(paths: &Paths, new: &Manifest) -> Result<bool, String> {
    let recs = records(paths);
    let (Some(r), Some(there)) = (
        recs.get(&new.id),
        installed(&library(paths), &new.id).cloned(),
    ) else {
        return Ok(true);
    };
    if !r.place.is_home() {
        return Err(format!(
            "{} was installed from github.com/{}. Remove it first to put another plugin in its place",
            there.manifest.name, r.place.repo
        ));
    }
    Ok(there.manifest.version <= new.version)
}

fn library(paths: &Paths) -> Library {
    Library::scan(paths, "")
}

fn installed<'a>(lib: &'a Library, id: &str) -> Option<&'a Package> {
    lib.get(&format!("plugin:{id}"))
}

/// Why `place` may not install over what's there under the same id, if so.
/// Ids are chosen by authors: a second plugin using an installed one's id
/// must not take over its settings and permissions.
fn clash(rec: Option<&Record>, there: Option<&Package>, place: &Place) -> Option<String> {
    let there = there?;
    let from = match rec {
        Some(r) if r.place.same(place) => return None,
        Some(r) => format!("from github.com/{}", r.place.repo),
        // No record: it came with Stellar, or was added by hand.
        None if place.is_home() => return None,
        None => "that wasn't installed from there".to_owned(),
    };
    Some(format!(
        "you already have a plugin with the id `{}` ({}), {from}. Remove it first to install this one",
        there.manifest.id, there.manifest.name
    ))
}

/// The repository's copy of a plugin that only comes with Stellar lacks what
/// the release adds, so it isn't offered in its place.
fn only_with_stellar(cat: &Catalogue, place: &Place) -> Option<String> {
    cat.plugins
        .iter()
        .find(|e| e.commit.is_none() && e.place.same(place))
        .map(|e| {
            format!(
                "{} comes with Stellar's installer, which adds what this copy lacks. Run the installer again to get it back",
                e.name
            )
        })
}

// ── Looking before installing ──────────────────────────────────────────

fn permission_json(p: Permission) -> Value {
    json!({ "name": p, "describe": p.describe(), "risk": p.risk() })
}

fn findings(f: &Fetched) -> Vec<Finding> {
    f.files
        .iter()
        .filter(|(n, _)| n.ends_with(".js"))
        .flat_map(|(n, s)| stellar_runtime::scan::scan(n, s, &f.manifest.permissions))
        .filter(|x| x.severity != Severity::Info)
        .collect()
}

fn supported(req: Option<&semver::VersionReq>) -> bool {
    let v = semver::Version::parse(env!("CARGO_PKG_VERSION")).ok();
    match (req, v) {
        (Some(r), Some(v)) => r.matches(&v),
        _ => true,
    }
}

/// Everything there is to know about the plugin at a GitHub address before
/// installing it. Nothing is written.
pub fn look(paths: &Paths, from: &str) -> Result<Value, String> {
    let (place, branch) = parse_address(from)?;
    let commit = head(&place.repo, branch.as_deref())?;
    let f = fetch(&place, &commit)?;
    let m = &f.manifest;
    let (cat, _) = catalogue(paths, false);
    let listed = cat
        .plugins
        .iter()
        .find(|e| e.place.same(&place) && e.id == m.id);
    let lib = library(paths);
    let there = installed(&lib, &m.id);
    let recs = records(paths);
    let rec = recs.get(&m.id);
    let more: Vec<Permission> = there.map(|p| added(p, m)).unwrap_or_default();
    Ok(json!({
        "repo": place.repo, "path": place.path, "commit": commit,
        "source": place.url(&commit),
        "address": address(&place, branch.as_deref()),
        "id": m.id, "name": m.name, "version": m.version, "authors": m.authors,
        "description": m.description, "license": m.license,
        "permissions": m.permissions.iter().map(|p| permission_json(*p)).collect::<Vec<_>>(),
        "targets": m.inject.iter().flat_map(|b| b.targets.iter().map(ToString::to_string)).collect::<Vec<_>>(),
        "files": f.files.len(),
        "findings": findings(&f),
        // Reviewed: this very commit is the one in the catalogue.
        "reviewed": listed.is_some_and(|e| e.commit.as_deref() == Some(&commit)),
        "listed": listed.map(|e| &e.id),
        "installed": there.map(|p| json!({ "version": p.manifest.version, "commit": rec.and_then(|r| r.commit.clone()) })),
        "added": more,
        "clash": only_with_stellar(&cat, &place).or_else(|| clash(rec, there, &place)),
        "supported": supported(m.compat.stellar.as_ref()),
        "needs": m.compat.stellar.as_ref().map(ToString::to_string),
    }))
}

/// Permissions `new` asks for that the installed version doesn't.
fn added(old: &Package, new: &Manifest) -> Vec<Permission> {
    new.permissions
        .iter()
        .copied()
        .filter(|p| !old.manifest.permissions.contains(p))
        .collect()
}

// ── Installing ─────────────────────────────────────────────────────────

/// What an install did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Got {
    pub id: String,
    pub name: String,
    pub version: String,
    pub updated: bool,
    /// Permissions this version asks for that the one before didn't: it was
    /// switched off until the user has seen them.
    pub added: Vec<Permission>,
    pub backup: Option<PathBuf>,
}

/// Where the installer keeps the plugins that come with Stellar.
fn alongside() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let d = exe.parent()?.join("examples").join("plugins");
    d.is_dir().then_some(d)
}

/// The copy of `e` that came with this Stellar, if it's the listed version.
fn from_stellar(e: &Entry, shelf: Option<&Path>) -> Option<Fetched> {
    if !e.place.is_home() {
        return None;
    }
    let d = shelf?.join(&e.id);
    let toml = std::fs::read_to_string(d.join(FILE_NAME)).ok()?;
    let manifest = read_manifest(&toml).ok()?;
    if manifest.id != e.id || manifest.version < e.version {
        return None;
    }
    let files = manifest
        .files()
        .map(|n| Some((n.to_owned(), std::fs::read_to_string(d.join(n)).ok()?)))
        .collect::<Option<_>>()?;
    Some(Fetched {
        manifest,
        toml,
        files,
    })
}

/// Install (or update to) the catalogue's version of a plugin.
pub fn install(paths: &Paths, id: &str) -> Result<Got, String> {
    install_from(paths, id, alongside().as_deref())
}

fn install_from(paths: &Paths, id: &str, shelf: Option<&Path>) -> Result<Got, String> {
    let (cat, _) = catalogue(paths, false);
    let e = cat
        .plugins
        .iter()
        .find(|e| e.id == id)
        .ok_or("that plugin isn't in the Workshop")?;
    if !supported(e.stellar.as_ref()) {
        return Err(format!(
            "{} needs a different version of Stellar ({})",
            e.name,
            e.stellar
                .as_ref()
                .map(ToString::to_string)
                .unwrap_or_default()
        ));
    }
    let (got, commit) = match (from_stellar(e, shelf), &e.commit) {
        (Some(f), _) => (f, None),
        (None, Some(c)) => {
            let f = fetch(&e.place, c)?;
            // What was reviewed is what the entry says.
            let m = &f.manifest;
            if m.id != e.id
                || m.version != e.version
                || m.permissions.iter().any(|p| !e.permissions.contains(p))
            {
                return Err(format!(
                    "{} isn't what the Workshop lists, so Stellar didn't install it",
                    e.name
                ));
            }
            (f, Some(c.clone()))
        }
        (None, None) => {
            return Err(format!(
                "{} comes with Stellar's installer. Run the installer again to get it back",
                e.name
            ));
        }
    };
    place_plugin(
        paths,
        &got,
        Record {
            place: e.place.clone(),
            branch: None,
            commit,
            reviewed: true,
            at: now(),
        },
    )
}

/// Install a plugin from any repository, at the commit [`look`] showed.
pub fn add(paths: &Paths, from: &str, commit: &str) -> Result<Got, String> {
    let (place, branch) = parse_address(from)?;
    let commit = commit.to_ascii_lowercase();
    if !is_commit(&commit) {
        return Err("look at the plugin first: an install needs the commit you looked at".into());
    }
    let (cat, _) = catalogue(paths, false);
    if let Some(why) = only_with_stellar(&cat, &place) {
        return Err(why);
    }
    let reviewed = cat
        .plugins
        .iter()
        .any(|e| e.place.same(&place) && e.commit.as_ref() == Some(&commit));
    let f = fetch(&place, &commit)?;
    if !supported(f.manifest.compat.stellar.as_ref()) {
        return Err(format!(
            "{} needs a different version of Stellar ({})",
            f.manifest.name,
            f.manifest
                .compat
                .stellar
                .as_ref()
                .map(ToString::to_string)
                .unwrap_or_default()
        ));
    }
    place_plugin(
        paths,
        &f,
        Record {
            place,
            branch,
            commit: Some(commit),
            reviewed,
            at: now(),
        },
    )
}

/// Put a fetched plugin in `plugins/<id>`, keeping any copy it replaces.
fn place_plugin(paths: &Paths, f: &Fetched, from: Record) -> Result<Got, String> {
    let m = &f.manifest;
    let qid = m.qualified_id();
    let lib = library(paths);
    let there = installed(&lib, &m.id);
    let mut recs = records(paths);
    if let Some(why) = clash(recs.get(&m.id), there, &from.place) {
        return Err(why);
    }
    let target = there.map_or_else(|| paths.plugins().join(&m.id), |p| p.dir.clone());
    if there.is_none() && target.exists() {
        return Err(format!(
            "{} is in the way: it isn't a plugin Stellar can read. Move it, then try again",
            target.display()
        ));
    }

    // Written in full beside its place first, so a failure leaves what was
    // there as it was.
    let e = |x: std::io::Error| format!("could not install {}: {x}", m.name);
    let staging = paths
        .state()
        .join("downloads")
        .join(format!("{}.plugin", m.id));
    let _ = std::fs::remove_dir_all(&staging);
    std::fs::create_dir_all(&staging).map_err(e)?;
    std::fs::write(staging.join(FILE_NAME), &f.toml).map_err(e)?;
    for (name, text) in &f.files {
        let to = staging.join(name);
        std::fs::create_dir_all(to.parent().unwrap_or(&staging)).map_err(e)?;
        std::fs::write(to, text).map_err(e)?;
    }

    // A new plugin arrives switched off with nothing granted, whatever an
    // earlier one with its id had; an update that asks for more goes off
    // before its files land, so it never runs unseen.
    let more = there.map(|p| added(p, m)).unwrap_or_default();
    let mut before = None;
    if there.is_none() || !more.is_empty() {
        let at = paths.config_file();
        let mut cfg = Config::load(&at).map_err(|x| x.to_string())?;
        let was_on = there.is_some() && cfg.is_enabled(&qid);
        let mut changed = cfg.set_enabled(&qid, false);
        if there.is_none() {
            changed |= cfg.grants.remove(&qid).is_some();
        }
        if changed {
            cfg.save(&at).map_err(|x| x.to_string())?;
        }
        before = was_on.then_some(at);
    }
    // If it can't be replaced after all, the version that stays is on again.
    let undo = || {
        if let Some(at) = &before
            && let Ok(mut cfg) = Config::load(at)
            && cfg.set_enabled(&qid, true)
        {
            let _ = cfg.save(at);
        }
    };

    let backup = match there {
        None => None,
        Some(p) => {
            let to = paths.home.join("backups").join("plugins").join(format!(
                "{}-v{}-{}",
                m.id,
                p.manifest.version,
                now()
            ));
            std::fs::create_dir_all(to.parent().unwrap_or(&paths.home)).map_err(|x| {
                undo();
                e(x)
            })?;
            std::fs::rename(&target, &to).map_err(|x| {
                undo();
                format!("could not set the old {} aside: {x}", m.name)
            })?;
            Some(to)
        }
    };
    std::fs::create_dir_all(paths.plugins()).map_err(e)?;
    if let Err(x) = std::fs::rename(&staging, &target) {
        if let Some(b) = &backup {
            let _ = std::fs::rename(b, &target);
        }
        undo();
        return Err(e(x));
    }
    recs.insert(m.id.clone(), from);
    save_records(paths, &recs);
    Ok(Got {
        id: qid,
        name: m.name.clone(),
        version: m.version.to_string(),
        updated: there.is_some(),
        added: more,
        backup,
    })
}

// ── For the panel ──────────────────────────────────────────────────────

/// The catalogue with each plugin's state here, and the installed plugins
/// that came from a repository the catalogue doesn't list.
pub fn view(paths: &Paths, refresh: bool) -> Value {
    let (cat, problem) = catalogue(paths, refresh);
    let lib = library(paths);
    let recs = records(paths);
    let plugins: Vec<Value> = cat
        .plugins
        .iter()
        .map(|e| {
            let there = installed(&lib, &e.id);
            let other = clash(recs.get(&e.id), there, &e.place);
            let mine = there.filter(|_| other.is_none());
            let newer = mine.is_some_and(|p| e.version > p.manifest.version);
            let unreviewed = mine.is_some() && recs.get(&e.id).is_some_and(|r| !r.reviewed);
            json!({
                "id": e.id, "repo": e.place.repo, "path": e.place.path,
                "name": e.name, "author": e.author, "description": e.description,
                "version": e.version, "tags": e.tags, "license": e.license, "updated": e.updated,
                "permissions": e.permissions.iter().map(|p| permission_json(*p)).collect::<Vec<_>>(),
                "source": e.place.url(e.commit.as_deref().unwrap_or("main")),
                "official": e.place.is_home(),
                "installed": mine.map(|p| json!({ "version": p.manifest.version })),
                // FACEIT Stats updates with Stellar, not from here.
                "update": newer && e.commit.is_some(),
                "added": mine.filter(|_| newer).map(|p| e.permissions.iter().filter(|x| !p.manifest.permissions.contains(x)).collect::<Vec<_>>()).unwrap_or_default(),
                // Another version of it, added by address.
                "unreviewed": unreviewed,
                "clash": other,
                "supported": supported(e.stellar.as_ref()),
                "needs": e.stellar.as_ref().map(ToString::to_string),
            })
        })
        .collect();
    let added: Vec<Value> = recs
        .iter()
        .filter(|(id, r)| {
            !cat.plugins
                .iter()
                .any(|e| e.id == **id && e.place.same(&r.place))
        })
        .filter_map(|(id, r)| {
            let p = installed(&lib, id)?;
            Some(json!({
                "id": id, "name": p.manifest.name, "version": p.manifest.version,
                "repo": r.place.repo, "address": r.address(),
                "source": r.place.url(r.commit.as_deref().unwrap_or("HEAD")),
            }))
        })
        .collect();
    json!({
        "fetchedAt": cat.fetched_at, "from": cat.source, "problem": problem,
        "plugins": plugins, "added": added,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHA: &str = "0123456789abcdef0123456789abcdef01234567";

    fn home() -> (tempfile::TempDir, Paths) {
        let t = tempfile::tempdir().unwrap();
        let p = Paths::new(t.path());
        p.ensure().unwrap();
        (t, p)
    }

    fn fetched(id: &str, version: &str, permissions: &str) -> Fetched {
        let toml = format!(
            "manifest = 1\nid = \"{id}\"\nkind = \"plugin\"\nname = \"Test {id}\"\nversion = \"{version}\"\npermissions = [{permissions}]\n[[inject]]\ntargets = [\"main-window\"]\njs = [\"js/main.js\"]\n"
        );
        Fetched {
            manifest: read_manifest(&toml).unwrap(),
            toml,
            files: BTreeMap::from([("js/main.js".to_owned(), format!("// {version}\n"))]),
        }
    }

    fn at(repo: &str) -> Record {
        Record {
            place: Place {
                repo: repo.into(),
                path: String::new(),
            },
            commit: Some(SHA.into()),
            ..Record::default()
        }
    }

    #[test]
    fn reads_the_addresses_people_paste() {
        let ok = |s: &str| {
            let (p, b) = parse_address(s).unwrap();
            (p.repo, p.path, b)
        };
        let plain = ("nova/clock".to_owned(), String::new(), None);
        for s in [
            "nova/clock",
            " nova/clock/ ",
            "github.com/nova/clock",
            "https://github.com/nova/clock.git",
            "https://www.github.com/nova/clock?tab=readme",
            "https://github.com/nova/clock#readme",
        ] {
            assert_eq!(ok(s), plain, "{s}");
        }
        assert_eq!(
            ok("https://github.com/nova/mods/tree/dev/plugins/clock"),
            (
                "nova/mods".into(),
                "plugins/clock".into(),
                Some("dev".into())
            )
        );
        assert_eq!(ok("nova/mods/clock/stellar.toml").1, "clock");
        for s in [
            "",
            "nova",
            "https://example.com/nova/clock",
            "nova/../etc",
            "nova/clock/../../x",
            "nova/clock/a b",
            "nova/clo ck",
            "../x",
            "nova/clock/.git",
        ] {
            assert!(parse_address(s).is_err(), "{s}");
        }
    }

    /// The list that ships matches the plugins in this repository.
    #[test]
    fn the_catalogue_describes_stellars_own_plugins_as_they_are() {
        let raw: Value = serde_json::from_str(SHIPPED).unwrap();
        let cat = parse(SHIPPED).unwrap();
        assert_eq!(
            cat.len(),
            raw["plugins"].as_array().unwrap().len(),
            "an entry is malformed or listed twice"
        );
        let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/plugins");
        let mut ours: Vec<_> = std::fs::read_dir(&examples)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        ours.sort();
        let mut listed: Vec<_> = cat
            .iter()
            .filter(|e| e.place.repo == HOME)
            .map(|e| e.id.clone())
            .collect();
        listed.sort();
        assert_eq!(ours, listed);
        for e in cat.iter().filter(|e| e.place.repo == HOME) {
            let toml = std::fs::read_to_string(examples.join(&e.id).join(FILE_NAME)).unwrap();
            let m = read_manifest(&toml).unwrap();
            assert_eq!(e.place.path, format!("examples/plugins/{}", e.id));
            assert_eq!((&e.name, &e.version), (&m.name, &m.version), "{}", e.id);
            assert_eq!(e.permissions, m.permissions, "{}", e.id);
            assert_eq!(e.stellar, m.compat.stellar, "{}", e.id);
            // The release's copy carries a key the repository can't.
            assert_eq!(e.commit.is_none(), e.id == "faceit-stats", "{}", e.id);
        }
    }

    /// Every listed commit is on GitHub and holds what the entry says.
    /// Needs the network: `cargo test -p stellar-cli -- --ignored workshop_commits`.
    #[test]
    #[ignore = "downloads every listed plugin from GitHub"]
    fn workshop_commits_hold_what_is_listed() {
        for e in parse(SHIPPED).unwrap() {
            let Some(c) = &e.commit else { continue };
            let f = fetch(&e.place, c).unwrap_or_else(|x| panic!("{}: {x}", e.id));
            assert_eq!(f.manifest.id, e.id);
            assert_eq!(f.manifest.version, e.version, "{}", e.id);
            assert_eq!(f.manifest.permissions, e.permissions, "{}", e.id);
        }
    }

    #[test]
    fn a_strange_entry_is_left_out_not_fatal() {
        let good = json!({"id":"a-one","repo":"n/a","commit":SHA,"name":"A","author":"n","description":"","version":"1.0.0"});
        let with = |k: &str, v: Value| {
            let mut e = good.clone();
            e["id"] = json!(format!("x-{k}"));
            e[k] = v;
            e
        };
        let text = json!({"plugins": [
            good, good,
            with("commit", json!("main")),
            with("commit", Value::Null),
            with("repo", json!("n/../../x")),
            with("path", json!("../up")),
            with("permissions", json!(["everything"])),
            with("id", json!("../../evil")),
            {"nonsense": true},
        ]});
        let got = parse(&text.to_string()).unwrap();
        assert_eq!(
            got.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(),
            ["a-one"]
        );
        assert!(parse("<html>").is_err());
        assert!(!shipped().plugins.is_empty());
    }

    #[test]
    fn a_new_plugin_arrives_switched_off_with_nothing_granted() {
        let (_t, paths) = home();
        // Left over from an earlier plugin with this id.
        let mut cfg = Config::default();
        cfg.set_enabled("plugin:clock", true);
        cfg.grant("plugin:clock", Permission::MainWorld);
        cfg.save(&paths.config_file()).unwrap();

        let f = fetched("clock", "1.0.0", "\"main-world\"");
        let got = place_plugin(&paths, &f, at("nova/clock")).unwrap();
        assert!(!got.updated && got.backup.is_none());
        let cfg = Config::load(&paths.config_file()).unwrap();
        assert!(!cfg.is_enabled("plugin:clock") && cfg.granted("plugin:clock").is_empty());
        let lib = library(&paths);
        assert_eq!(
            installed(&lib, "clock").unwrap().files["js/main.js"],
            "// 1.0.0\n"
        );
        assert!(!paths.state().join("downloads/clock.plugin").exists());
    }

    #[test]
    fn an_update_that_asks_for_more_is_switched_off_first() {
        let (_t, paths) = home();
        let from = at("nova/clock");
        let put =
            |v: &str, p: &str| place_plugin(&paths, &fetched("clock", v, p), from.clone()).unwrap();
        put("1.0.0", "\"dom-write\"");
        let mut cfg = Config::load(&paths.config_file()).unwrap();
        cfg.set_enabled("plugin:clock", true);
        cfg.save(&paths.config_file()).unwrap();
        let on = || {
            Config::load(&paths.config_file())
                .unwrap()
                .is_enabled("plugin:clock")
        };

        // The same permissions: it stays on, and the old copy is kept.
        let got = put("1.1.0", "\"dom-write\"");
        assert!(got.updated && got.added.is_empty() && on());
        let old = got.backup.unwrap();
        assert!(old.join("js/main.js").is_file());

        // An update that can't be put in place leaves things as they were.
        let backups = paths.home.join("backups/plugins");
        std::fs::remove_dir_all(&backups).unwrap();
        std::fs::write(&backups, "in the way").unwrap();
        let f = fetched("clock", "1.2.0", "\"dom-write\", \"network\"");
        assert!(place_plugin(&paths, &f, from.clone()).is_err());
        assert!(on(), "the version that stayed is still on");
        std::fs::remove_file(&backups).unwrap();

        let got = put("1.2.0", "\"dom-write\", \"network\"");
        assert_eq!(got.added, [Permission::Network]);
        assert!(!on());
    }

    #[test]
    fn stellars_installer_leaves_other_peoples_plugins_alone() {
        let (_t, paths) = home();
        let m = |v| fetched("clock", v, "").manifest;
        assert_eq!(may_replace(&paths, &m("1.0.0")), Ok(true));
        let old = fetched("clock", "2.0.0", "");
        place_plugin(&paths, &old, at("nova/clock")).unwrap();
        assert!(
            may_replace(&paths, &m("9.0.0"))
                .unwrap_err()
                .contains("nova/clock")
        );
        forget(&paths, "plugin:clock");
        place_plugin(&paths, &old, at(HOME)).unwrap();
        assert_eq!(may_replace(&paths, &m("1.0.0")), Ok(false));
        assert_eq!(may_replace(&paths, &m("2.0.0")), Ok(true));
    }

    #[test]
    fn an_address_keeps_its_branch() {
        for (s, want) in [
            ("nova/mods", "nova/mods"),
            ("nova/mods/a/b", "nova/mods/a/b"),
            (
                "https://github.com/nova/mods/tree/dev/a",
                "github.com/nova/mods/tree/dev/a",
            ),
            (
                "https://github.com/nova/mods/tree/dev",
                "github.com/nova/mods/tree/dev",
            ),
        ] {
            let (p, b) = parse_address(s).unwrap();
            assert_eq!(address(&p, b.as_deref()), want);
            assert_eq!(parse_address(want).unwrap(), (p, b));
        }
    }

    #[test]
    fn a_plugin_cannot_take_over_another_ones_id() {
        let (_t, paths) = home();
        let f = |v| fetched("clock", v, "");
        place_plugin(&paths, &f("1.0.0"), at("nova/clock")).unwrap();
        let e = place_plugin(&paths, &f("9.0.0"), at("evil/clock")).unwrap_err();
        assert!(e.contains("github.com/nova/clock"), "{e}");
        // Nor one that came with Stellar, or was added by hand.
        forget(&paths, "plugin:clock");
        assert!(place_plugin(&paths, &f("9.0.0"), at("evil/clock")).is_err());
        assert!(place_plugin(&paths, &f("2.0.0"), at(HOME)).is_ok());
    }

    #[test]
    fn a_plugin_that_comes_with_stellar_installs_without_the_network() {
        let (_t, paths) = home();
        std::fs::create_dir_all(dir(&paths)).unwrap();
        let c = Catalogue {
            fetched_at: now(),
            source: "github".into(),
            plugins: parse(SHIPPED).unwrap(),
        };
        std::fs::write(
            dir(&paths).join("plugins.json"),
            serde_json::to_string(&c).unwrap(),
        )
        .unwrap();
        let shelf = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/plugins");
        let got = install_from(&paths, "faceit-stats", Some(&shelf)).unwrap();
        assert_eq!(got.id, "plugin:faceit-stats");
        // Elsewhere it can't be had: the repository's copy has no key.
        let (_t, bare) = home();
        std::fs::create_dir_all(dir(&bare)).unwrap();
        std::fs::copy(
            dir(&paths).join("plugins.json"),
            dir(&bare).join("plugins.json"),
        )
        .unwrap();
        let e = install_from(&bare, "faceit-stats", None).unwrap_err();
        assert!(e.contains("comes with Stellar's installer"), "{e}");
        let v = view(&paths, false);
        let faceit = v["plugins"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["id"] == "faceit-stats")
            .unwrap();
        assert_eq!(
            (&faceit["update"], &faceit["installed"]["version"]),
            (&json!(false), &json!(got.version))
        );
        assert_eq!(v["added"], json!([]));
    }

    #[test]
    fn a_theme_is_not_a_plugin() {
        let e = read_manifest("manifest = 1\nid = \"frost\"\nkind = \"theme\"\nname = \"Frost\"\nversion = \"1.0.0\"\n[[inject]]\ntargets = [\"*\"]\ncss = [\"a.css\"]\n").unwrap_err();
        assert!(e.contains("is a theme"), "{e}");
    }
}
