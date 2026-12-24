//! What gets injected, and the JS snippets that do it.
//!
//! Callers (the theme loader, the plugin runtime, the CLI proof-of-concept)
//! describe a **desired state** as a list of [`InjectionSet`]s. The
//! supervisor reconciles every attached page against it — on attach, after
//! reconnects and whenever the desired state changes — so callers never deal
//! with pages, sessions or reload timing.
//!
//! Each item is keyed and revisioned. Re-sending the same set is a no-op;
//! changing its content (hot reload) replaces it in place; dropping it
//! removes it from every page.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use serde::Serialize;

use crate::classify::PageKind;

/// Which pages a set applies to.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
#[serde(tag = "type", content = "value", rename_all = "kebab-case")]
pub enum TargetMatcher {
    /// Any page whose kind is in the list.
    Kinds(Vec<PageKind>),
    /// Pages whose title equals this string (escape hatch for new windows).
    Title(String),
    /// Pages whose URL contains this string.
    UrlContains(String),
    /// Every injectable page.
    Any,
    /// Matches if any inner matcher does.
    AnyOf(Vec<TargetMatcher>),
    /// Matches if every inner matcher does.
    AllOf(Vec<TargetMatcher>),
    /// Matches any page whose kind is *not* listed.
    NotKinds(Vec<PageKind>),
}

impl TargetMatcher {
    pub fn matches(&self, kind: PageKind, title: &str, url: &str) -> bool {
        if kind.is_forbidden() {
            return false;
        }
        match self {
            Self::Kinds(ks) => ks.contains(&kind),
            // Remote web pages are only reachable by naming them explicitly.
            Self::Any => kind != PageKind::Web,
            Self::Title(t) => title == t,
            Self::UrlContains(s) => url.contains(s.as_str()),
            Self::AnyOf(ms) => ms.iter().any(|m| m.matches(kind, title, url)),
            Self::AllOf(ms) => ms.iter().all(|m| m.matches(kind, title, url)),
            Self::NotKinds(ks) => !ks.contains(&kind),
        }
    }
}

/// The JavaScript world a script runs in.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
#[serde(tag = "type", content = "name", rename_all = "kebab-case")]
pub enum World {
    /// The page's own world (shares globals with Steam's code).
    Main,
    /// A named isolated world: same DOM, separate JS globals.
    Isolated(String),
}

/// Where an ad-hoc evaluation runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Realm {
    World(World),
    /// A specific execution context, e.g. the one a binding call came from.
    Context(i64),
}

impl From<World> for Realm {
    fn from(w: World) -> Self {
        Self::World(w)
    }
}

/// One injectable unit.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum Injection {
    /// A `<style>` element owned by Stellar.
    Style {
        key: String,
        css: String,
        /// Narrow this item to a subset of the set's pages.
        #[serde(skip_serializing_if = "Option::is_none")]
        only: Option<TargetMatcher>,
    },
    /// A script that runs at document start in every new document *and* once
    /// in the current one. Must be idempotent.
    Script {
        key: String,
        source: String,
        world: World,
        #[serde(skip_serializing_if = "Option::is_none")]
        only: Option<TargetMatcher>,
    },
    /// A host function `window[name](payload: string)` visible only inside
    /// the isolated world `world`; calls arrive as [`PageEvent::Binding`].
    /// Requires the Runtime domain, which Stellar enables only on pages that
    /// carry a binding (Steam's console traffic is heavy).
    ///
    /// [`PageEvent::Binding`]: crate::PageEvent::Binding
    Binding {
        key: String,
        name: String,
        world: String,
    },
}

impl Injection {
    pub fn key(&self) -> &str {
        match self {
            Self::Style { key, .. } | Self::Script { key, .. } | Self::Binding { key, .. } => key,
        }
    }

    /// A stylesheet applying wherever its set does.
    pub fn style(key: impl Into<String>, css: impl Into<String>) -> Self {
        Self::Style {
            key: key.into(),
            css: css.into(),
            only: None,
        }
    }

    /// A script applying wherever its set does.
    pub fn script(key: impl Into<String>, source: impl Into<String>, world: World) -> Self {
        Self::Script {
            key: key.into(),
            source: source.into(),
            world,
            only: None,
        }
    }

    /// Restrict to pages matching `m` (in addition to the set's matcher).
    pub fn only(mut self, m: TargetMatcher) -> Self {
        match &mut self {
            Self::Style { only, .. } | Self::Script { only, .. } => *only = Some(m),
            Self::Binding { .. } => {}
        }
        self
    }

