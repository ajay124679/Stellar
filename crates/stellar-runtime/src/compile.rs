//! Plugins → injection sets.

use std::collections::HashMap;
use std::hash::{BuildHasher, Hasher};

use serde::{Deserialize, Serialize};
use stellar_core::{Injection, InjectionSet, PageKind, TargetMatcher, World};
use stellar_loader::{Config, Library, Package, theme_matcher};
use stellar_manifest::{Kind, Permission, Risk};

use crate::scan::{self, Finding};

/// URL patterns that drive `onLibraryLoad` / `onGamePageLoad`.
///
/// **(unverified on Steam)** — these mirror the routes of the 2023+ React
/// client as publicly documented by the modding community. They are data so
/// they can be corrected without recompiling.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RouteTable {
    /// Substring identifying the library route.
    pub library: String,
    /// Regex with one capture group for the app id.
    pub game: String,
}

impl Default for RouteTable {
    fn default() -> Self {
        Self {
            library: "/routes/library".into(),
            game: r"/routes/library/app/(\d+)".into(),
        }
    }
}

/// Why a plugin is or isn't running.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "kebab-case")]
pub enum PluginStatus {
    Disabled,
    Active,
    /// Enabled, but waiting for the user to grant sensitive permissions.
    Blocked {
        needs: Vec<Permission>,
    },
}

#[derive(Debug, Clone, Default)]
pub struct PluginPlan {
    pub sets: Vec<InjectionSet>,
    pub status: HashMap<String, PluginStatus>,
    pub findings: HashMap<String, Vec<Finding>>,
    /// Binding name → qualified plugin id, for authenticating host calls.
    pub bindings: HashMap<String, String>,
}

/// The isolated world a plugin runs in.
pub fn plugin_world(id: &str) -> String {
    format!("stellar:plugin:{id}")
}

/// Random-per-process binding names. Stable for the life of the host, so
/// recompiling unrelated packages never changes a plugin's revision.
#[derive(Debug, Default)]
pub struct BindingTokens(HashMap<String, String>);

impl BindingTokens {
    pub fn get(&mut self, qualified_id: &str) -> String {
        self.0
            .entry(qualified_id.to_owned())
            .or_insert_with(|| {
                // 128 bits from the std per-process random hasher keys.
                let mut a = std::collections::hash_map::RandomState::new().build_hasher();
                a.write(qualified_id.as_bytes());
                let mut b = std::collections::hash_map::RandomState::new().build_hasher();
                b.write_u64(a.finish());
                format!("__stellar_{:016x}{:016x}", a.finish(), b.finish())
            })
            .clone()
    }
}

/// Compile every *enabled* plugin. Disabled and blocked plugins produce no
/// sets but are reported in `status`.
pub fn compile_plugins(
    lib: &Library,
    cfg: &Config,
    routes: &RouteTable,
    tokens: &mut BindingTokens,
) -> PluginPlan {
    let mut plan = PluginPlan::default();
    for pkg in lib
        .packages
        .iter()
        .filter(|p| p.manifest.kind == Kind::Plugin)
    {
        let qid = pkg.qualified_id();
        let declared = &pkg.manifest.permissions;
        let findings: Vec<Finding> = pkg
            .files
            .iter()
            .filter(|(f, _)| f.ends_with(".js"))
            .flat_map(|(f, src)| scan::scan(f, src, declared))
            .collect();
        plan.findings.insert(qid.clone(), findings);

        if !cfg.is_enabled(&qid) {
            plan.status.insert(qid, PluginStatus::Disabled);
            continue;
        }
        let granted = cfg.granted(&qid);
        let needs: Vec<Permission> = declared
            .iter()
            .copied()
            .filter(|p| p.risk() == Risk::Sensitive && !granted.contains(p))
            .collect();
        if !needs.is_empty() {
            plan.status.insert(qid, PluginStatus::Blocked { needs });
            continue;
        }

        let binding = tokens.get(&qid);
        plan.sets.push(compile_plugin(pkg, routes, &binding));
        plan.bindings.insert(binding, qid.clone());
        plan.status.insert(qid, PluginStatus::Active);
    }
    plan
}

