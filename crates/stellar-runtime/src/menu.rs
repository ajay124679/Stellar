//! Stellar's button and panel inside Steam's main window (`steam_menu.js`).
//!
//! Part of the engine, not a plugin: it has its own isolated world and its
//! own host function, which exists only in that world. It can do what this
//! module answers and nothing else: read the package list, switch packages,
//! set a theme's own options, and ask for Stellar's window. It never grants
//! a permission: a plugin that needs one waits, as always, until that is
//! allowed in Stellar's window.
//!
//! Steam's page (themes' scripts, plugins with `dom-write`) shares the DOM
//! with it, so the script answers only to real clicks and key presses
//! (`isTrusted`), in a closed shadow root.

use serde::Deserialize;
use serde_json::{Value, json};
use stellar_core::{Injection, InjectionSet, PageKind, TargetMatcher, World};
use stellar_manifest::Kind;

use crate::host::HostState;

pub(crate) const MENU_SET_ID: &str = "stellar:menu";
pub(crate) const MENU_WORLD: &str = "stellar-menu";

/// What to inject. `binding` is the host function's name.
pub(crate) fn compile_menu(binding: &str) -> InjectionSet {
    let world = World::Isolated(MENU_WORLD.into());
    let js = include_str!("steam_menu.js").replace("__STELLAR_MENU_BINDING__", binding);
    InjectionSet {
        id: MENU_SET_ID.into(),
        matcher: TargetMatcher::Kinds(vec![PageKind::MainWindow]),
        items: vec![
            Injection::Binding {
                key: "host".into(),
                name: binding.to_owned(),
                world: MENU_WORLD.into(),
            },
            Injection::script("menu", js, world.clone()),
        ],
        teardown: Some((
            world,
            "globalThis.__stellarMenu && globalThis.__stellarMenu.remove();".into(),
        )),
    }
}

/// Stellar's window can be asked to open at one of these places.
pub const VIEWS: [&str; 7] = [
    "overview", "library", "workshop", "css", "trust", "activity", "system",
];

/// What the panel asked for.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum MenuOp {
    State,
    SetEnabled {
        id: String,
        on: bool,
    },
    SetOption {
        id: String,
        name: String,
        value: Option<String>,
    },
    QuickCss(bool),
    Open(String),
}

#[derive(Deserialize)]
struct Call {
    id: u64,
    op: String,
    #[serde(default)]
    args: Value,
}

/// Read one call: its number, to answer it, and what it asks.
pub(crate) fn parse(payload: &str) -> Option<(u64, Result<MenuOp, String>)> {
    if payload.len() > 16 * 1024 {
        return None;
    }
    let call: Call = serde_json::from_str(payload).ok()?;
    let text = |k: &str| call.args[k].as_str().map(str::to_owned);
    let op = match call.op.as_str() {
        "state" => Some(MenuOp::State),
        "set" => text("id")
            .zip(call.args["on"].as_bool())
            .map(|(id, on)| MenuOp::SetEnabled { id, on }),
        "option" => text("id")
            .zip(text("name"))
            .map(|(id, name)| MenuOp::SetOption {
                id,
                name,
                value: text("value"),
            }),
        "quick" => call.args["on"].as_bool().map(MenuOp::QuickCss),
        "open" => text("view")
            .filter(|v| VIEWS.contains(&v.as_str()))
            .map(MenuOp::Open),
        _ => None,
    };
    Some((call.id, op.ok_or_else(|| "bad request".to_owned())))
}

/// What the panel shows: names, versions and switches. No paths, no logs.
pub(crate) fn view(s: &HostState) -> Value {
    let list = |kind: Kind| -> Vec<Value> {
        s.packages
            .iter()
            .filter(|p| p.kind == kind)
            .map(|p| {
                json!({
                    "id": p.id,
                    "name": p.name,
                    "version": p.version,
                    "by": p.authors.first(),
                    "about": p.description,
                    "on": p.enabled,
                    "waiting": !p.needs.is_empty(),
                    "full": p.exclusive,
                    "options": p.options,
                })
            })
            .collect()
    };
    json!({
        "version": env!("CARGO_PKG_VERSION"),
        "themes": list(Kind::Theme),
        "plugins": list(Kind::Plugin),
        "quick": { "on": s.quick.on, "used": s.quick.steam > 0 || s.quick.web > 0 },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_known_requests_are_read() {
        let op = |s: &str| parse(s).map(|(id, r)| (id, r.ok()));
        assert_eq!(
            op(r#"{"id":1,"op":"state"}"#),
            Some((1, Some(MenuOp::State)))
        );
        assert_eq!(
            op(r#"{"id":2,"op":"set","args":{"id":"theme:aika","on":true}}"#),
            Some((
                2,
                Some(MenuOp::SetEnabled {
                    id: "theme:aika".into(),
                    on: true
                })
            ))
        );
        assert_eq!(
            op(r#"{"id":3,"op":"option","args":{"id":"theme:aika","name":"Top bar"}}"#),
            Some((
                3,
                Some(MenuOp::SetOption {
                    id: "theme:aika".into(),
                    name: "Top bar".into(),
                    value: None
                })
            ))
        );
        for refused in [
            r#"{"id":4,"op":"grant","args":{"id":"plugin:x","permission":"cookies"}}"#,
            r#"{"id":4,"op":"open","args":{"view":"https://example.com"}}"#,
            r#"{"id":4,"op":"set","args":{"id":"theme:aika"}}"#,
            r#"{"id":4,"op":"remove","args":{"id":"theme:aika"}}"#,
        ] {
            assert_eq!(op(refused), Some((4, None)), "{refused}");
        }
        assert_eq!(op("nonsense"), None);
    }

    #[test]
    fn lives_in_its_own_world_in_the_main_window_only() {
        let set = compile_menu("__stellar_abc");
        assert!(set.matcher.matches(PageKind::MainWindow, "Steam", ""));
        for kind in PageKind::ALL {
            if kind != PageKind::MainWindow {
                assert!(!set.matcher.matches(kind, "Steam", "https://x/"), "{kind}");
            }
        }
        let Injection::Script { source, world, .. } = &set.items[1] else {
            panic!("the script comes second");
        };
        assert_eq!(*world, World::Isolated("stellar-menu".into()));
        assert!(source.contains("__stellar_abc") && !source.contains("__STELLAR_MENU"));
    }
}
