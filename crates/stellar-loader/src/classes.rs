//! Readable class names for Steam builds that ship only hashed ones.
//!
//! Steam's client UI is built from CSS modules: each element's classes are
//! hashes like `_3Z7VQ1IMk4E3HsHvrkLNgo`, and the bundle that renders it
//! carries the module's export table, `e.exports = {BottomBar: "_3Z7V…"}`.
//! Some builds also put the readable name (`BottomBar`) on the element; others
//! (Linux, and since late 2026 Windows too) don't. Millennium themes are
//! written against the readable names, so on those builds their rules match
//! nothing: the theme's colours load, the library and top bar stay stock.
//!
//! Stellar reads the export tables from Steam's own `steamui/*.js` on disk
//! (read only, never evaluated, nothing fetched from anywhere) and, in Steam's
//! windows, adds each readable name next to its hash while a Millennium theme
//! is on. Only names the theme's CSS uses are sent to the windows.
//!
//! Since the December 2026 client (built with Vite/Rolldown and Lightning
//! CSS) the bundles carry no tables at all: each class is a bare hash like
//! `LSS0qxTFA50-`. For those builds Stellar ships a map
//! (`data/steam-classes.txt`, made offline by `tools/steam-classes/build.py`
//! from Steam's public UI builds) from each new hash to its readable names
//! and to the hash it had before, so themes written against either keep
//! working. The new hashes have stayed the same from build to build.
//!
//! Fragility: this depends on the bundles' export-table shape, and for new
//! builds on the shipped map. If Steam changes the shape, the tables come out
//! empty and the shipped map is used; classes Steam adds later aren't in it
//! until it is regenerated. Either way a missing name only means that part of
//! the theme looks stock (logged once); nothing breaks.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

/// Hashed class → the readable names it stands for.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ClassMap {
    pub aliases: HashMap<String, Vec<String>>,
}

/// Largest bundle read.
const MAX_BUNDLE: u64 = 96 * 1024 * 1024;

impl ClassMap {
    pub fn is_empty(&self) -> bool {
        self.aliases.is_empty()
    }

    /// Add the export tables found in one bundle's source.
    pub fn add_source(&mut self, src: &str) {
        let mut rest = src;
        while let Some(i) = rest.find(".exports") {
            // `<ident>.exports`: the character before must end an identifier.
            let before = rest[..i].chars().next_back();
            let after = &rest[i + ".exports".len()..];
            rest = after;
            if !before.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '$') {
                continue;
            }
            let Some(body) = table_body(after) else {
                continue;
            };
            for (name, value) in pairs(body) {
                if matches!(name, "__proto__" | "prototype" | "constructor") {
                    continue;
                }
                for hash in value.split_ascii_whitespace() {
                    if hash != name && is_hash(hash) {
                        let names = self.aliases.entry(hash.to_owned()).or_default();
                        if !names.iter().any(|n| n == name) {
                            names.push(name.to_owned());
                        }
                    }
                }
            }
        }
    }

    /// Read every `*.js` directly in `steamui`.
    pub fn from_dir(steamui: &Path) -> Self {
        let mut map = Self::default();
        for path in bundles(steamui) {
            let ok = path
                .metadata()
                .map(|m| m.len() <= MAX_BUNDLE)
                .unwrap_or(false);
            if let (true, Ok(bytes)) = (ok, std::fs::read(&path)) {
                map.add_source(&String::from_utf8_lossy(&bytes));
            }
        }
        map
    }

    /// Read the shipped map's lines: `hash<TAB>name name ...`, `#` comments.
    pub fn from_shipped(src: &str) -> Self {
        let mut map = Self::default();
        for line in src.lines() {
            if line.starts_with('#') {
                continue;
            }
            let Some((hash, names)) = line.split_once('\t') else {
                continue;
            };
            let names: Vec<String> = names.split_ascii_whitespace().map(str::to_owned).collect();
            if !hash.is_empty() && !names.is_empty() {
                map.aliases
                    .entry(hash.to_owned())
                    .or_default()
                    .extend(names);
            }
        }
        map
    }

    /// Add `other`'s names (without repeats).
    pub fn merge(&mut self, other: &ClassMap) {
        for (hash, names) in &other.aliases {
            let mine = self.aliases.entry(hash.clone()).or_default();
            for n in names {
                if !mine.contains(n) {
                    mine.push(n.clone());
                }
            }
        }
    }

    /// Only the hashes whose readable names are in `used`.
    pub fn restricted(&self, used: &BTreeSet<String>) -> ClassMap {
        let aliases = self
            .aliases
            .iter()
            .filter_map(|(hash, names)| {
                let names: Vec<String> = names
                    .iter()
                    .filter(|n| used.contains(*n))
                    .cloned()
                    .collect();
                (!names.is_empty()).then(|| (hash.clone(), names))
            })
            .collect();
        ClassMap { aliases }
    }
}

