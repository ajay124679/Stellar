//! Turning a theme's stylesheet into one self-contained piece of CSS.
//!
//! Stellar injects CSS as text, so a stylesheet's relative references would
//! resolve against Steam's page, not the theme's folder. When a theme is
//! loaded, its CSS is bundled:
//!
//! * `@import "./part.css";` (or `url(...)`) of a file inside the package is
//!   replaced by that file's (bundled) contents, wrapped in `@media` when
//!   the import names a media query;
//! * `url(...)` of an image or font inside the package becomes a `data:`
//!   URL;
//! * comments are dropped.
//!
//! Remote URLs are left alone, and so is a reference to a file that doesn't
//! exist (it's reported, and the browser ignores it, as it would anyway).
//! Nothing outside the package directory is
//! ever read (paths are resolved and checked), every file is size-limited,
//! and import cycles and runaway nesting are refused. This is what lets
//! larger themes, including ones ported from other theming tools, be split
//! across files the way their authors wrote them.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// Largest single imported stylesheet or asset.
const MAX_PART: u64 = 2 * 1024 * 1024;
/// Largest bundle, after inlining.
pub const MAX_BUNDLE: usize = 12 * 1024 * 1024;
const MAX_DEPTH: usize = 16;

/// A bundled stylesheet.
#[derive(Debug)]
pub struct Bundle {
    pub css: String,
    /// Local references to files that don't exist, left as written.
    pub missing: Vec<String>,
}

/// A file a bundle was built from, as it was then.
type Stamp = (PathBuf, u64, Option<std::time::SystemTime>);

fn stamp(path: &Path) -> Stamp {
    let m = path.metadata().ok();
    (
        path.to_path_buf(),
        m.as_ref().map(|m| m.len()).unwrap_or(u64::MAX),
        m.and_then(|m| m.modified().ok()),
    )
}

/// [`bundle_css`], reusing the last bundle of the same stylesheet while none
/// of the files it was built from (imports, fonts, images) has changed. A
/// theme with megabytes of fonts isn't re-encoded on every rescan.
pub fn bundle_css_cached(root: &Path, rel: &str, text: &str) -> Result<Bundle, String> {
    use std::collections::HashMap;
    use std::hash::{Hash, Hasher};
    use std::sync::{Mutex, OnceLock};
    struct Entry {
        text_hash: u64,
        deps: Vec<Stamp>,
        css: String,
        missing: Vec<String>,
    }
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, Entry>>> = OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    let key = root.join(rel);
    let mut h = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut h);
    let text_hash = h.finish();
    if let Ok(c) = cache.lock()
        && let Some(e) = c.get(&key)
        && e.text_hash == text_hash
        && e.deps.iter().all(|d| stamp(&d.0) == *d)
    {
        return Ok(Bundle {
            css: e.css.clone(),
            missing: e.missing.clone(),
        });
    }
    let mut b = Bundler {
        root,
        stack: BTreeSet::new(),
        read: Vec::new(),
        missing: Vec::new(),
    };
    let built = bundle_with(&mut b, root, rel, text)?;
    // A file it refers to that's missing may turn up: build it again then.
    if !built.missing.is_empty() {
        return Ok(built);
    }
    if let Ok(mut c) = cache.lock() {
        // Bounded: a handful of themes' stylesheets in practice.
        if c.values().map(|e| e.css.len()).sum::<usize>() > 96 << 20 {
            c.clear();
        }
        c.insert(
            key,
            Entry {
                text_hash,
                deps: b.read.iter().map(|r| stamp(&root.join(r))).collect(),
                css: built.css.clone(),
                missing: built.missing.clone(),
            },
        );
    }
    Ok(built)
}

/// Bundle the stylesheet `rel` (already read as `text`) of the package at
/// `root` (canonical).
#[cfg(test)]
pub fn bundle_css(root: &Path, rel: &str, text: &str) -> Result<Bundle, String> {
    let mut b = Bundler {
        root,
        stack: BTreeSet::new(),
        read: Vec::new(),
        missing: Vec::new(),
    };
    bundle_with(&mut b, root, rel, text)
}