fn compile_plugin(pkg: &Package, routes: &RouteTable, binding: &str) -> InjectionSet {
    let m = &pkg.manifest;
    let main_world = m.permissions.contains(&Permission::MainWorld);
    let world_name = plugin_world(&m.id);
    let world = if main_world {
        World::Main
    } else {
        World::Isolated(world_name.clone())
    };

    let mut items = Vec::new();
    if !main_world {
        // The main world has no context name to restrict a binding to, so
        // main-world plugins get no host channel (documented in ADR-0003).
        items.push(Injection::Binding {
            key: "host".into(),
            name: binding.into(),
            world: world_name,
        });
    }
    let mut matchers = Vec::new();
    for (bi, block) in m.inject.iter().enumerate() {
        let matcher = theme_matcher(&block.targets);
        matchers.push(matcher.clone());
        let files: Vec<(&str, &str)> = block
            .js
            .iter()
            .map(|f| {
                (
                    f.as_str(),
                    pkg.files.get(f).map(String::as_str).unwrap_or_default(),
                )
            })
            .collect();
        if files.is_empty() {
            continue;
        }
        let source = sdk_source(
            pkg,
            bi,
            routes,
            if main_world { "" } else { binding },
            &files,
        );
        items.push(Injection::Script {
            key: format!("b{bi}"),
            source,
            world: world.clone(),
            only: Some(matcher),
        });
    }

    // Plugins never run on remote web pages, whatever their targets say,
    // unless the user granted `web`: then only on the pages its `url:`
    // targets name (never in the main world, which has no guards).
    let windows = TargetMatcher::AllOf(vec![
        TargetMatcher::AnyOf(matchers),
        TargetMatcher::NotKinds(vec![PageKind::Web]),
    ]);
    let web_pages: Vec<TargetMatcher> = m
        .inject
        .iter()
        .flat_map(|b| &b.targets)
        .filter_map(|t| match t {
            stellar_manifest::Target::UrlContains(u) => Some(TargetMatcher::UrlContains(u.clone())),
            _ => None,
        })
        .collect();
    let matcher =
        if m.permissions.contains(&Permission::Web) && !main_world && !web_pages.is_empty() {
            TargetMatcher::AnyOf(vec![
                windows,
                TargetMatcher::AllOf(vec![
                    TargetMatcher::AnyOf(web_pages),
                    TargetMatcher::Kinds(vec![PageKind::Web]),
                ]),
            ])
        } else {
            windows
        };

    InjectionSet {
        id: pkg.qualified_id(),
        matcher,
        items,
        teardown: Some((
            world,
            "globalThis.__stellarUnload && globalThis.__stellarUnload('disabled');".into(),
        )),
    }
}

