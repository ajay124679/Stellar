//! Answers `https://millennium.host/v1/themes/<folder>/<path>` for the
//! Millennium themes that are switched on, from their folders, the way
//! Millennium serves them. Steam's windows then link a theme's stylesheets,
//! fonts and scripts by URL and the browser loads each once.
//!
//! Only files inside an enabled theme's own folder are served, and only to
//! Steam windows Stellar is attached to (CDP `Fetch`; nothing listens on the
//! network).

use std::collections::{BTreeMap, HashMap};
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::sync::RwLock;

use stellar_core::{Asset, AssetSource};
use stellar_loader::{Config, Library};

/// The largest file served (a theme's video, say).
const MAX_FILE: u64 = 64 * 1024 * 1024;

#[derive(Debug, Clone)]
struct Served {
    root: PathBuf,
    generated: BTreeMap<String, String>,
}

/// The enabled Millennium themes' folders, by the names they're served at.
#[derive(Debug, Default)]
pub struct ThemeFiles {
    themes: RwLock<HashMap<String, Served>>,
}

impl ThemeFiles {
    /// Serve exactly the Millennium themes `cfg` has switched on.
    pub fn update(&self, lib: &Library, cfg: &Config) {
        let mut next = HashMap::new();
        for id in &cfg.enabled {
            let Some(m) = lib.get(id).and_then(|p| p.millennium.as_ref()) else {
                continue;
            };
            let served = Served {
                root: m.root.clone(),
                generated: m.generated.clone(),
            };
            // Themes refer to their own files by folder name or skin name.
            next.entry(m.name.clone()).or_insert_with(|| served.clone());
            next.insert(m.folder.clone(), served);
        }
        if let Ok(mut t) = self.themes.write() {
            *t = next;
        }
    }

    fn lookup(&self, folder: &str) -> Option<Served> {
        self.themes.read().ok()?.get(folder).cloned()
    }
}

impl AssetSource for ThemeFiles {
    fn patterns(&self) -> Vec<String> {
        vec![format!("{}*", stellar_loader::millennium::HOST)]
    }

    fn probe_url(&self) -> Option<String> {
        // A leading dot: never a theme folder's name (those are refused).
        Some(format!(
            "{}.stellar-probe.css",
            stellar_loader::millennium::HOST
        ))
    }

    fn get(&self, url: &str, if_none_match: Option<&str>) -> Asset {
        let Some(rest) = url.strip_prefix(stellar_loader::millennium::HOST) else {
            return Asset::not_found();
        };
        let rest = rest.split(['?', '#']).next().unwrap_or_default();
        let mut segments = rest.split('/');
        let Some(folder) = segments.next().and_then(decode) else {
            return Asset::not_found();
        };
        let Some(theme) = self.lookup(&folder) else {
            return Asset::not_found();
        };
        let mut parts: Vec<String> = Vec::new();
        let mut versioned = false;
        for (i, seg) in segments.enumerate() {
            // `~r<rev>/` right after the folder: a cache-busting version.
            if i == 0 && seg.starts_with("~r") {
                versioned = true;
                continue;
            }
            let Some(seg) = decode(seg) else {
                return Asset::not_found();
            };
            if seg.is_empty() || seg == "." || seg == ".." || seg.contains(['/', '\\', ':', '\0']) {
                return Asset::not_found();
            }
            parts.push(seg);
        }
        let rel = parts.join("/");
        let body = match theme.generated.get(&rel) {
            Some(text) => text.clone().into_bytes(),
            None => match read_inside(&theme.root, &parts) {
                Some(b) => b,
                None => return Asset::not_found(),
            },
        };
        let mut h = std::collections::hash_map::DefaultHasher::new();
        body.hash(&mut h);
        let etag = format!("\"{:016x}\"", h.finish());
        let cache = if versioned {
            "public, max-age=31536000, immutable"
        } else {
            ""
        };
        if if_none_match.is_some_and(|v| v.split(',').any(|t| t.trim() == etag)) {
            return Asset {
                status: 304,
                mime: "",
                body: Vec::new(),
                etag: Some(etag),
                cache,
            };
        }
        Asset {
            status: 200,
            mime: mime_for(&rel),
            body,
            etag: Some(etag),
            cache,
        }
    }
}