fn bundle_with(b: &mut Bundler<'_>, root: &Path, rel: &str, text: &str) -> Result<Bundle, String> {
    let file = root.join(rel);
    let css = merge_font_faces(&b.bundle(&file, text, 0)?);
    if css.len() > MAX_BUNDLE {
        return Err(format!(
            "`{rel}` bundles to {} bytes; the limit is {MAX_BUNDLE}",
            css.len()
        ));
    }
    Ok(Bundle {
        css,
        missing: std::mem::take(&mut b.missing),
    })
}

struct Bundler<'a> {
    root: &'a Path,
    /// Files being bundled right now, for cycle detection.
    stack: BTreeSet<PathBuf>,
    read: Vec<String>,
    missing: Vec<String>,
}

impl Bundler<'_> {
    fn bundle(&mut self, file: &Path, text: &str, depth: usize) -> Result<String, String> {
        if depth > MAX_DEPTH {
            return Err("stylesheets are nested too deeply".into());
        }
        let dir = file.parent().unwrap_or(self.root).to_path_buf();
        self.stack.insert(file.to_path_buf());
        let css = strip_comments(text);
        let mut out = String::with_capacity(css.len());
        let bytes = css.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            let rest = &css[i..];
            match bytes[i] {
                b'"' | b'\'' => {
                    let end = string_end(rest);
                    out.push_str(&rest[..end]);
                    i += end;
                }
                b'@' if starts_with_ci(rest, "@import") => {
                    let end = rest.find(';').map_or(rest.len(), |e| e + 1);
                    let stmt = &rest[..end];
                    out.push_str(&self.import(&dir, stmt, depth)?);
                    i += end;
                }
                b'u' | b'U' if starts_with_ci(rest, "url(") && !prev_is_ident(&css, i) => {
                    let (target, end) = url_arg(rest);
                    out.push_str(&self.asset(&dir, &rest[..end], target.trim())?);
                    i += end;
                }
                _ => {
                    let ch = rest.chars().next().unwrap_or(' ');
                    out.push(ch);
                    i += ch.len_utf8();
                }
            }
        }
        self.stack.remove(file);
        Ok(out)
    }

    /// One `@import …;` statement: inlined when it names a package file.
    fn import(&mut self, dir: &Path, stmt: &str, depth: usize) -> Result<String, String> {
        let body = stmt["@import".len()..].trim().trim_end_matches(';').trim();
        let (target, rest) = if starts_with_ci(body, "url(") {
            let (t, end) = url_arg(body);
            (
                t.trim().trim_matches(['"', '\'']).to_owned(),
                body[end..].trim(),
            )
        } else if body.starts_with(['"', '\'']) {
            let end = string_end(body);
            (
                body[1..end.saturating_sub(1)].to_owned(),
                body[end..].trim(),
            )
        } else {
            return Ok(stmt.to_owned());
        };
        if !is_local(&target) {
            return Ok(stmt.to_owned());
        }
        let Some(path) = self.resolve(dir, &target)? else {
            return Ok(stmt.to_owned());
        };
        if self.stack.contains(&path) {
            return Err(format!("`{target}` imports itself"));
        }
        let text = self.read_text(&path, &target)?;
        let inner = self.bundle(&path, &text, depth + 1)?;
        Ok(if rest.is_empty() {
            inner
        } else {
            format!("@media {rest} {{\n{inner}\n}}")
        })
    }

    /// One `url(…)`: a package image or font becomes a data URL.
    fn asset(&mut self, dir: &Path, original: &str, raw: &str) -> Result<String, String> {
        let target = raw.trim_matches(['"', '\'']);
        if !is_local(target) {
            return Ok(original.to_owned());
        }
        // Fragments (`icons.svg#gear`) and queries don't change the file.
        let file_part = target.split(['#', '?']).next().unwrap_or(target);
        let Some(mime) = mime_for(file_part) else {
            return Ok(original.to_owned());
        };
        let Some(path) = self.resolve(dir, file_part)? else {
            return Ok(original.to_owned());
        };
        let len = path
            .metadata()
            .map_err(|e| format!("`{target}`: {e}"))?
            .len();
        if len > MAX_PART {
            return Err(format!(
                "`{target}` is {len} bytes; the limit is {MAX_PART}"
            ));
        }
        let bytes = std::fs::read(&path).map_err(|e| format!("`{target}`: {e}"))?;
        self.note(&path);
        Ok(format!("url(\"data:{mime};base64,{}\")", base64(&bytes)))
    }

    /// The package file `target` names, `None` (and noted) if it doesn't
    /// exist, an error if it would leave the package.
    fn resolve(&mut self, dir: &Path, target: &str) -> Result<Option<PathBuf>, String> {
        let joined = dir.join(target);
        // Refuse escapes even when the target doesn't exist.
        let lexical = normalize(&joined);
        if !lexical.starts_with(self.root) {
            return Err(format!("`{target}` resolves outside the package directory"));
        }
        let Ok(real) = joined.canonicalize() else {
            if !self.missing.iter().any(|m| m == target) {
                self.missing.push(target.to_owned());
            }
            return Ok(None);
        };
        if !real.starts_with(self.root) {
            return Err(format!("`{target}` resolves outside the package directory"));
        }
        Ok(Some(real))
    }

    fn read_text(&mut self, path: &Path, target: &str) -> Result<String, String> {
        let len = path
            .metadata()
            .map_err(|e| format!("`{target}`: {e}"))?
            .len();
        if len > MAX_PART {
            return Err(format!(
                "`{target}` is {len} bytes; the limit is {MAX_PART}"
            ));
        }
        let text = std::fs::read_to_string(path).map_err(|e| format!("`{target}`: {e}"))?;
        self.note(path);
        Ok(text.trim_start_matches('\u{feff}').to_owned())
    }

    fn note(&mut self, path: &Path) {
        if let Ok(rel) = path.strip_prefix(self.root) {
            let rel = rel.to_string_lossy().replace('\\', "/");
            if !self.read.contains(&rel) {
                self.read.push(rel);
            }
        }
    }
}

