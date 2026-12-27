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

/// True when every target is a web page address (`url:`): blocks Stellar
/// injects as inline CSS even for a Millennium theme.
pub fn web_only(targets: &[Target]) -> bool {
    !targets.is_empty() && targets.iter().all(|t| matches!(t, Target::UrlContains(_)))
}

/// Steam's own client windows (everything a Millennium patch can name,
/// except web pages and the overlay).
pub(crate) fn client_windows() -> TargetMatcher {
    TargetMatcher::Kinds(vec![
        PageKind::MainWindow,
        PageKind::FriendsList,
        PageKind::BigPicture,
        PageKind::Menu,
        PageKind::Notifications,
        PageKind::Other,
    ])
}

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

/// How Millennium themes reach Steam's windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Delivery {
    /// Windows link the theme's files from `https://millennium.host/…`,
    /// which Stellar answers (the default, and how Millennium does it).
    #[default]
    Linked,
    /// Served files don't reach Steam's windows on this machine: the CSS is
    /// put into each window inline, as other themes' is. Heavier, and the
    /// theme's scripts (which load by address) can't run.
    Inline,
}

/// Build injection sets for every enabled theme, in enabled order, plus the
/// shared design tokens when at least one theme is active.
pub fn compile_themes(lib: &Library, cfg: &Config) -> Vec<InjectionSet> {
    compile_themes_with(lib, cfg, Delivery::Linked, None)
}

/// [`compile_themes`], choosing how Millennium themes are delivered, with
/// the running Steam's class tables (see [`crate::classes`]) so Millennium
/// themes' readable class names match on builds that only ship hashes.
pub fn compile_themes_with(
    lib: &Library,
    cfg: &Config,
    delivery: Delivery,
    classes: Option<&crate::classes::ClassMap>,
) -> Vec<InjectionSet> {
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

    let any_theme = !themes.is_empty();
    // Before the themes themselves, whose scripts it keeps in check.
    if delivery == Delivery::Linked && themes.iter().any(|p| runs_scripts(p, cfg)) {
        sets.push(steam_navigation_set());
    }
    for (order, pkg) in themes.into_iter().enumerate() {
        let mut set = compile_theme(pkg, base_of(lib, pkg), order, delivery);
        if let Some(classes) = classes {
            add_class_aliases(&mut set, pkg, base_of(lib, pkg), classes, order);
        }
        if pkg.millennium.is_some() && delivery == Delivery::Inline {
            // Links made before the switch go, with their loader.
            set.items.push(
                Injection::script(
                    format!("{order:02}-millennium-unlink"),
                    unlink_js(&pkg.manifest.id),
                    World::Isolated("stellar".into()),
                )
                .only(client_windows()),
            );
        }
        if let (Some(m), Delivery::Linked) = (&pkg.millennium, delivery) {
            // Its scripts: only once the user has allowed them.
            add_millennium(&mut set, pkg, m, order, runs_scripts(pkg, cfg));
        }
        sets.push(set);
    }
    if any_theme {
        sets.push(menu_fit_set());
    }
    sets
}

/// Whether `pkg` is a Millennium theme whose scripts the user has allowed.
fn runs_scripts(pkg: &Package, cfg: &Config) -> bool {
    pkg.millennium.as_ref().is_some_and(|m| m.has_scripts())
        && cfg
            .granted(&pkg.qualified_id())
            .contains(&stellar_manifest::Permission::MainWorld)
}

/// Set id for keeping Steam's page changes Steam's own.
pub const STEAM_NAVIGATION_SET_ID: &str = "stellar:steam-navigation";