/// `= {…}` right after `.exports`: the object's text, if it holds no nested
/// object (CSS-module tables are flat).
fn table_body(s: &str) -> Option<&str> {
    let s = s.trim_start().strip_prefix('=')?.trim_start();
    let s = s.strip_prefix('{')?;
    let end = s.find(['{', '}'])?;
    (s.as_bytes()[end] == b'}').then(|| &s[..end])
}

/// `key: "value"` pairs (keys bare or quoted; values in `"…"`, `'…'` or
/// `` `…` ``), skipping anything else.
fn pairs(body: &str) -> impl Iterator<Item = (&str, &str)> {
    body.split(',').filter_map(|entry| {
        let (key, value) = entry.split_once(':')?;
        let key = key.trim();
        let key = key
            .strip_prefix('"')
            .and_then(|k| k.strip_suffix('"'))
            .or_else(|| key.strip_prefix('\'').and_then(|k| k.strip_suffix('\'')))
            .unwrap_or(key);
        let ident = key
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_' || c == '$')
            && key
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$' || c == '-');
        if !ident {
            return None;
        }
        let value = value.trim();
        let q = value.chars().next()?;
        if !matches!(q, '"' | '\'' | '`') {
            return None;
        }
        let value = value.strip_prefix(q)?.strip_suffix(q)?;
        (!value.contains(['\\', '$'])).then_some((key, value))
    })
}

/// A CSS-module hash: 20–26 characters, starting with a letter or `_`.
fn is_hash(s: &str) -> bool {
    (20..=26).contains(&s.len())
        && s.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

fn bundles(steamui: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = std::fs::read_dir(steamui)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "js") && p.is_file())
        .collect();
    out.sort();
    out
}

/// What the bundles look like on disk; a change means Steam updated.
fn signature(steamui: &Path) -> Vec<(PathBuf, u64, Option<std::time::SystemTime>)> {
    bundles(steamui)
        .into_iter()
        .map(|p| {
            let m = p.metadata().ok();
            let len = m.as_ref().map(|m| m.len()).unwrap_or(0);
            let modified = m.and_then(|m| m.modified().ok());
            (p, len, modified)
        })
        .collect()
}

type Sig = Vec<(PathBuf, u64, Option<std::time::SystemTime>)>;

/// The map shipped with Stellar for Steam builds whose bundles carry no
/// tables (see the module docs).
pub fn shipped_classes() -> Arc<ClassMap> {
    static SHIPPED: OnceLock<Arc<ClassMap>> = OnceLock::new();
    Arc::clone(SHIPPED.get_or_init(|| {
        Arc::new(ClassMap::from_shipped(include_str!(
            "../data/steam-classes.txt"
        )))
    }))
}

/// Steam's class tables from `steamui` (read again only when Steam's bundles
/// change) together with the shipped map. Both, always: an updated Steam can
/// keep old bundles next to the new ones, and their tables would otherwise
/// hide the new build's classes. The shipped map's hashes only occur in the
/// new build and the tables' only in old ones, so neither gets in the way.
pub fn steam_classes(steamui: &Path) -> Arc<ClassMap> {
    type Cached = Option<(PathBuf, Sig, Arc<ClassMap>)>;
    static CACHE: OnceLock<Mutex<Cached>> = OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    let sig = signature(steamui);
    if let Ok(c) = cache.lock()
        && let Some((dir, s, map)) = c.as_ref()
        && dir == steamui
        && *s == sig
    {
        return Arc::clone(map);
    }
    let found = ClassMap::from_dir(steamui);
    let map = if found.is_empty() {
        tracing::info!(
            dir = %steamui.display(),
            "no class tables in Steam's bundles (a 2026 Rolldown build); using Stellar's class map"
        );
        shipped_classes()
    } else {
        tracing::debug!(
            hashes = found.aliases.len(),
            "read Steam's class tables, plus Stellar's class map"
        );
        let mut both = (*shipped_classes()).clone();
        both.merge(&found);
        Arc::new(both)
    };
    if let Ok(mut c) = cache.lock() {
        *c = Some((steamui.to_owned(), sig, Arc::clone(&map)));
    }
    map
}