/// Merge `@font-face` rules that differ only in `font-weight` and point at
/// the same file. Themes often declare one variable font once per weight;
/// inlined, that would repeat the whole font each time. One rule with the
/// weight range covers the same text with one copy.
fn merge_font_faces(css: &str) -> String {
    struct Face {
        start: usize,
        end: usize,
        key: Vec<String>,
        weights: Vec<u32>,
        has_weight: bool,
        decls: Vec<String>,
    }
    let lower = css.to_ascii_lowercase();
    let mut faces: Vec<Face> = Vec::new();
    let mut from = 0;
    while let Some(at) = lower[from..].find("@font-face") {
        let start = from + at;
        let Some(open) = css[start..].find('{').map(|o| start + o) else {
            break;
        };
        // Bodies hold no braces outside strings; skip over strings anyway.
        let b = css.as_bytes();
        let mut i = open + 1;
        while i < b.len() && b[i] != b'}' {
            if b[i] == b'"' || b[i] == b'\'' {
                i += string_end(&css[i..]);
            } else {
                i += 1;
            }
        }
        let end = (i + 1).min(css.len());
        let decls = split_decls(&css[open + 1..end.saturating_sub(1)]);
        let mut key = Vec::new();
        let mut weights = Vec::new();
        let mut has_weight = false;
        for d in &decls {
            let (name, value) = d.split_once(':').unwrap_or((d, ""));
            let name = name.trim().to_ascii_lowercase();
            if name == "font-weight" {
                has_weight = true;
                for w in value.split_whitespace() {
                    weights.push(match w {
                        "normal" => 400,
                        "bold" => 700,
                        n => n.parse().unwrap_or(400),
                    });
                }
            } else {
                key.push(format!("{name}:{}", value.trim()));
            }
        }
        key.sort();
        faces.push(Face {
            start,
            end,
            key,
            weights,
            has_weight,
            decls,
        });
        from = end;
    }
    // Group duplicates under the first of each.
    let mut keep: Vec<(usize, Vec<u32>)> = Vec::new(); // (face index, weights)
    let mut drop = vec![false; faces.len()];
    for (i, f) in faces.iter().enumerate() {
        let weights = if f.has_weight {
            f.weights.clone()
        } else {
            vec![400]
        };
        match keep.iter_mut().find(|(k, _)| faces[*k].key == f.key) {
            Some((_, w)) => {
                w.extend(weights);
                drop[i] = true;
            }
            None => keep.push((i, weights)),
        }
    }
    if !drop.contains(&true) {
        return css.to_owned();
    }
    let mut out = String::with_capacity(css.len());
    let mut last = 0;
    for (i, f) in faces.iter().enumerate() {
        out.push_str(&css[last..f.start]);
        last = f.end;
        if drop[i] {
            continue;
        }
        let w = &keep
            .iter()
            .find(|(k, _)| *k == i)
            .map(|(_, w)| w.clone())
            .unwrap_or_default();
        let merged = keep.iter().any(|(k, _)| *k == i)
            && faces
                .iter()
                .enumerate()
                .any(|(j, g)| drop[j] && g.key == f.key);
        if !merged {
            out.push_str(&css[f.start..f.end]);
            continue;
        }
        let (lo, hi) = (
            w.iter().min().copied().unwrap_or(400),
            w.iter().max().copied().unwrap_or(400),
        );
        let weight = if lo == hi {
            lo.to_string()
        } else {
            format!("{lo} {hi}")
        };
        out.push_str("@font-face {");
        for d in &f.decls {
            let name = d
                .split(':')
                .next()
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase();
            if name != "font-weight" {
                out.push_str(d.trim());
                out.push(';');
            }
        }
        out.push_str(&format!("font-weight:{weight};}}"));
    }
    out.push_str(&css[last..]);
    out
}