    /// Does this item apply to a page the set already matched?
    pub fn applies_to(&self, kind: PageKind, title: &str, url: &str) -> bool {
        match self {
            Self::Style { only, .. } | Self::Script { only, .. } => {
                only.as_ref().is_none_or(|m| m.matches(kind, title, url))
            }
            Self::Binding { .. } => true,
        }
    }

    /// Stable content hash; changes whenever the injected content does.
    pub fn revision(&self) -> u64 {
        let mut h = DefaultHasher::new();
        self.hash(&mut h);
        h.finish()
    }
}

/// A named group of injections with a target matcher — one theme, one
/// plugin, one proof-of-concept rule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct InjectionSet {
    /// Globally unique, e.g. `theme:frost` or `plugin:clock`.
    pub id: String,
    pub matcher: TargetMatcher,
    pub items: Vec<Injection>,
    /// Optional script run in the page when this set is *removed*, after its
    /// items are gone (plugin unload hooks). Same world as declared.
    #[serde(skip)]
    pub teardown: Option<(World, String)>,
}

impl InjectionSet {
    /// A set with a single stylesheet.
    pub fn css(id: impl Into<String>, matcher: TargetMatcher, css: impl Into<String>) -> Self {
        let id = id.into();
        Self {
            items: vec![Injection::style("main", css)],
            id,
            matcher,
            teardown: None,
        }
    }
}

/// Keys are embedded in DOM attributes and script ids; keep them boring.
pub fn sanitize_key(raw: &str) -> String {
    raw.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ':' | '.') {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect()
}

/// The DOM attribute value marking an element as ours.
pub fn dom_key(set_id: &str, item_key: &str) -> String {
    format!("{}/{}", sanitize_key(set_id), sanitize_key(item_key))
}

fn js_string(s: &str) -> String {
    // JSON is a strict subset of JS string literal syntax, except for U+2028/9
    // which serde_json leaves raw; escape them for older engines.
    serde_json::to_string(s)
        .unwrap_or_else(|_| "\"\"".into())
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029")
}

/// Style sets whose id starts with this stay after every other stylesheet,
/// Stellar's own included: the user's own CSS has the last word.
pub const LAST_STYLES: &str = "stellar:quick";

/// Installs or updates a Stellar `<style>`. Works at document start (before
/// `<head>` exists), keeps the element last in `<head>` so later Steam
/// stylesheets do not silently out-rank equal-specificity theme rules, and
/// re-attaches it if Steam's UI code replaces the head's children.
///
/// Evaluates to `true` once the element is in the DOM.
pub fn style_apply_js(dom_key: &str, css: &str) -> String {
    format!(
        r#"(() => {{
  const KEY = {key};
  const CSS = {css};
  const reg = (window.__stellarStyles ||= new Map());
  const prev = reg.get(KEY);
  if (prev && prev.observer) prev.observer.disconnect();
  const find = () => document.querySelector('style[data-stellar="' + KEY + '"]');
  // Moving a <style> makes the browser parse it again, so it only moves
  // when someone else's stylesheet lands after it, not for every script a
  // page adds to <head> (Steam's store adds dozens while it loads).
  // Stellar's own sheets don't count either, except for the one that goes last.
  const LAST = {last};
  const sheetAfter = (el) => {{
    for (let n = el.nextElementSibling; n; n = n.nextElementSibling) {{
      if (!LAST && n.hasAttribute('data-stellar')) continue;
      if (n.tagName === 'STYLE' || (n.tagName === 'LINK' && /\bstylesheet\b/i.test(n.rel))) return true;
    }}
    return false;
  }};
  const put = () => {{
    const parent = document.head || document.documentElement;
    if (!parent) return false;
    let el = find();
    if (!el) {{
      el = document.createElement('style');
      el.setAttribute('data-stellar', KEY);
    }}
    if (el.textContent !== CSS) el.textContent = CSS;
    if (el.parentNode !== parent || el.nextElementSibling) parent.appendChild(el);
    return true;
  }};
  const entry = {{ observer: null }};
  reg.set(KEY, entry);
  const watch = () => {{
    const parent = document.head || document.documentElement;
    if (!parent || entry.observer) return;
    let queued = false;
    entry.observer = new MutationObserver(() => {{
      if (queued) return;
      queued = true;
      queueMicrotask(() => {{
        queued = false;
        const el = find();
        if (!el || el.parentNode !== parent || sheetAfter(el)) put();
      }});
    }});
    // `rel` too: a page may load a sheet as `preload` and switch it to
    // `stylesheet` once it's in.
    entry.observer.observe(parent, {{ childList: true, subtree: true, attributes: true, attributeFilter: ['rel'] }});
  }};
  if (put()) {{ watch(); return true; }}
  const late = () => {{ if (put()) watch(); }};
  document.addEventListener('readystatechange', late, {{ once: true }});
  document.addEventListener('DOMContentLoaded', late, {{ once: true }});
  return false;
}})()"#,
        key = js_string(dom_key),
        css = js_string(css),
        last = dom_key.starts_with(LAST_STYLES),
    )
}