/// Theme scripts run in Steam's own world and can put themselves between a
/// click and the page it opens, by replacing the functions of Steam's router
/// (Aika does, to fade between pages). When such a script then waits for
/// something that never comes, no button in Steam does anything any more,
/// even after Stellar has stopped. So the router keeps Steam's functions:
/// replacing them has no effect, and quietly, because an error would stop
/// the rest of the theme's scripts. Stopping makes them plain functions again.
///
/// The router (`MainWindowBrowserManager.m_history`) lives in the hidden page
/// that opened the window, and may be made after it. The functions put on it
/// belong to that page too, so they outlive the window. If Steam renames any
/// of this, nothing is touched.
fn steam_navigation_set() -> InjectionSet {
    const JS: &str = r#"(() => {
  if (window.__stellarNavigation) return;
  let steam = window;
  try { for (let i = 0; i < 5 && steam.opener && steam.opener !== steam && steam.opener.document; i++) steam = steam.opener; } catch (_) {}
  const KEEP = `
    if (router.__stellarRestore) return;
    const had = [];
    Object.defineProperty(router, '__stellarRestore', { configurable: true, value() {
      for (const [name, own] of had) if (own) Object.defineProperty(router, name, own); else delete router[name];
      delete router.__stellarRestore;
    } });
    for (const name of ['push', 'replace', 'go', 'goBack', 'goForward', 'back', 'forward']) {
      const own = Object.getOwnPropertyDescriptor(router, name), steams = router[name];
      if (typeof steams !== 'function' || (own && !own.configurable)) continue;
      Object.defineProperty(router, name, { configurable: true, enumerable: !!own && own.enumerable, get: () => steams, set() {} });
      had.push([name, own]);
    }`;
  const router = () => { try { return steam.MainWindowBrowserManager.m_history || null; } catch (_) { return null; } };
  let timer = 0, tries = 300;
  const keep = () => {
    const r = router();
    if (r) { try { new steam.Function('router', KEEP)(r); } catch (e) { console.warn("[stellar] couldn't look after Steam's navigation:", e); } }
    else if (tries-- > 0) timer = setTimeout(keep, 100);
  };
  window.__stellarNavigation = { stop() {
    clearTimeout(timer);
    try { const r = router(); if (r && r.__stellarRestore) r.__stellarRestore(); } catch (_) {}
    delete window.__stellarNavigation;
  } };
  keep();
})();"#;
    InjectionSet {
        id: STEAM_NAVIGATION_SET_ID.into(),
        matcher: client_windows(),
        items: vec![Injection::script("keep", JS, World::Main)],
        teardown: Some((
            World::Main,
            "if (window.__stellarNavigation) window.__stellarNavigation.stop();".into(),
        )),
    }
}

/// Set id for fitting Steam's dropdown windows to a theme's menus.
pub const MENU_FIT_SET_ID: &str = "stellar:menu-fit";

