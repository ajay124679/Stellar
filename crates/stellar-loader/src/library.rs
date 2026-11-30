//! Scanning package directories.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Serialize;
use stellar_manifest::{FILE_NAME, Kind, Manifest, Warning};

use crate::Config;
use crate::paths::Paths;

/// Per-file size cap. Real themes are tens of KiB.
pub(crate) const MAX_FILE: u64 = 2 * 1024 * 1024;
/// Per-package cap across all files.
// Bundled stylesheets count in full (fonts included), and a full theme can
// have one per window type; each window only receives its own.
const MAX_PACKAGE: u64 = 32 * 1024 * 1024;

/// A valid package with its files read into memory.
#[derive(Debug, Clone, Serialize)]
pub struct Package {
    pub manifest: Manifest,
    pub dir: PathBuf,
    /// Relative path (as written in the manifest) → contents.
    #[serde(skip)]
    pub files: BTreeMap<String, String>,
    pub warnings: Vec<Warning>,
    /// Set for a Millennium theme: what Steam's windows load from
    /// `https://millennium.host/v1/themes/<folder>/`.
    #[serde(skip)]
    pub millennium: Option<MillenniumTheme>,
}

/// A Millennium theme as Steam's windows load it, by URL.
#[derive(Debug, Clone)]
pub struct MillenniumTheme {
    /// Its folder's name: the `<folder>` in its address.
    pub folder: String,
    /// Its `skin.json` name, also answered at `…/themes/<name>/` because
    /// themes refer to their own files by it (a downloaded folder is often
    /// called `<name>-main`).
    pub name: String,
    /// The folder, resolved.
    pub root: PathBuf,
    pub patches: Vec<crate::millennium::Patch>,
    /// Files made by Stellar rather than read from the folder.
    pub generated: BTreeMap<String, String>,
    /// Changes whenever a file in the folder does: windows load the theme
    /// from `…/<folder>/~r<rev>/`, so browsers can cache it for good and
    /// still see edits.
    pub rev: String,
    /// Its options, with what's chosen now (the settings panel).
    pub options: Vec<crate::millennium::ThemeOption>,
}

impl MillenniumTheme {
    /// Whether any patch has scripts.
    pub fn has_scripts(&self) -> bool {
        self.patches.iter().any(|p| !p.js.is_empty())
    }
}

impl Package {
    pub fn qualified_id(&self) -> String {
        self.manifest.qualified_id()
    }
}

/// A directory that looked like a package but could not be loaded.
#[derive(Debug, Clone, Serialize)]
pub struct LoadError {
    pub dir: PathBuf,
    pub kind: Kind,
    pub message: String,
}

/// Everything found under `themes/` and `plugins/`.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Library {
    pub packages: Vec<Package>,
    pub errors: Vec<LoadError>,
}

/// The package folder for an entry in `themes/` or `plugins/`.
///
/// Usually that's the entry itself. One extra level is accepted for the
/// shape Windows' "Extract All" gives a GitHub download: `frost-main/` holding
/// only `frost-main/` with the `stellar.toml`. Nothing deeper is searched.
fn package_dir(dir: &std::path::Path) -> Option<PathBuf> {
    let is_package = |d: &std::path::Path| {
        d.join(FILE_NAME).is_file() || d.join(crate::millennium::SKIN).is_file()
    };
    if is_package(dir) {
        return Some(dir.to_path_buf());
    }
    let mut subdirs = std::fs::read_dir(dir).ok()?.flatten().filter(|e| {
        let name = e.file_name();
        let name = name.to_string_lossy();
        // Ignore hidden folders and macOS's zip metadata.
        e.path().is_dir() && !name.starts_with('.') && name != "__MACOSX"
    });
    let only = subdirs.next()?.path();
    (subdirs.next().is_none() && is_package(&only)).then_some(only)
}

impl Library {
    /// Scan both directories. Never fails as a whole: broken packages are
    /// listed in `errors` and the rest load normally.
    pub fn scan(paths: &Paths, steam_profile: &str) -> Library {
        Self::scan_with(paths, steam_profile, &crate::millennium::Chosen::new())
    }

