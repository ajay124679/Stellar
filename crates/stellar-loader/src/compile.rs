//! Themes → injection sets.
//!
//! ## Theme conventions
//!
//! * Each theme becomes one set, `theme:<id>`, whose `<style>` elements are
//!   tagged `data-stellar="theme:<id>/b<block>:<file>"`.
//! * `<html>` carries `data-stellar-themes="<id> <id2>"` while themes are
//!   active, so theme CSS can scope rules (`html[data-stellar-themes~="frost"]`)
//!   and Stellar-aware UI can react.
//! * Enabling or removing a theme dispatches a `stellar:themechange`
//!   `CustomEvent` on `document` with `{ theme, active }`. This is the hook
//!   for transitions: a GUI (or a theme's companion plugin) may animate it
//!   with GSAP or CSS. The loader itself ships no animation code and depends
//!   on no frontend library.
//! * With `design_tokens = true` (default), the `--stellar-*` variables from
//!   `design/tokens.css` are available on `:root` while any theme is active.
//!   They are custom properties only — injecting them changes nothing visible.
//! * Load order = `enabled` order in config.toml; later themes win ties.

use stellar_core::{Injection, InjectionSet, PageKind, TargetMatcher, World};
use stellar_manifest::{Kind, Target};

use crate::config::Config;
use crate::library::{Library, Package};

/// DOM event fired on `document` when a theme is applied or removed.
pub const THEME_EVENT: &str = "stellar:themechange";
/// Set id for the shared design tokens.
pub const TOKENS_SET_ID: &str = "stellar:tokens";

/// Convert manifest targets to a core matcher.
pub fn theme_matcher(targets: &[Target]) -> TargetMatcher {
    let ms: Vec<TargetMatcher> = targets
        .iter()
        .filter_map(|t| match t {
            Target::Any => Some(TargetMatcher::Any),
            Target::Title(s) => Some(TargetMatcher::Title(s.clone())),
            Target::UrlContains(s) => Some(TargetMatcher::UrlContains(s.clone())),
            Target::Kind(k) => k
                .parse::<PageKind>()
                .ok()
                .map(|k| TargetMatcher::Kinds(vec![k])),
        })
        .collect();
    match ms.len() {
        1 => ms.into_iter().next().unwrap_or(TargetMatcher::Any),
        _ => TargetMatcher::AnyOf(ms),
    }
}

/// Build injection sets for every enabled theme, in enabled order, plus the
/// shared design tokens when at least one theme is active.
pub fn compile_themes(lib: &Library, cfg: &Config) -> Vec<InjectionSet> {
    let themes: Vec<&Package> = cfg
        .enabled
        .iter()
        .filter_map(|id| lib.get(id))
        .filter(|p| p.manifest.kind == Kind::Theme)
        .collect();
    // One full theme at a time: if a hand-edited config enables several,
    // the last one wins.
    let last_full = themes.iter().rposition(|p| p.manifest.exclusive);
    let themes: Vec<&Package> = themes
        .into_iter()
        .enumerate()
        .filter(|(i, p)| !p.manifest.exclusive || Some(*i) == last_full)
        .map(|(_, p)| p)
        .collect();

    let mut sets = Vec::new();
    if cfg.design_tokens && !themes.is_empty() {
        let all: Vec<TargetMatcher> = themes
            .iter()
            .flat_map(|p| p.manifest.inject.iter().map(|b| theme_matcher(&b.targets)))
            .collect();
        sets.push(InjectionSet {
            id: TOKENS_SET_ID.into(),
            matcher: TargetMatcher::AnyOf(all),
            items: vec![Injection::style("tokens", crate::DESIGN_TOKENS_CSS)],
            teardown: None,
        });
    }

    for (order, pkg) in themes.into_iter().enumerate() {
        let mut set = compile_theme(pkg, base_of(lib, pkg), order);
        // A Millennium theme's scripts: only once the user has allowed them.
        let allowed = cfg
            .granted(&pkg.qualified_id())
            .contains(&stellar_manifest::Permission::MainWorld);
        if allowed {
            for (bi, block) in pkg.scripts.iter().enumerate() {
                let m = theme_matcher(&block.targets);
                set.items.push(
                    Injection::script(
                        format!("{order:02}-js{bi}"),
                        module_loader_js(&pkg.manifest.id, bi, &pkg.modules, &block.entries),
                        World::Main,
                    )
                    .only(m.clone()),
                );
                if let TargetMatcher::AnyOf(ms) = &mut set.matcher {
                    ms.push(m);
                } else {
                    set.matcher = TargetMatcher::AnyOf(vec![set.matcher.clone(), m]);
                }
            }
        }
        sets.push(set);
    }
    sets
}

