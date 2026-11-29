//! A Millennium theme (skin.json, ES module scripts) in a live Chromium
//! standing in for Steam: its CSS applies at once; its scripts run in the
//! page's own world only after the user allows them.

#![allow(clippy::unwrap_used)]

use std::time::Duration;

use serde_json::json;
use stellar_core::{IdentityPolicy, LocatorConfig, SupervisorConfig};
use stellar_loader::{Config, Paths};
use stellar_manifest::Permission;
use stellar_runtime::{Host, HostConfig, RouteTable};
use stellar_testkit::{self as kit, Browser, Fixtures, require_chrome};

fn write(path: &std::path::Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_millennium_theme_runs_its_scripts_once_allowed() {
    let chrome = require_chrome!();
    let home = tempfile::tempdir().unwrap();
    let paths = Paths::new(home.path());
    paths.ensure().unwrap();

    // A theme as Millennium would have it: CSS, and ES modules that import
    // each other and use top-level await.
    let dir = paths.themes().join("Moon-Dust-main");
    write(
        &dir.join("skin.json"),
        r#"{"name": "Moon Dust", "author": "someone",
            "Patches": [{"MatchRegexString": "^Steam$", "TargetCss": "main.css", "TargetJs": "js/main.js"}]}"#,
    );
    write(&dir.join("main.css"), "html { --moon-dust: 1; }");
    write(
        &dir.join("js/main.js"),
        "import { mark } from './lib/mark.js';\nimport './side.js';\nawait Promise.resolve();\nmark('ran');\n",
    );
    write(
        &dir.join("js/lib/mark.js"),
        "export const mark = (v) => { document.documentElement.dataset.moon = v + (window.MOON_SIDE || '') + (typeof SteamFake); };\n",
    );
    write(&dir.join("js/side.js"), "window.MOON_SIDE = '+side';\n");
    Config {
        enabled: vec!["theme:moon-dust".into()],
        ..Config::default()
    }
    .save(&paths.config_file())
    .unwrap();

    let fixtures = Fixtures::start().await;
    let browser = Browser::launch(&chrome, 0, kit::STEAM_UA).await;
    let test = browser.connect().await;
    let (_id, page) = kit::open_page(&test, &fixtures.url("/library")).await;
    // Something only Steam's own world has: the scripts must see it.
    kit::eval(&page, "window.SteamFake = {}; true").await;

    let host = Host::start(HostConfig {
        paths: paths.clone(),
        supervisor: SupervisorConfig {
            locator: LocatorConfig::direct(browser.addr, IdentityPolicy::Steam),
            profile: fixtures.profile(),
            ..Default::default()
        },
        routes: RouteTable::default(),
        watch: false,
        debounce: Duration::from_millis(100),
        steam_root: None,
        http: None,
    })
    .unwrap();

    // CSS at once; scripts waiting for the user.
    kit::eventually(
        &page,
        "getComputedStyle(document.documentElement).getPropertyValue('--moon-dust').trim()",
        json!("1"),
    )
    .await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(
        kit::eval(&page, "document.documentElement.dataset.moon || null").await,
        json!(null),
        "scripts don't run before they're allowed"
    );
    let view = host
        .state()
        .packages
        .into_iter()
        .find(|p| p.id == "theme:moon-dust")
        .unwrap();
    assert_eq!(view.state, "active");
    assert_eq!(view.needs, vec![Permission::MainWorld]);
    assert!(view.exclusive);

    // Allowed: the modules load, resolve each other, and run in Steam's world.
    host.grant("theme:moon-dust", Permission::MainWorld, true)
        .await
        .unwrap();
    kit::eventually(
        &page,
        "document.documentElement.dataset.moon || null",
        json!("ran+sideobject"),
    )
    .await;
    assert!(
        host.state()
            .packages
            .iter()
            .find(|p| p.id == "theme:moon-dust")
            .unwrap()
            .needs
            .is_empty()
    );
    host.shutdown().await;
}