    /// [`Library::scan`], applying the Millennium theme options chosen in
    /// `config.toml`.
    pub fn scan_with(
        paths: &Paths,
        steam_profile: &str,
        chosen: &crate::millennium::Chosen,
    ) -> Library {
        let version = semver::Version::parse(env!("CARGO_PKG_VERSION"))
            .unwrap_or(semver::Version::new(0, 0, 0));
        let mut lib = Library::default();
        for (kind, dir) in [
            (Kind::Theme, paths.themes()),
            (Kind::Plugin, paths.plugins()),
        ] {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            let mut dirs: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_dir())
                .collect();
            dirs.sort();
            for dir in dirs {
                let Some(pkg_dir) = package_dir(&dir) else {
                    continue;
                };
                let taken = |lib: &Library, p: &Package| {
                    lib.packages
                        .iter()
                        .any(|q| q.qualified_id() == p.qualified_id())
                };
                let loaded = load_package(&pkg_dir, kind, &version, steam_profile, chosen, None)
                    .map(|pkg| {
                        // Two Millennium themes with one name (forks of the
                        // same theme): the second is told apart by its folder.
                        let folder = dir
                            .file_name()
                            .and_then(|f| crate::millennium::slug(&f.to_string_lossy()));
                        match (&pkg.millennium, folder) {
                            (Some(_), Some(folder)) if taken(&lib, &pkg) => {
                                let alt = format!("{}-{folder}", pkg.manifest.id);
                                load_package(
                                    &pkg_dir,
                                    kind,
                                    &version,
                                    steam_profile,
                                    chosen,
                                    Some(&alt),
                                )
                                .unwrap_or(pkg)
                            }
                            _ => pkg,
                        }
                    });
                match loaded {
                    Ok(pkg) => {
                        let qid = pkg.qualified_id();
                        if lib.packages.iter().any(|p| p.qualified_id() == qid) {
                            lib.errors.push(LoadError {
                                dir: pkg_dir,
                                kind,
                                message: format!("duplicate id `{qid}`; this copy is ignored"),
                            });
                        } else {
                            lib.packages.push(pkg);
                        }
                    }
                    Err(message) => lib.errors.push(LoadError {
                        dir: pkg_dir,
                        kind,
                        message,
                    }),
                }
            }
        }
        // A theme that extends another needs it installed.
        let missing: Vec<(usize, String)> = lib
            .packages
            .iter()
            .enumerate()
            .filter_map(|(i, p)| {
                let base = p.manifest.extends.as_ref()?;
                if p.manifest.kind != Kind::Theme {
                    return None;
                }
                match lib.get(&format!("theme:{base}")) {
                    Some(b) if b.manifest.extends.is_some() => Some((
                        i,
                        format!("builds on `{base}`, which itself builds on another theme; only one level is supported, so only this theme's own CSS applies"),
                    )),
                    Some(_) => None,
                    None => Some((
                        i,
                        format!("builds on the `{base}` theme, which isn't installed; only this theme's own CSS applies until it is"),
                    )),
                }
            })
            .collect();
        for (i, message) in missing {
            lib.packages[i].warnings.push(Warning(message));
        }
        lib
    }

    pub fn get(&self, qualified_id: &str) -> Option<&Package> {
        self.packages
            .iter()
            .find(|p| p.qualified_id() == qualified_id)
    }

    /// Turn a package on or off in `cfg`. Turning on a full (`exclusive`)
    /// theme turns every other full theme off. Returns the ids that changed,
    /// the one asked for first.
    pub fn set_enabled(&self, cfg: &mut Config, qualified_id: &str, on: bool) -> Vec<String> {
        let mut changed = Vec::new();
        if cfg.set_enabled(qualified_id, on) {
            changed.push(qualified_id.to_owned());
        }
        if on && self.get(qualified_id).is_some_and(|p| p.manifest.exclusive) {
            let others: Vec<String> = cfg
                .enabled
                .iter()
                .filter(|id| *id != qualified_id)
                .filter(|id| self.get(id).is_some_and(|p| p.manifest.exclusive))
                .cloned()
                .collect();
            for id in others {
                cfg.set_enabled(&id, false);
                changed.push(id);
            }
        }
        changed
    }

    /// Accepts `theme:x`, `plugin:x`, or a bare `x` when unambiguous.
    pub fn resolve(&self, id: &str) -> Result<&Package, String> {
        if let Some(p) = self.get(id) {
            return Ok(p);
        }
        let matches: Vec<&Package> = self
            .packages
            .iter()
            .filter(|p| p.manifest.id == id)
            .collect();
        match matches.as_slice() {
            [one] => Ok(one),
            [] => Err(format!("no installed theme or plugin called `{id}`")),
            _ => Err(format!(
                "`{id}` is ambiguous; use theme:{id} or plugin:{id}"
            )),
        }
    }
}