/// Class names (`.Name`) a theme's stylesheets use, read from its folder.
/// Kept per theme revision.
pub fn theme_class_names(root: &Path, rev: &str) -> Arc<BTreeSet<String>> {
    type Cache = HashMap<PathBuf, (String, Arc<BTreeSet<String>>)>;
    static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    if let Ok(c) = cache.lock()
        && let Some((r, names)) = c.get(root)
        && r == rev
    {
        return Arc::clone(names);
    }
    let mut names = BTreeSet::new();
    let mut budget: u64 = 64 * 1024 * 1024;
    let mut stack = vec![(root.to_owned(), 0usize)];
    'walk: while let Some((dir, depth)) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let path = entry.path();
            if kind.is_dir() && depth < 8 {
                stack.push((path, depth + 1));
            } else if kind.is_file()
                && path
                    .extension()
                    .is_some_and(|x| x.eq_ignore_ascii_case("css"))
            {
                let len = entry.metadata().map(|m| m.len()).unwrap_or(u64::MAX);
                if len > budget {
                    break 'walk;
                }
                budget -= len;
                if let Ok(css) = std::fs::read_to_string(&path) {
                    collect_class_names(&css, &mut names);
                }
            }
        }
    }
    let names = Arc::new(names);
    if let Ok(mut c) = cache.lock() {
        c.insert(root.to_owned(), (rev.to_owned(), Arc::clone(&names)));
    }
    names
}

/// `.Name` tokens in CSS (comments skipped; strings and numbers like `.5em`
/// don't start with a letter, so they're left out).
pub fn collect_class_names(css: &str, out: &mut BTreeSet<String>) {
    let mut s = css;
    while !s.is_empty() {
        if let Some(rest) = s.strip_prefix("/*") {
            s = rest.find("*/").map(|i| &rest[i + 2..]).unwrap_or("");
            continue;
        }
        let mut chars = s.char_indices();
        let Some((_, c)) = chars.next() else { break };
        if c == '.' {
            let tail = &s[1..];
            let end = tail
                .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-'))
                .unwrap_or(tail.len());
            let name = &tail[..end];
            // Hashes can start with `-` (`.-AETeIlbutpdtPQANmNIa`); `.-5`
            // and `--x` aren't class names.
            let ident = name.strip_prefix('-').unwrap_or(name);
            if ident.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') {
                out.insert(name.to_owned());
            }
            s = &tail[end..];
        } else {
            s = &s[c.len_utf8()..];
        }
    }
}