/// Read `root/parts…`, refusing anything that resolves outside `root`
/// (symlinks included), isn't a file, or is too big.
fn read_inside(root: &std::path::Path, parts: &[String]) -> Option<Vec<u8>> {
    let mut path = root.to_path_buf();
    for p in parts {
        path.push(p);
    }
    let real = path.canonicalize().ok()?;
    if !real.starts_with(root) {
        return None;
    }
    let meta = real.metadata().ok()?;
    if !meta.is_file() || meta.len() > MAX_FILE {
        return None;
    }
    std::fs::read(real).ok()
}

/// Percent-decode one URL path segment; `None` if it isn't valid UTF-8.
fn decode(seg: &str) -> Option<String> {
    let b = seg.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            let hex = std::str::from_utf8(&b[i + 1..i + 3]).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn mime_for(path: &str) -> &'static str {
    let ext = path
        .rsplit('.')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    match ext.as_str() {
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "json" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "mp4" | "m4s" => "video/mp4",
        "webm" => "video/webm",
        "m3u8" => "application/vnd.apple.mpegurl",
        "ts" => "video/mp2t",
        "mp3" => "audio/mpeg",
        "ogg" => "audio/ogg",
        "wav" => "audio/wav",
        "txt" | "md" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn served(dir: &std::path::Path) -> ThemeFiles {
        let t = ThemeFiles::default();
        let s = Served {
            root: dir.canonicalize().unwrap(),
            generated: BTreeMap::from([("millennium-options.css".into(), ":root{--x:1}".into())]),
        };
        t.themes.write().unwrap().insert("Moon Dust".into(), s);
        t
    }

    #[test]
    fn serves_files_versioned_and_not_with_validators() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("fonts")).unwrap();
        std::fs::write(dir.path().join("main.css"), "a{}").unwrap();
        std::fs::write(dir.path().join("fonts/x.woff2"), [1u8, 2, 3]).unwrap();
        let t = served(dir.path());
        let base = "https://millennium.host/v1/themes/Moon%20Dust/";

        let a = t.get(&format!("{base}main.css"), None);
        assert_eq!(
            (a.status, a.mime, a.body.as_slice()),
            (200, "text/css; charset=utf-8", &b"a{}"[..])
        );
        assert_eq!(a.cache, "", "unversioned: revalidate");
        let again = t.get(&format!("{base}main.css?x=1"), a.etag.as_deref());
        assert_eq!((again.status, again.body.len()), (304, 0));

        let f = t.get(&format!("{base}~r1234/fonts/x.woff2"), None);
        assert_eq!((f.status, f.mime), (200, "font/woff2"));
        assert!(f.cache.contains("immutable"), "versioned: cache for good");

        let g = t.get(&format!("{base}~rabc/millennium-options.css"), None);
        assert_eq!(g.body, b":root{--x:1}");
    }

    #[test]
    fn refuses_anything_outside_the_theme() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("main.css"), "a{}").unwrap();
        let outside = tempfile::NamedTempFile::new_in(dir.path().parent().unwrap()).unwrap();
        let name = outside
            .path()
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        let t = served(dir.path());
        let base = "https://millennium.host/v1/themes/Moon%20Dust/";
        for bad in [
            format!("{base}../{name}"),
            format!("{base}%2e%2e/{name}"),
            format!("{base}..%2f{name}"),
            format!("{base}sub/..%5c..%5c{name}"),
            format!("{base}C:%5cWindows%5cwin.ini"),
            base.to_string(),
            "https://millennium.host/v1/themes/Other/main.css".into(),
            "https://evil.example/v1/themes/Moon%20Dust/main.css".into(),
        ] {
            assert_eq!(t.get(&bad, None).status, 404, "{bad}");
        }
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(outside.path(), dir.path().join("link.css")).unwrap();
            assert_eq!(
                t.get(&format!("{base}link.css"), None).status,
                404,
                "symlink out"
            );
        }
    }

    #[test]
    fn serves_only_enabled_millennium_themes() {
        let t = ThemeFiles::default();
        t.update(&Library::default(), &Config::default());
        assert!(t.themes.read().unwrap().is_empty());
        assert_eq!(
            t.patterns(),
            vec!["https://millennium.host/v1/themes/*".to_owned()]
        );
    }
}