/// Whether CSS loads anything from a web address (`url(https://…)` or an
/// `@import` of one).
fn fetches_remote(css: &str) -> bool {
    let lower = css.to_ascii_lowercase();
    [
        "url(http",
        "url(\"http",
        "url('http",
        "url(//",
        "url(\"//",
        "@import \"http",
        "@import 'http",
    ]
    .iter()
    .any(|p| lower.contains(p))
}

/// A short fingerprint of a folder's files (names, sizes and modification
/// times), of `generated` and of the options chosen, so it changes when any
/// of them does. Windows keep a theme's links while it's unchanged.
fn folder_rev(root: &Path, generated: &[(String, String)], picks: &[(&str, &str)]) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    generated.hash(&mut h);
    picks.hash(&mut h);
    let mut stack = vec![root.to_path_buf()];
    let mut seen = 0usize;
    let mut entries: Vec<(String, u64, u128)> = Vec::new();
    while let Some(dir) = stack.pop() {
        let Ok(list) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in list.flatten() {
            seen += 1;
            if seen > 50_000 {
                break;
            }
            let name = e.file_name().to_string_lossy().into_owned();
            let Ok(meta) = e.metadata() else { continue };
            if meta.is_dir() {
                if !name.starts_with('.') && name != "node_modules" {
                    stack.push(e.path());
                }
            } else {
                let rel = e
                    .path()
                    .strip_prefix(root)
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or(name);
                let modified = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map_or(0, |d| d.as_nanos());
                entries.push((rel, meta.len(), modified));
            }
        }
    }
    entries.sort();
    entries.hash(&mut h);
    format!("{:08x}", h.finish() as u32)
}