/// Steam's dropdowns ("Steam Root Menu", "Store Supernav", context menus) are
/// small windows Steam sizes to their content as they open. A theme that
/// makes a menu bigger (padding, fonts) and lands a moment later leaves the
/// window too small, and the menu is cut off. While a theme is on, each such
/// window is grown to fit its content (never shrunk; capped at the screen's
/// edge) through Steam's own window call, which lives in the page's world.
/// Measures the layout, not Steam's class names.
fn menu_fit_set() -> InjectionSet {
    const JS: &str = r#"(() => {
  if (window.__stellarMenuFit) return;
  const DROPDOWN = /(?:Menu|Supernav)$/;
  const rejectScrolling = (el) => {
    const o = getComputedStyle(el);
    return /auto|scroll/.test(o.overflowY + o.overflowX) ? NodeFilter.FILTER_REJECT : NodeFilter.FILTER_ACCEPT;
  };
  const fit = () => {
    const win = window.SteamClient && SteamClient.Window;
    if (!win || typeof win.ResizeTo !== 'function' || !document.body) return;
    if (!DROPDOWN.test(document.title) || document.visibilityState !== 'visible') return;
    // How far the content reaches; a list that scrolls counts as its own box.
    let w = 0, h = 0, n = 0;
    const walk = document.createTreeWalker(document.body, NodeFilter.SHOW_ELEMENT, { acceptNode: (el) => (el === document.body ? NodeFilter.FILTER_ACCEPT : rejectScrolling(el)) });
    for (let el = walk.currentNode; el && n < 3000; el = walk.nextNode(), n++) {
      const r = el.getBoundingClientRect();
      if (r.width > 0 && r.height > 0) { if (r.right > w) w = r.right; if (r.bottom > h) h = r.bottom; }
    }
    const maxW = Math.floor((screen.availLeft || 0) + screen.availWidth - window.screenX - 4);
    const maxH = Math.floor((screen.availTop || 0) + screen.availHeight - window.screenY - 4);
    const needW = Math.min(Math.ceil(w), Math.max(maxW, innerWidth));
    const needH = Math.min(Math.ceil(h), Math.max(maxH, innerHeight));
    if (needW > innerWidth + 1 || needH > innerHeight + 1) {
      try { win.ResizeTo(Math.max(needW, innerWidth), Math.max(needH, innerHeight), true); } catch (_) {}
    }
  };
  let timers = [];
  const soon = () => { timers.forEach(clearTimeout); timers = [0, 60, 160, 320, 520].map((t) => setTimeout(fit, t)); };
  const seen = new MutationObserver(soon);
  const start = () => {
    seen.observe(document.documentElement, { subtree: true, childList: true, attributes: true, attributeFilter: ['class', 'style'] });
    soon();
  };
  // A theme's stylesheet or font can finish loading well after the menu
  // opened (a slow disk, a busy machine): measure again when one does.
  const loaded = (e) => { if (e.target && (e.target.tagName === 'LINK' || e.target.tagName === 'STYLE')) soon(); };
  document.addEventListener('visibilitychange', soon);
  document.addEventListener('load', loaded, true);
  if (document.fonts) document.fonts.addEventListener('loadingdone', soon);
  window.__stellarMenuFit = { stop() {
    seen.disconnect(); timers.forEach(clearTimeout);
    document.removeEventListener('visibilitychange', soon);
    document.removeEventListener('load', loaded, true);
    if (document.fonts) document.fonts.removeEventListener('loadingdone', soon);
    delete window.__stellarMenuFit;
  } };
  if (document.documentElement) start(); else document.addEventListener('readystatechange', start, { once: true });
})();"#;
    let windows = TargetMatcher::Kinds(vec![PageKind::Menu, PageKind::Other]);
    InjectionSet {
        id: MENU_FIT_SET_ID.into(),
        matcher: windows,
        items: vec![Injection::script("fit", JS, World::Main)],
        teardown: Some((
            World::Main,
            "if (window.__stellarMenuFit) window.__stellarMenuFit.stop();".into(),
        )),
    }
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