/// Removes a Stellar `<style>` and its observer. Evaluates to `true` if an
/// element was removed.
pub fn style_remove_js(dom_key: &str) -> String {
    format!(
        r#"(() => {{
  const KEY = {key};
  const reg = window.__stellarStyles;
  const entry = reg && reg.get(KEY);
  if (entry && entry.observer) entry.observer.disconnect();
  if (reg) reg.delete(KEY);
  const el = document.querySelector('style[data-stellar="' + KEY + '"]');
  if (el) el.remove();
  return !!el;
}})()"#,
        key = js_string(dom_key),
    )
}

/// Wraps a script so it runs at most once per document and world, keyed.
///
/// A different script with the same key does run: a Stellar that was ended
/// without cleaning up has left its key behind, but its scripts are cut off
/// from any host, so the next Stellar's have to take their place.
pub fn script_wrap_js(dom_key: &str, source: &str) -> String {
    let mut h = DefaultHasher::new();
    source.hash(&mut h);
    format!(
        r#"(() => {{
  const KEY = {key};
  const done = (globalThis.__stellarScripts ||= new Set());
  const ran = (globalThis.__stellarRan ||= new Map());
  if (done.has(KEY) && ran.get(KEY) === '{rev:016x}') return false;
  done.add(KEY);
  ran.set(KEY, '{rev:016x}');
  try {{
{source}
  }} catch (e) {{
    console.error('[stellar] ' + KEY + ' failed:', e);
  }}
  return true;
}})()"#,
        key = js_string(dom_key),
        rev = h.finish(),
    )
}

/// Allows a keyed script to run again (used before re-applying an update).
pub fn script_forget_js(dom_key: &str) -> String {
    format!(
        "(() => {{ const s = globalThis.__stellarScripts; return !!(s && s.delete({})); }})()",
        js_string(dom_key)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matcher_never_matches_overlay_and_any_skips_web() {
        assert!(!TargetMatcher::Any.matches(PageKind::Overlay, "", ""));
        assert!(!TargetMatcher::Kinds(vec![PageKind::Overlay]).matches(PageKind::Overlay, "", ""));
        assert!(!TargetMatcher::Any.matches(PageKind::Web, "", ""));
        assert!(TargetMatcher::Kinds(vec![PageKind::Web]).matches(PageKind::Web, "", ""));
        assert!(TargetMatcher::Any.matches(PageKind::MainWindow, "", ""));
        assert!(TargetMatcher::Title("Steam".into()).matches(PageKind::Other, "Steam", ""));
        let any_of = TargetMatcher::AnyOf(vec![
            TargetMatcher::Kinds(vec![PageKind::Menu]),
            TargetMatcher::UrlContains("/x".into()),
        ]);
        assert!(
            any_of.matches(PageKind::Menu, "", "") && any_of.matches(PageKind::Other, "", "a/x")
        );
        assert!(!any_of.matches(PageKind::Overlay, "", "/x"));
    }

    #[test]
    fn revision_tracks_content() {
        let a = Injection::style("main", "a{}");
        let b = Injection::style("main", "b{}");
        assert_ne!(a.revision(), a.clone().only(TargetMatcher::Any).revision());
        assert_eq!(a.revision(), a.clone().revision());
        assert_ne!(a.revision(), b.revision());
    }

    #[test]
    fn keys_are_sanitised_and_css_is_escaped() {
        assert_eq!(
            dom_key("theme:Frost Glass", "main\"]"),
            "theme:frost-glass/main--"
        );
        let js = style_apply_js("k", "a::after{content:\"</style>\u{2028}\"}");
        assert!(js.contains(r"\u2028"));
        assert!(js.contains(r#"\"</style>"#));
        assert!(!js.contains('\u{2028}'));
    }
}