fn load_package(
    dir: &Path,
    expected: Kind,
    version: &semver::Version,
    profile: &str,
    chosen: &crate::millennium::Chosen,
    id: Option<&str>,
) -> Result<Package, String> {
    // A Millennium theme (skin.json, no stellar.toml) is read as a full theme.
    let millennium = expected == Kind::Theme
        && !dir.join(FILE_NAME).is_file()
        && dir.join(crate::millennium::SKIN).is_file();
    let mut options = Vec::new();
    let (text, mut notes, generated, patches) = if millennium {
        let c = crate::millennium::manifest_as(dir, chosen, id)?;
        options = c.options;
        (c.manifest, c.notes, c.generated, Some(c.patches))
    } else {
        let text = std::fs::read_to_string(dir.join(FILE_NAME))
            .map_err(|e| format!("cannot read {FILE_NAME}: {e}"))?;
        (text, Vec::new(), Vec::new(), None)
    };
    let manifest = Manifest::parse(&text).map_err(|e| e.to_string())?;
    if manifest.kind != expected {
        return Err(format!(
            "declares kind = \"{}\" but lives in {}s/; move it or fix the manifest",
            manifest.kind, expected
        ));
    }

    let root = dir
        .canonicalize()
        .map_err(|e| format!("cannot resolve package directory: {e}"))?;
    let mut files = BTreeMap::new();
    let mut bundle_warnings = Vec::new();
    let mut total = 0u64;
    for (name, css) in &generated {
        files.insert(name.clone(), css.clone());
    }
    // A Millennium theme's windows load its files by URL, straight from the
    // folder. Only Steam's web pages get CSS inline, so only that is read now.
    let wanted: Vec<&str> = if millennium {
        manifest
            .inject
            .iter()
            .filter(|b| crate::compile::web_only(&b.targets))
            .flat_map(|b| b.css.iter().map(String::as_str))
            .collect()
    } else {
        manifest.files().collect()
    };
    for rel in wanted {
        if files.contains_key(rel) {
            continue;
        }
        let path = root.join(rel);
        // Resolve symlinks and refuse anything that leaves the package.
        let real = path.canonicalize().map_err(|e| format!("`{rel}`: {e}"))?;
        if !real.starts_with(&root) {
            return Err(format!("`{rel}` resolves outside the package directory"));
        }
        let len = real.metadata().map_err(|e| format!("`{rel}`: {e}"))?.len();
        if len > MAX_FILE {
            return Err(format!("`{rel}` is {len} bytes; the limit is {MAX_FILE}"));
        }
        total += len;
        if total > MAX_PACKAGE {
            return Err(format!("package files exceed {MAX_PACKAGE} bytes in total"));
        }
        let content = std::fs::read_to_string(&real).map_err(|e| format!("`{rel}`: {e}"))?;
        // Stylesheets are injected as text: pull in their imports, images
        // and fonts now, while their paths still mean something.
        let content = if rel.to_ascii_lowercase().ends_with(".css") {
            let b = crate::bundle::bundle_css_cached(&root, rel, &content)?;
            for m in b.missing {
                bundle_warnings.push(Warning(format!(
                    "`{rel}` refers to `{m}`, which isn't in the package"
                )));
            }
            let css = b.css;
            total += css.len() as u64 - len.min(css.len() as u64);
            if total > MAX_PACKAGE {
                return Err(format!("package files exceed {MAX_PACKAGE} bytes in total"));
            }
            css
        } else {
            content
        };
        files.insert(rel.to_owned(), content);
    }

    let mut warnings = manifest.warnings(version, profile);
    if millennium {
        // Its main-world permission is for its scripts, which Stellar runs.
        warnings.retain(|w| !w.0.contains("themes run no code"));
    }
    warnings.extend(bundle_warnings);
    warnings.extend(notes.drain(..).map(Warning));

    let millennium = patches.map(|patches| MillenniumTheme {
        folder: root
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        name: manifest.name.clone(),
        root: root.clone(),
        patches,
        rev: folder_rev(
            &root,
            &generated,
            &options
                .iter()
                .map(|o| (o.name.as_str(), o.current.as_str()))
                .collect::<Vec<_>>(),
        ),
        generated: generated.into_iter().collect(),
        options,
    });
    // A theme on signed-in web pages is fine as long as its CSS doesn't
    // fetch from the internet (which could reveal what you browse there).
    if manifest.kind == Kind::Theme
        && manifest.reaches_web()
        && files.values().any(|css| fetches_remote(css))
    {
        warnings.push(Warning(
            "styles Steam's signed-in store and community pages and loads files from the internet there".into(),
        ));
    }
    Ok(Package {
        millennium,
        manifest,
        dir: dir.to_path_buf(),
        files,
        warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_millennium_themes_with_one_name_both_load() {
        let home = tempfile::tempdir().unwrap();
        let paths = Paths::new(home.path());
        paths.ensure().unwrap();
        for folder in ["Blades", "Blades-Fork"] {
            let d = paths.themes().join(folder);
            std::fs::create_dir_all(&d).unwrap();
            std::fs::write(
                d.join("skin.json"),
                r#"{"name": "Blades", "Patches": [{"MatchRegexString": ".*", "TargetCss": "a.css"}]}"#,
            )
            .unwrap();
            std::fs::write(d.join("a.css"), "html{}").unwrap();
        }
        let lib = Library::scan(&paths, "default");
        assert!(lib.errors.is_empty(), "{:?}", lib.errors);
        assert!(lib.get("theme:blades").is_some());
        assert!(lib.get("theme:blades-blades-fork").is_some());
    }
}