fn compile_theme(
    pkg: &Package,
    base: Option<&Package>,
    order: usize,
    delivery: Delivery,
) -> InjectionSet {
    let id = &pkg.manifest.id;
    let mut items = Vec::new();
    let mut matchers = Vec::new();
    // The base's CSS first, so this theme's own CSS wins cascade ties.
    for (layer, source) in base.into_iter().map(|b| ("base-", b)).chain([("", pkg)]) {
        for (bi, block) in source.manifest.inject.iter().enumerate() {
            // A Millennium theme's windows link its files themselves
            // (`add_millennium`); only web pages take its CSS inline.
            // Unless linked files can't reach them.
            if source.millennium.is_some()
                && delivery == Delivery::Linked
                && !web_only(&block.targets)
            {
                continue;
            }
            let m = theme_matcher(&block.targets);
            matchers.push(m.clone());
            for file in &block.css {
                let css = match (source.files.get(file), &source.millennium) {
                    (Some(css), _) => css.clone(),
                    (None, Some(mt)) => inline_css(mt, file),
                    (None, None) => String::new(),
                };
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

/// Readable names for Steam's hashed classes, for the ones the theme uses,
/// first in the set so patches matching on classes see them too. For any
/// theme: Stellar themes are written against readable names as well.
fn add_class_aliases(
    set: &mut InjectionSet,
    pkg: &Package,
    base: Option<&Package>,
    classes: &crate::classes::ClassMap,
    order: usize,
) {
    let mut used = std::collections::BTreeSet::new();
    match &pkg.millennium {
        // Its stylesheets are read from its folder (they aren't loaded), and
        // its patches match windows by class too.
        Some(m) => {
            used = (*crate::classes::theme_class_names(&m.root, &m.rev)).clone();
            for p in &m.patches {
                crate::classes::collect_class_names(&p.pattern, &mut used);
            }
        }
        None => {
            for source in base.into_iter().chain([pkg]) {
                for (file, css) in &source.files {
                    if file.to_ascii_lowercase().ends_with(".css") {
                        crate::classes::collect_class_names(css, &mut used);
                    }
                }
            }
        }
    }
    let map = classes.restricted(&used);
    if map.is_empty() {
        return;
    }
    set.matcher = TargetMatcher::AnyOf(vec![set.matcher.clone(), client_windows()]);
    set.items.insert(
        0,
        Injection::script(
            format!("{order:02}-millennium-classes"),
            crate::classes::alias_js("theme", &map),
            World::Isolated("stellar".into()),
        )
        .only(client_windows()),
    );
    set.teardown = Some(match set.teardown.take() {
        Some((w, js)) => (w, format!("{js}\n{}", crate::classes::unalias_js("theme"))),
        None => (
            World::Isolated("stellar".into()),
            crate::classes::unalias_js("theme"),
        ),
    });
}

/// A Millennium theme's stylesheet, bundled for inline delivery (imports,
/// images and fonts pulled in, as for Stellar themes). The bundle cache keeps
/// unchanged themes from being bundled again on every change.
fn inline_css(m: &crate::library::MillenniumTheme, file: &str) -> String {
    let read = || -> Result<String, String> {
        let real = m
            .root
            .join(file)
            .canonicalize()
            .map_err(|e| format!("`{file}`: {e}"))?;
        if !real.starts_with(&m.root) {
            return Err(format!("`{file}` resolves outside the theme"));
        }
        let len = real.metadata().map_err(|e| e.to_string())?.len();
        if len > crate::library::MAX_FILE {
            return Err(format!("`{file}` is {len} bytes"));
        }
        let text = std::fs::read_to_string(&real).map_err(|e| e.to_string())?;
        Ok(crate::bundle::bundle_css_cached(&m.root, file, &text)?.css)
    };
    read().unwrap_or_else(|e| {
        tracing::warn!(theme = %m.name, %e, "couldn't read a stylesheet");
        String::new()
    })
}

/// Add a Millennium theme's patches to its set, as Millennium applies them.
///
/// Every Steam window gets a small loader. It links the stylesheets of each
/// patch whose pattern matches the window (by title, address or a selector
/// its page contains, checked again as the window changes) from the theme's
/// `https://millennium.host/v1/themes/<folder>/` address, which Stellar
/// answers. So each file is fetched once and cached by the browser, as under
/// Millennium, instead of being copied into every window. Scripts load the
/// same way, as ES modules in the page's own world, once `allowed`.
fn add_millennium(
    set: &mut InjectionSet,
    pkg: &Package,
    m: &crate::library::MillenniumTheme,
    order: usize,
    allowed: bool,
) {
    let base = format!(
        "{}{}/~r{}/",
        crate::millennium::HOST,
        encode_segment(&m.folder),
        m.rev
    );
    let css: Vec<_> = m
        .patches
        .iter()
        .filter(|p| !p.css.is_empty())
        .map(|p| (p.pattern.as_str(), p.css.as_slice()))
        .collect();
    let clients = client_windows();
    let mut matchers = vec![set.matcher.clone(), clients.clone()];
    if !css.is_empty() {
        set.items.push(
            Injection::script(
                format!("{order:02}-millennium-css"),
                patch_loader_js(&pkg.manifest.id, &base, &css, false),
                World::Isolated("stellar".into()),
            )
            .only(clients.clone()),
        );
        // Turning the theme off takes its links out again.
        let remove = unlink_js(&pkg.manifest.id);
        set.teardown = Some(match set.teardown.take() {
            Some((w, js)) => (w, format!("{js}\n{remove}")),
            None => (World::Isolated("stellar".into()), remove),
        });
    }
    let js: Vec<_> = m
        .patches
        .iter()
        .filter(|p| !p.js.is_empty())
        .map(|p| (p.pattern.as_str(), p.js.as_slice()))
        .collect();
    if allowed && !js.is_empty() {
        // Scripts may also be for Steam's web pages (a pattern on their URL).
        let web: Vec<TargetMatcher> = pkg
            .manifest
            .inject
            .iter()
            .filter(|b| web_only(&b.targets))
            .map(|b| theme_matcher(&b.targets))
            .collect();
        let mut reach = vec![clients];
        reach.extend(web);
        let reach = TargetMatcher::AnyOf(reach);
        set.items.push(
            Injection::script(
                format!("{order:02}-millennium-js"),
                patch_loader_js(&pkg.manifest.id, &base, &js, true),
                World::Main,
            )
            .only(reach.clone()),
        );
        matchers.push(reach);
    }
    set.matcher = TargetMatcher::AnyOf(matchers);
}

/// One path segment, percent-encoded for a URL.
fn encode_segment(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// The in-window loader for a theme's patches: `scripts` false links
/// stylesheets (isolated world), true imports entry modules (page world).
///
/// A patch applies when its pattern, as a regular expression, matches the
/// window's title or address, or, as a CSS selector, matches something in
/// its page. Windows are checked when the loader starts and again (at most
/// every 150 ms) as they change, until every patch has applied. Each file is
/// added once per window. Stylesheets are kept after Steam's own (other
/// Stellar elements may follow them), so Steam's later stylesheets don't
/// out-rank them.
pub fn patch_loader_js(
    theme: &str,
    base: &str,
    patches: &[(&str, &[String])],
    scripts: bool,
) -> String {
    let json = |v: serde_json::Value| v.to_string();
    let patches: Vec<serde_json::Value> = patches
        .iter()
        .map(|(p, files)| serde_json::json!({ "p": p, "f": files }))
        .collect();
    format!(
        r#"(() => {{
  const THEME = {theme}, BASE = {base}, PATCHES = {patches}, SCRIPTS = {scripts};
  const reg = (window.__stellarMillennium ||= {{}});
  const KEY = THEME + (SCRIPTS ? ':js' : ':css');
  const old = reg[KEY];
  if (old && old.base === BASE) {{ old.check(); return; }}
  if (old) old.stop();
  const added = new Set(), pending = PATCHES.map((_, i) => i), links = [];
  const url = (file) => BASE + file.split('/').map(encodeURIComponent).join('/');
  // As Millennium matches: the pattern as a regular expression against the
  // window's title, or as text within one of the classes on its <html> or
  // <body> (".ModalDialogPopup"). "^Steam$" also means the games list window.
  // Steam's web pages match by address too (their patches name URLs).
  const web = location.protocol === 'https:' && location.hostname !== 'steamloopback.host';
  const matches = (pattern) => {{
    const classes = [document.documentElement, document.body]
      .flatMap((el) => (el ? [...el.classList] : []))
      .map((c) => '.' + c);
    for (const p of pattern === '^Steam$' ? [pattern, '^Steam Games List$'] : [pattern]) {{
      try {{ const re = new RegExp(p); if (re.test(document.title) || (web && re.test(location.href))) return true; }} catch (_) {{}}
      if (classes.some((c) => c.includes(p))) return true;
    }}
    return false;
  }};
  // After every element that isn't Stellar's: other Stellar styles keep
  // themselves last the same way, and each lets the other's stay there.
  // Only stylesheets count: moving a link makes the browser apply it again,
  // so scripts a page adds to <head> leave the links where they are.
  const ours = (el) => el.hasAttribute('data-stellar');
  const sheet = (el) => el.tagName === 'STYLE' || (el.tagName === 'LINK' && /\bstylesheet\b/i.test(el.rel));
  const last = () => {{
    const head = document.head;
    if (!head || !links.length) return;
    const kids = [...head.children];
    let foreign = -1;
    kids.forEach((el, i) => {{ if (!ours(el) && sheet(el)) foreign = i; }});
    if (links.every((el) => el.parentNode === head && kids.indexOf(el) > foreign)) return;
    for (const el of links) head.appendChild(el);
  }};
  // A file that fails to load (its window was linked before Stellar could
  // answer for it) is tried again a few times, a little later each time.
  let stopped = false;
  const again = (n, retry) => {{ if (n < 4 && !stopped) setTimeout(() => {{ if (!stopped) retry(n + 1); }}, 500 * 2 ** n); }};
  const add = (file) => {{
    if (SCRIPTS) {{
      const load = (n) => import(url(file) + (n ? '?retry=' + n : '')).catch((e) => {{
        if (n >= 3) console.error('[stellar] ' + THEME + ': ' + file, e);
        again(n, load);
      }});
      load(0);
      return;
    }}
    const el = document.createElement('link');
    el.rel = 'stylesheet';
    el.href = url(file);
    el.onerror = () => {{
      let n = 0;
      const retry = (k) => {{ n = k; el.href = url(file) + '?retry=' + k; }};
      el.onerror = () => again(n, retry);
      again(0, retry);
    }};
    el.setAttribute('data-stellar-millennium', THEME);
    el.setAttribute('data-stellar', 'millennium/' + THEME + '/' + file);
    links.push(el);
    (document.head || document.documentElement).appendChild(el);
  }};
  let watcher = null, headWatcher = null, timer = 0, quick = 20;
  const check = () => {{
    if (!document.documentElement) return;
    for (const i of pending.slice()) {{
      if (!matches(PATCHES[i].p)) continue;
      pending.splice(pending.indexOf(i), 1);
      for (const f of PATCHES[i].f) if (!added.has(f)) {{ added.add(f); add(f); }}
    }}
    last();
    if (!pending.length && watcher) {{ watcher.disconnect(); watcher = null; }}
    else watch();
    if (!SCRIPTS && links.length && !headWatcher && document.head) {{
      headWatcher = new MutationObserver(last);
      headWatcher.observe(document.head, {{ childList: true, subtree: true, attributes: true, attributeFilter: ['rel'] }});
    }}
  }};
  // Steam names a window and fills it in just after opening it, so a new
  // window's first changes are acted on before the browser draws them; from
  // then on, at most every 150 ms.
  const soon = () => {{
    if (timer) return;
    if (quick-- > 0) check();
    else timer = setTimeout(() => {{ timer = 0; check(); }}, 150);
  }};
  // Only the title and the <html>/<body> classes matter (Steam fills a
  // popup's in after opening it), so only those are watched.
  const watch = () => {{
    const root = document.documentElement;
    if (!watcher || !root) return;
    watcher.observe(root, {{ childList: true, attributes: true, attributeFilter: ['class'] }});
    if (document.head) watcher.observe(document.head, {{ subtree: true, childList: true, characterData: true }});
    if (document.body) watcher.observe(document.body, {{ attributes: true, attributeFilter: ['class'] }});
  }};
  const start = () => {{
    check();
    if (pending.length && !watcher) {{
      watcher = new MutationObserver(soon);
      watch();
    }}
  }};
  reg[KEY] = {{
    base: BASE,
    check,
    stop() {{
      stopped = true;
      if (watcher) watcher.disconnect();
      if (headWatcher) headWatcher.disconnect();
      clearTimeout(timer);
      for (const el of links) el.remove();
      delete reg[KEY];
    }},
  }};
  if (document.documentElement) start();
  else document.addEventListener('readystatechange', start, {{ once: true }});
}})();"#,
        theme = json(theme.into()),
        base = json(base.into()),
        patches = json(serde_json::Value::Array(patches)),
        scripts = scripts,
    )
}

/// Takes a Millennium theme's linked stylesheets out of a window.
fn unlink_js(theme: &str) -> String {
    let theme = serde_json::to_string(theme).unwrap_or_else(|_| "\"\"".into());
    format!(
        r#"    {{
      const KEY = {theme} + ':css', reg = window.__stellarMillennium;
      if (reg && reg[KEY]) reg[KEY].stop();
      for (const el of document.querySelectorAll('link[data-stellar-millennium]')) if (el.getAttribute('data-stellar-millennium') === {theme}) el.remove();
    }}"#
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