/// Split declarations on `;`, outside strings and parentheses.
fn split_decls(body: &str) -> Vec<String> {
    let b = body.as_bytes();
    let (mut out, mut start, mut depth, mut i) = (Vec::new(), 0, 0i32, 0);
    while i < b.len() {
        match b[i] {
            b'"' | b'\'' => {
                i += string_end(&body[i..]);
                continue;
            }
            b'(' => depth += 1,
            b')' => depth -= 1,
            b';' if depth <= 0 => {
                if !body[start..i].trim().is_empty() {
                    out.push(body[start..i].to_owned());
                }
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    if !body[start..].trim().is_empty() {
        out.push(body[start..].to_owned());
    }
    out
}

/// `a/b/../c` → `a/c`, without touching the filesystem.
fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            std::path::Component::ParentDir => {
                out.pop();
            }
            std::path::Component::CurDir => {}
            other => out.push(other),
        }
    }
    out
}

/// A reference into the package: not a URL with a scheme, not absolute,
/// not a fragment-only reference.
fn is_local(target: &str) -> bool {
    let drive = target.len() > 1
        && target.as_bytes()[0].is_ascii_alphabetic()
        && target.as_bytes()[1] == b':';
    !(target.is_empty()
        || drive // `C:\…` or `C:/…`: absolute on Windows
        || target.starts_with(['/', '\\'])
        || target.starts_with('#')
        || target.contains("://")
        || target.starts_with("data:")
        || target.starts_with("//"))
}

fn mime_for(file: &str) -> Option<&'static str> {
    let ext = file.rsplit('.').next()?.to_ascii_lowercase();
    Some(match ext.as_str() {
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        _ => return None,
    })
}

fn starts_with_ci(s: &str, prefix: &str) -> bool {
    s.len() >= prefix.len() && s.as_bytes()[..prefix.len()].eq_ignore_ascii_case(prefix.as_bytes())
}

/// `url(` preceded by an identifier character is something else
/// (`--my-url(`, a function name ending in "url").
fn prev_is_ident(css: &str, i: usize) -> bool {
    css[..i]
        .chars()
        .next_back()
        .is_some_and(|c| c.is_alphanumeric() || c == '-' || c == '_')
}

/// Length of the string literal at the start of `s` (quotes included).
fn string_end(s: &str) -> usize {
    let quote = s.as_bytes()[0];
    let b = s.as_bytes();
    let mut i = 1;
    while i < b.len() {
        match b[i] {
            b'\\' => i += 2,
            c if c == quote => return i + 1,
            b'\n' => return i,
            _ => i += 1,
        }
    }
    b.len()
}