/// The theme `pkg` extends, if it's installed and doesn't itself extend
/// another (one level only, so there are no chains or cycles).
pub fn base_of<'a>(lib: &'a Library, pkg: &Package) -> Option<&'a Package> {
    let base = lib.get(&format!("theme:{}", pkg.manifest.extends.as_deref()?))?;
    (base.manifest.kind == Kind::Theme
        && base.manifest.extends.is_none()
        && base.manifest.id != pkg.manifest.id)
        .then_some(base)
}

fn compile_theme(pkg: &Package, base: Option<&Package>, order: usize) -> InjectionSet {
    let id = &pkg.manifest.id;
    let mut items = Vec::new();
    let mut matchers = Vec::new();
    // The base's CSS first, so this theme's own CSS wins cascade ties.
    for (layer, source) in base.into_iter().map(|b| ("base-", b)).chain([("", pkg)]) {
        for (bi, block) in source.manifest.inject.iter().enumerate() {
            let m = theme_matcher(&block.targets);
            matchers.push(m.clone());
            for file in &block.css {
                let css = source.files.get(file).cloned().unwrap_or_default();
                // A source comment makes injected styles traceable in DevTools.
                let css = format!(
                    "/* stellar theme {} v{} — {file} */\n{css}",
                    source.manifest.id, source.manifest.version
                );
                // Each block's CSS applies only where *that* block's targets match.
                items.push(
                    Injection::style(format!("{order:02}-{layer}b{bi}:{file}"), css)
                        .only(m.clone()),
                );
            }
        }
    }
    items.push(Injection::script(
        "marker",
        marker_js(id, true),
        World::Isolated("stellar".into()),
    ));
    InjectionSet {
        id: pkg.qualified_id(),
        matcher: if matchers.len() == 1 {
            matchers.remove(0)
        } else {
            TargetMatcher::AnyOf(matchers)
        },
        items,
        teardown: Some((World::Isolated("stellar".into()), marker_js(id, false))),
    }
}

/// Run a Millennium theme's entry modules in the page's own world. Each
/// module becomes a `blob:` module whose relative imports point at the
/// others' blobs, so ES modules, imports between them and top-level `await`
/// work as they do in Millennium. Runs once per window and block.
pub fn module_loader_js(
    theme: &str,
    block: usize,
    modules: &std::collections::BTreeMap<String, String>,
    entries: &[String],
) -> String {
    let json = |v: serde_json::Value| v.to_string();
    format!(
        r#"(() => {{
  const THEME = {theme}, BLOCK = {block}, SOURCES = {sources}, ENTRIES = {entries};
  const done = (window.__stellarThemeScripts ||= new Set());
  if (done.has(THEME + '#' + BLOCK)) return;
  done.add(THEME + '#' + BLOCK);
  const urls = new Map(), busy = new Set();
  const resolve = (from, spec) => {{
    const parts = from.split('/').slice(0, -1);
    for (const p of spec.split('/')) {{ if (p === '..') parts.pop(); else if (p !== '.' && p !== '') parts.push(p); }}
    return parts.join('/');
  }};
  const urlFor = (path) => {{
    if (urls.has(path)) return urls.get(path);
    if (!(path in SOURCES) || busy.has(path)) return null;
    busy.add(path);
    const src = SOURCES[path].replace(/(\bfrom\s*|\bimport\s*\(\s*|\bimport\s+)(["'])(\.{{1,2}}\/[^"']+)\2/g, (m, pre, q, spec) => {{
      const url = urlFor(resolve(path, spec));
      return url ? pre + q + url + q : m;
    }});
    busy.delete(path);
    const url = URL.createObjectURL(new Blob([src + '\n//# sourceURL=stellar-theme/' + THEME + '/' + path], {{ type: 'text/javascript' }}));
    urls.set(path, url);
    return url;
  }};
  const run = () => {{
    for (const entry of ENTRIES) {{
      const url = urlFor(entry);
      if (url) import(url).catch((e) => console.error('[stellar] ' + THEME + ': ' + entry, e));
    }}
  }};
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', run, {{ once: true }});
  else run();
}})();"#,
        theme = json(theme.into()),
        sources = json(serde_json::json!(modules)),
        entries = json(serde_json::json!(entries)),
    )
}

fn marker_js(theme: &str, active: bool) -> String {
    let theme = serde_json::to_string(theme).unwrap_or_else(|_| "\"\"".into());
    format!(
        r#"    const THEME = {theme}, ACTIVE = {active};
    const mark = () => {{
      const root = document.documentElement;
      if (!root) return false;
      const set = new Set((root.getAttribute('data-stellar-themes') || '').split(/\s+/).filter(Boolean));
      ACTIVE ? set.add(THEME) : set.delete(THEME);
      if (set.size) root.setAttribute('data-stellar-themes', [...set].join(' '));
      else root.removeAttribute('data-stellar-themes');
      document.dispatchEvent(new CustomEvent('{event}', {{ detail: {{ theme: THEME, active: ACTIVE }} }}));
      return true;
    }};
    if (!mark()) document.addEventListener('readystatechange', mark, {{ once: true }});"#,
        event = THEME_EVENT
    )
}