/// The window script: adds each readable name next to its hash, on every
/// element now and as Steam renders, and takes only those names away again
/// (`stop`). Runs in Stellar's isolated world; the classes are the page's.
/// Each `owner` (the theme, Quick CSS) has its own names: a name both want
/// stays while either does, because the other puts it back.
pub fn alias_js(owner: &str, map: &ClassMap) -> String {
    let mut entries: Vec<(&String, &Vec<String>)> = map.aliases.iter().collect();
    entries.sort();
    let json = serde_json::to_string(&entries).unwrap_or_else(|_| "[]".into());
    format!(
        r#"(() => {{
  const all = (window.__stellarClassAliases ||= {{}});
  if (all.{owner}) all.{owner}.stop();
  const MAP = new Map({json});
  const owned = new WeakMap();
  const update = (el) => {{
    const cl = el.classList;
    if (!cl) return;
    const had = owned.get(el);
    let want = null;
    for (const t of cl) {{ const names = MAP.get(t); if (names) for (const n of names) (want ||= new Set()).add(n); }}
    if (had) for (const n of had) if (!want || !want.has(n)) cl.remove(n);
    if (!want) {{ owned.delete(el); return; }}
    const mine = new Set();
    for (const n of want) {{
      if (had && had.has(n)) {{ mine.add(n); if (!cl.contains(n)) cl.add(n); }}
      else if (!cl.contains(n)) {{ cl.add(n); mine.add(n); }}
    }}
    if (mine.size) owned.set(el, mine); else owned.delete(el);
  }};
  const tree = (root) => {{
    if (root.nodeType !== 1) return;
    update(root);
    for (const el of root.querySelectorAll('[class]')) update(el);
  }};
  const seen = new MutationObserver((records) => {{
    for (const r of records) {{
      if (r.type === 'attributes') update(r.target);
      else for (const n of r.addedNodes) tree(n);
    }}
  }});
  const start = () => {{
    tree(document.documentElement);
    seen.observe(document.documentElement, {{ subtree: true, childList: true, attributes: true, attributeFilter: ['class'] }});
  }};
  all.{owner} = {{
    stop() {{
      seen.disconnect();
      for (const el of document.querySelectorAll('[class]')) {{
        const had = owned.get(el);
        if (had) for (const n of had) el.classList.remove(n);
      }}
      delete all.{owner};
    }},
  }};
  if (document.documentElement) start();
  else document.addEventListener('readystatechange', start, {{ once: true }});
}})();"#
    )
}