/// The argument of `url(…)` at the start of `s`, and where it ends.
fn url_arg(s: &str) -> (&str, usize) {
    let inner = &s[4..];
    let t = inner.trim_start();
    let lead = inner.len() - t.len();
    if t.starts_with(['"', '\'']) {
        let end = string_end(t);
        let close = t[end..].find(')').map_or(t.len(), |c| end + c);
        (&t[..end], 4 + lead + close + 1)
    } else {
        let close = t.find(')').unwrap_or(t.len());
        (&t[..close], 4 + lead + (close + 1).min(t.len()))
    }
}

/// Drop `/* … */` comments, leaving strings intact.
fn strip_comments(css: &str) -> String {
    let b = css.as_bytes();
    let mut out = String::with_capacity(css.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'"' | b'\'' => {
                let end = i + string_end(&css[i..]);
                out.push_str(&css[i..end]);
                i = end;
            }
            b'/' if b.get(i + 1) == Some(&b'*') => {
                i = css[i + 2..].find("*/").map_or(b.len(), |e| i + 2 + e + 2);
            }
            _ => {
                let ch = css[i..].chars().next().unwrap_or(' ');
                out.push(ch);
                i += ch.len_utf8();
            }
        }
    }
    out
}

use stellar_core::assets::base64;

#[cfg(test)]
mod tests {
    use super::*;

    /// The bundle plus the files it read, for checking what was pulled in.
    fn bundle_css_with_reads(
        root: &Path,
        rel: &str,
        text: &str,
    ) -> Result<(String, Vec<String>), String> {
        let mut b = Bundler {
            root,
            stack: BTreeSet::new(),
            read: Vec::new(),
            missing: Vec::new(),
        };
        b.bundle(&root.join(rel), text, 0).map(|css| (css, b.read))
    }