/// SDK + guards + one block's files, ready to inject.
fn sdk_source(
    pkg: &Package,
    block: usize,
    routes: &RouteTable,
    binding: &str,
    files: &[(&str, &str)],
) -> String {
    let m = &pkg.manifest;
    // Main-world plugins are trusted by explicit grant and must not have
    // guards installed — they would break Steam's own code.
    let main_world = m.permissions.contains(&Permission::MainWorld);
    let permissions: Vec<&str> = if main_world {
        Permission::ALL.iter().map(|p| p.as_str()).collect()
    } else {
        m.permissions.iter().map(|p| p.as_str()).collect()
    };
    let cfg = serde_json::json!({
        "id": m.id,
        "version": m.version.to_string(),
        "block": format!("b{block}"),
        "permissions": permissions,
        "binding": binding,
        "routes": routes,
        "page": { "kind": null },
    });
    let mut body = String::new();
    for (name, src) in files {
        let label = serde_json::to_string(name).unwrap_or_default();
        body.push_str(&format!(
            "try {{\n(function (stellar) {{\n\"use strict\";\n{src}\n}}).call(undefined, sdk);\n}} catch (e) {{\n  console.error(tag, {label}, e);\n  notify('log', {{ level: 'error', message: {label} + ': ' + (e && e.stack || e) }});\n}}\n"
        ));
    }
    // A page that loads anew runs this before its content exists (no
    // `<body>` yet). Plugin code runs once the page is parsed, so it always
    // finds what it's looking for, whether it arrived early or late.
    let body = format!(
        "const __stellarRun = () => {{\n{body}}};\nif (document.readyState === 'loading') {{\n  document.addEventListener('DOMContentLoaded', __stellarRun, {{ once: true }});\n  cleanups.push(() => document.removeEventListener('DOMContentLoaded', __stellarRun));\n}} else {{\n  __stellarRun();\n}}\n"
    );
    crate::SDK_JS
        .replacen("__STELLAR_CONFIG__", &cfg.to_string(), 1)
        .replacen("__STELLAR_PLUGIN_FILES__", &body, 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lib_with(perms: &str) -> (tempfile::TempDir, Library) {
        let dir = tempfile::tempdir().unwrap();
        let paths = stellar_loader::Paths::new(dir.path());
        let p = paths.plugins().join("clock");
        std::fs::create_dir_all(&p).unwrap();
        std::fs::write(
            p.join("stellar.toml"),
            format!("manifest = 1\nid = \"clock\"\nkind = \"plugin\"\nname = \"Clock\"\nversion = \"0.1.0\"\npermissions = [{perms}]\n[[inject]]\ntargets = [\"main-window\"]\njs = [\"main.js\"]\n"),
        )
        .unwrap();
        std::fs::write(p.join("main.js"), "stellar.onLibraryLoad(() => {});").unwrap();
        let lib = Library::scan(&paths, "x");
        assert!(lib.errors.is_empty(), "{:?}", lib.errors);
        (dir, lib)
    }

    #[test]
    fn web_pages_only_with_the_web_grant_and_only_those_named() {
        let dir = tempfile::tempdir().unwrap();
        let paths = stellar_loader::Paths::new(dir.path());
        let p = paths.plugins().join("cards");
        std::fs::create_dir_all(&p).unwrap();
        std::fs::write(
            p.join("stellar.toml"),
            "manifest = 1\nid = \"cards\"\nkind = \"plugin\"\nname = \"Cards\"\nversion = \"0.1.0\"\npermissions = [\"dom-write\", \"web\"]\n[[inject]]\ntargets = [\"main-window\", \"url:steamcommunity.com/id/\"]\njs = [\"main.js\"]\n",
        )
        .unwrap();
        std::fs::write(p.join("main.js"), "1;").unwrap();
        let lib = Library::scan(&paths, "x");
        let mut tokens = BindingTokens::default();
        let mut cfg = Config::default();
        cfg.set_enabled("plugin:cards", true);
        let plan = compile_plugins(&lib, &cfg, &RouteTable::default(), &mut tokens);
        assert_eq!(
            plan.status["plugin:cards"],
            PluginStatus::Blocked {
                needs: vec![Permission::Web]
            }
        );
        cfg.grant("plugin:cards", Permission::Web);
        let plan = compile_plugins(&lib, &cfg, &RouteTable::default(), &mut tokens);
        let m = &plan.sets[0].matcher;
        let profile = "https://steamcommunity.com/id/someone/";
        assert!(m.matches(PageKind::Web, "", profile));
        assert!(m.matches(PageKind::MainWindow, "Steam", ""));
        // Other web pages, and the store, stay off limits.
        assert!(!m.matches(PageKind::Web, "", "https://store.steampowered.com/app/730"));
        assert!(!m.matches(PageKind::Web, "", "https://example.com/"));
    }

    #[test]
    fn disabled_blocked_and_active() {
        let (_d, lib) = lib_with("\"storage\", \"cookies\"");
        let mut tokens = BindingTokens::default();
        let mut cfg = Config::default();
        let plan = compile_plugins(&lib, &cfg, &RouteTable::default(), &mut tokens);
        assert_eq!(plan.status["plugin:clock"], PluginStatus::Disabled);
        assert!(plan.sets.is_empty());

        cfg.set_enabled("plugin:clock", true);
        let plan = compile_plugins(&lib, &cfg, &RouteTable::default(), &mut tokens);
        assert_eq!(
            plan.status["plugin:clock"],
            PluginStatus::Blocked {
                needs: vec![Permission::Cookies]
            }
        );
        assert!(
            plan.sets.is_empty(),
            "sensitive permissions are never silently allowed"
        );

        cfg.grant("plugin:clock", Permission::Cookies);
        let plan = compile_plugins(&lib, &cfg, &RouteTable::default(), &mut tokens);
        assert_eq!(plan.status["plugin:clock"], PluginStatus::Active);
        let set = &plan.sets[0];
        assert!(
            !set.matcher.matches(PageKind::Web, "", ""),
            "never on web pages"
        );
        assert!(set.matcher.matches(PageKind::MainWindow, "", ""));
        let Injection::Binding { name, world, .. } = &set.items[0] else {
            panic!("binding first")
        };
        assert_eq!(world, "stellar:plugin:clock");
        assert_eq!(plan.bindings[name], "plugin:clock");
    }

    #[test]
    fn binding_tokens_are_stable_and_unguessable() {
        let mut t = BindingTokens::default();
        let a = t.get("plugin:a");
        assert_eq!(a, t.get("plugin:a"));
        assert_ne!(a, t.get("plugin:b"));
        assert_ne!(
            a,
            BindingTokens::default().get("plugin:a"),
            "differs between host runs"
        );
        assert_eq!(a.len(), "__stellar_".len() + 32);
    }

    #[test]
    fn recompiling_is_stable() {
        let (_d, lib) = lib_with("");
        let mut cfg = Config::default();
        cfg.set_enabled("plugin:clock", true);
        let mut tokens = BindingTokens::default();
        let a = compile_plugins(&lib, &cfg, &RouteTable::default(), &mut tokens).sets;
        let b = compile_plugins(&lib, &cfg, &RouteTable::default(), &mut tokens).sets;
        assert_eq!(a, b);
    }
}