/// Takes the readable names back out (theme turned off).
pub fn unalias_js(owner: &str) -> String {
    format!(
        "    if (window.__stellarClassAliases && window.__stellarClassAliases.{owner}) window.__stellarClassAliases.{owner}.stop();"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_css_module_tables_without_running_anything() {
        let mut m = ClassMap::default();
        // Minified shapes: bare and quoted keys, several hashes in one value,
        // a Windows-style table that already lists the readable name.
        m.add_source(
            r#"var a=1;e.exports={BottomBar:"_3Z7VQ1IMk4E3HsHvrkLNgo",TitleBarControls:"Rp8QOGJ2DypeDniMnRBhr _1mfQu39T7gxcr0KSHso6_A","Super-Nav":"_2KPA3I9eXE9r251_-GX_iv",Plain:"Plain",short:"_abc"};
            t.exports={constructor:"_27qasW5wLU4h4nUgawpo1q"};
            x.exports = { nested: { no: "_1ENHEsrSLcTRtPQFl1F-wL" } };
            module.exports={Dup:"_3Z7VQ1IMk4E3HsHvrkLNgo"}"#,
        );
        let get = |h: &str| m.aliases.get(h).cloned().unwrap_or_default();
        assert_eq!(get("_3Z7VQ1IMk4E3HsHvrkLNgo"), vec!["BottomBar", "Dup"]);
        assert_eq!(get("Rp8QOGJ2DypeDniMnRBhr"), vec!["TitleBarControls"]);
        assert_eq!(get("_1mfQu39T7gxcr0KSHso6_A"), vec!["TitleBarControls"]);
        assert_eq!(get("_2KPA3I9eXE9r251_-GX_iv"), vec!["Super-Nav"]);
        // Not hashes, prototype keys and nested objects are left out.
        assert!(!m.aliases.contains_key("Plain") && !m.aliases.contains_key("_abc"));
        assert!(!m.aliases.contains_key("_27qasW5wLU4h4nUgawpo1q"));
        assert!(!m.aliases.contains_key("_1ENHEsrSLcTRtPQFl1F-wL"));
        // Prettified bundles (template-literal strings) read the same.
        let mut p = ClassMap::default();
        p.add_source("t.exports = {\n  OuterFrame: `_39oUCO1OuizVPwcnnv88no`,\n}");
        assert_eq!(p.aliases["_39oUCO1OuizVPwcnnv88no"], vec!["OuterFrame"]);
    }

    #[test]
    fn rolldown_builds_use_the_shipped_map() {
        // A December 2026 bundle: bare hashes, no export tables.
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("awardicon.js"),
            "var l = `j69e3vZtBU0-`, u = `Zm1xh3yeapk-`;\nexport { l as a };",
        )
        .unwrap();
        let map = steam_classes(dir.path());
        assert!(Arc::ptr_eq(&map, &shipped_classes()));
        // The top bar, bottom bar and window frame Millennium themes style,
        // by readable name and by the hash they had before.
        let has = |hash: &str, name: &str| {
            map.aliases
                .get(hash)
                .is_some_and(|n| n.iter().any(|x| x == name))
        };
        assert!(has("LSS0qxTFA50-", "BottomBar"));
        assert!(has("DzHIT5Uwdts-", "BottomBarContainer"));
        assert!(has("DzHIT5Uwdts-", "_1_yS5UP7el0aN4vntx3dx"));
        assert!(has("sVA9AvgOey4-", "OuterFrame"));
        assert!(has("TeJUR2Ktcfk-", "SuperNav"));
        // Library classes Steam restyled in the same update (shorthands,
        // `:after`, reordered selectors) still match.
        assert!(has("kBw3oxuz7a0-", "DownloadsPage"));
        assert!(has("-hiWGIFEsJs-", "PlayButtonContainer"));
        assert!(has("gk1GWMw9Zas-", "HoversEnabled"));
        assert!(map.aliases.len() > 10_000);
        // Plain class names Steam still uses as they are never get mapped
        // onto a hash.
        assert!(
            !map.aliases
                .values()
                .flatten()
                .any(|n| n == "ModalOverlayBackground" || n == "currentUserContainer")
        );
    }

    #[test]
    fn old_bundles_left_behind_keep_the_shipped_map() {
        // An updated Steam with a webpack bundle still lying in `steamui`:
        // its tables are read, and the new build's classes still get names.
        let dir = tempfile::tempdir().unwrap();
        let table: String = (0..1500)
            .map(|i| format!("Name{i}:\"_{i:0>21}\","))
            .collect();
        std::fs::write(
            dir.path().join("chunk~old.js"),
            format!("e.exports={{{table}Extra:\"_3Z7VQ1IMk4E3HsHvrkLNgo\"}}"),
        )
        .unwrap();
        let map = steam_classes(dir.path());
        assert_eq!(map.aliases["_3Z7VQ1IMk4E3HsHvrkLNgo"], vec!["Extra"]);
        assert!(map.aliases["TeJUR2Ktcfk-"].iter().any(|n| n == "SuperNav"));
        assert!(map.aliases.len() > 11_000);
    }

    #[test]
    fn shipped_lines_parse() {
        let m = ClassMap::from_shipped(
            "# comment\nAAAAAAAAAAA-\tOne _3Z7VQ1IMk4E3HsHvrkLNgo\nbad line\n\nBBBBBBBBBBB-\t\n",
        );
        assert_eq!(m.aliases.len(), 1);
        assert_eq!(
            m.aliases["AAAAAAAAAAA-"],
            vec!["One", "_3Z7VQ1IMk4E3HsHvrkLNgo"]
        );
    }

    #[test]
    fn only_names_a_theme_uses_go_to_windows() {
        let mut css = BTreeSet::new();
        collect_class_names(
            "/* .Commented */ html .OuterFrame > .BottomBar:hover, a.x-y{width:.5em;margin:-.5em;background:url(./a.png)} .-AETeIlbutpdtPQANmNIa{} @media (min-width: 1.5px){.Z{}}",
            &mut css,
        );
        assert_eq!(
            css.into_iter().collect::<Vec<_>>(),
            vec![
                "-AETeIlbutpdtPQANmNIa",
                "BottomBar",
                "OuterFrame",
                "Z",
                "png",
                "x-y"
            ]
        );
        let mut m = ClassMap::default();
        m.add_source(
            r#"e.exports={BottomBar:"_3Z7VQ1IMk4E3HsHvrkLNgo",Other:"_39oUCO1OuizVPwcnnv88no"}"#,
        );
        let used: BTreeSet<String> = ["BottomBar".to_owned()].into();
        let r = m.restricted(&used);
        assert_eq!(r.aliases.len(), 1);
        assert!(alias_js("theme", &r).contains("_3Z7VQ1IMk4E3HsHvrkLNgo"));
    }
}