    fn pkg(files: &[(&str, &[u8])]) -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        for (path, body) in files {
            let p = d.path().join(path);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, body).unwrap();
        }
        d
    }

    fn run(d: &tempfile::TempDir, rel: &str) -> Result<(String, Vec<String>), String> {
        let root = d.path().canonicalize().unwrap();
        let text = std::fs::read_to_string(root.join(rel)).unwrap();
        bundle_css_with_reads(&root, rel, &text)
    }

    #[test]
    fn inlines_imports_and_assets_relative_to_each_file() {
        let d = pkg(&[
            ("theme.css", b"/* top */\n@import url(\"./parts/a.css\");\n@import 'parts/b.css' screen and (min-width: 600px);\nbody { color: red }"),
            ("parts/a.css", b"\xef\xbb\xbf.a { background: url(../img/dot.svg) } /* gone */"),
            ("parts/b.css", b".b { font: 1px x; src: url('fonts/x.woff2') format('woff2') }"),
            ("parts/fonts/x.woff2", b"wf"),
            ("img/dot.svg", b"<svg/>"),
        ]);
        let (css, read) = run(&d, "theme.css").unwrap();
        assert!(
            !css.contains("top") && !css.contains("gone") && !css.contains("@import"),
            "{css}"
        );
        assert!(
            css.contains(".a { background: url(\"data:image/svg+xml;base64,PHN2Zy8+\") }"),
            "{css}"
        );
        assert!(
            css.contains("@media screen and (min-width: 600px) {\n.b"),
            "{css}"
        );
        assert!(
            css.contains("url(\"data:font/woff2;base64,d2Y=\") format('woff2')"),
            "{css}"
        );
        assert!(css.ends_with("body { color: red }"));
        assert_eq!(
            read,
            vec![
                "parts/a.css",
                "img/dot.svg",
                "parts/b.css",
                "parts/fonts/x.woff2"
            ]
        );
    }

    #[test]
    fn cached_bundles_are_rebuilt_when_any_file_they_used_changes() {
        let d = pkg(&[
            ("t.css", b"@import './p.css';\n.t{}"),
            ("p.css", b".p{background:url(i.png)}"),
            ("i.png", b"one"),
        ]);
        let root = d.path().canonicalize().unwrap();
        let text = std::fs::read_to_string(root.join("t.css")).unwrap();
        let first = bundle_css_cached(&root, "t.css", &text).unwrap().css;
        assert_eq!(bundle_css_cached(&root, "t.css", &text).unwrap().css, first);
        // An imported image changes (size too, so even coarse clocks see it).
        std::fs::write(root.join("i.png"), b"two!").unwrap();
        let second = bundle_css_cached(&root, "t.css", &text).unwrap().css;
        assert_ne!(second, first);
        assert!(second.contains(&base64(b"two!")), "{second}");
        // So does an imported stylesheet.
        std::fs::write(root.join("p.css"), b".p{color:red}").unwrap();
        assert!(
            bundle_css_cached(&root, "t.css", &text)
                .unwrap()
                .css
                .contains("color:red")
        );
    }

    #[test]
    fn leaves_remote_and_special_references_alone() {
        let d = pkg(&[(
            "t.css",
            b"@import url(https://fonts.example/x.css);\n.a{background:url(data:image/png;base64,AA==)}\n.b{mask:url(#m)}\n.c{content:\"url(x.svg)\"}\n.d{--my-url(x)}",
        )]);
        let (css, read) = run(&d, "t.css").unwrap();
        assert!(
            !is_local("C:\\Users\\x.css")
                && !is_local("c:/x.css")
                && !is_local("\\\\server\\x.css")
        );
        assert!(is_local("parts/x.css") && is_local("./x.css"));
        assert!(css.contains("@import url(https://fonts.example/x.css);"));
        assert!(css.contains("url(data:image/png;base64,AA==)") && css.contains("url(#m)"));
        assert!(css.contains("\"url(x.svg)\""));
        assert!(read.is_empty());
    }

    #[test]
    fn refuses_escapes_cycles_and_missing_files() {
        let outside = tempfile::tempdir().unwrap();
        std::fs::write(outside.path().join("secret.css"), "x").unwrap();
        let d = pkg(&[("t.css", b"")]);
        let escape = format!(
            "@import \"{}\";",
            outside.path().join("secret.css").display()
        );
        std::fs::write(d.path().join("t.css"), &escape).unwrap();
        // An absolute path isn't "local", so it's left as written, never read.
        assert_eq!(run(&d, "t.css").unwrap().1, Vec::<String>::new());

        std::fs::write(d.path().join("t.css"), "@import '../x.css';").unwrap();
        assert!(run(&d, "t.css").is_err());

        let d = pkg(&[
            ("a.css", b"@import 'b.css';"),
            ("b.css", b"@import 'a.css';"),
        ]);
        assert!(run(&d, "a.css").unwrap_err().contains("imports itself"));

        // A missing file is left as written and reported, not fatal.
        let d = pkg(&[(
            "a.css",
            b".x{background:url(missing.png)}\n@import 'gone.css';",
        )]);
        let root = d.path().canonicalize().unwrap();
        let b = bundle_css(
            &root,
            "a.css",
            &std::fs::read_to_string(root.join("a.css")).unwrap(),
        )
        .unwrap();
        assert!(b.css.contains("url(missing.png)") && b.css.contains("@import 'gone.css';"));
        assert_eq!(b.missing, vec!["missing.png", "gone.css"]);
        // ...but a missing file outside the package is still an escape.
        let d = pkg(&[("a.css", b".x{background:url(../../nope.png)}")]);
        assert!(run(&d, "a.css").unwrap_err().contains("outside"));
    }

    #[test]
    fn merges_one_font_declared_per_weight() {
        let css = "@font-face{font-family:\"Inter\";src:url(\"data:font/ttf;base64,QUJD\") format(\"truetype\");font-weight:400}\
                   .a{}\
                   @font-face{font-family:\"Inter\";src:url(\"data:font/ttf;base64,QUJD\") format(\"truetype\");font-weight:700}\
                   @font-face{font-family:\"Inter\";src:url(\"data:font/ttf;base64,QUJD\") format(\"truetype\");font-weight:300;font-style:italic}\
                   @font-face{font-family:\"Mono\";src:url(\"data:font/ttf;base64,WFla\")}";
        let out = merge_font_faces(css);
        assert_eq!(out.matches("QUJD").count(), 2, "{out}"); // upright merged; italic kept
        assert!(out.contains("font-weight:400 700;}"), "{out}");
        assert!(out.contains(".a{}") && out.contains("font-style:italic") && out.contains("WFla"));
        // Nothing to merge: unchanged.
        assert_eq!(
            merge_font_faces(".a{}@font-face{font-family:x;src:url(y)}"),
            ".a{}@font-face{font-family:x;src:url(y)}"
        );
    }
}
