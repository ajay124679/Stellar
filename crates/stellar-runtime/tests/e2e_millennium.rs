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
        open_window: None,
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

/// Evaluate a promise-returning expression, polling until it gives `want`.
async fn eventually_async(
    session: &stellar_core::cdp::Session,
    expr: &str,
    want: serde_json::Value,
) {
    let mut last = serde_json::Value::Null;
    for _ in 0..100 {
        let r = session
            .call_raw(
                "Runtime.evaluate",
                json!({ "expression": expr, "awaitPromise": true, "returnByValue": true }),
            )
            .await
            .unwrap();
        last = r["result"]["value"].clone();
        if last == want {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("`{expr}` gave {last}, wanted {want}");
}

/// What Steam does with a dialog: the main window opens an `about:blank`
/// popup and renders into it. Returns a session on the popup.
async fn open_popup(
    test: &stellar_core::cdp::Connection,
    main: &stellar_core::cdp::Session,
    title: &str,
    body: &str,
) -> stellar_core::cdp::Session {
    let js = format!(
        "(() => {{ const w = window.open('about:blank', '_blank', 'width=400,height=300'); w.document.title = {t}; w.document.body.innerHTML = {b}; return !!w; }})()",
        t = serde_json::to_string(title).unwrap(),
        b = serde_json::to_string(body).unwrap()
    );
    let r = main
        .call_raw(
            "Runtime.evaluate",
            json!({ "expression": js, "userGesture": true, "returnByValue": true }),
        )
        .await
        .unwrap();
    assert_eq!(r["result"]["value"], json!(true), "popup blocked: {r}");
    for _ in 0..100 {
        let t = test
            .call(&stellar_core::cdp::commands::target::GetTargets {})
            .await
            .unwrap();
        if let Some(info) = t.target_infos.iter().find(|t| t.title == title) {
            return test.attach(&info.target_id).await.unwrap();
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("no popup titled {title}");
}

/// A 1×1 PNG.
const DOT: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4,
    0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0xf8, 0xcf, 0xc0, 0xf0,
    0x1f, 0x00, 0x05, 0x00, 0x01, 0xff, 0x89, 0x99, 0x3d, 0x1d, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45,
    0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn millennium_patches_link_files_into_the_windows_they_match() {
    let chrome = require_chrome!();
    stellar_testkit::init_tracing();
    let home = tempfile::tempdir().unwrap();
    let paths = Paths::new(home.path());
    paths.ensure().unwrap();

    // Patches by window title, and by a selector the window's page contains,
    // as Aika has them; a stylesheet with an @import and an image.
    let dir = paths.themes().join("Moon-Dust-main");
    write(
        &dir.join("skin.json"),
        r#"{"name": "Moon Dust", "author": "someone",
            "Patches": [
              {"MatchRegexString": "^Steam$", "TargetCss": "main.css"},
              {"MatchRegexString": ".ModalDialogPopup", "TargetCss": "dialog.css"}
            ]}"#,
    );
    write(
        &dir.join("main.css"),
        "@import './parts/colors.css';\nhtml { --moon-main: 1; }\n.libraryroot { background-image: url('img/dot.png'); }",
    );
    write(&dir.join("parts/colors.css"), "html { --moon-colors: 1; }");
    write(&dir.join("dialog.css"), "html { --moon-dialog: 1; }");
    std::fs::create_dir_all(dir.join("img")).unwrap();
    std::fs::write(dir.join("img/dot.png"), DOT).unwrap();
    // Design tokens on, as in a real install: their <style> keeps itself
    // last in <head> too, and the two must settle rather than leapfrog
    // (they once froze the window in an endless loop).
    Config {
        enabled: vec!["theme:moon-dust".into()],
        design_tokens: true,
        ..Config::default()
    }
    .save(&paths.config_file())
    .unwrap();

    let fixtures = Fixtures::start().await;
    let browser = Browser::launch(&chrome, 0, kit::STEAM_UA).await;
    let test = browser.connect().await;
    let (_id, main) = kit::open_page(&test, &fixtures.url("/library")).await;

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
        open_window: None,
    })
    .unwrap();

    let var = |name: &str| {
        format!(
            "getComputedStyle(document.documentElement).getPropertyValue('--moon-{name}').trim()"
        )
    };
    // The main window ("Steam") links main.css, whose @import loads too.
    kit::eventually(&main, &var("main"), json!("1")).await;
    kit::eventually(&main, &var("colors"), json!("1")).await;
    // Settled: the tokens and the link both stay, after Steam's own styles,
    // and a stylesheet Steam adds later is followed by them again.
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(
        kit::eval(&main, "document.head.lastElementChild.hasAttribute('data-stellar') && !!document.querySelector('style[data-stellar=\"stellar:tokens/tokens\"]')").await,
        json!(true)
    );
    kit::eval(&main, "document.head.appendChild(Object.assign(document.createElement('style'), { textContent: 'html { --steam-late: 1 }' })); true").await;
    kit::eventually(
        &main,
        "(() => { const kids = [...document.head.children]; const steam = kids.findIndex((e) => e.textContent.includes('--steam-late')); return kids.slice(steam + 1).filter((e) => e.hasAttribute('data-stellar')).length; })()",
        json!(2),
    )
    .await;
    let links = kit::eval(
        &main,
        "[...document.querySelectorAll('link[data-stellar-millennium]')].map((l) => l.href)",
    )
    .await;
    let links = links.as_array().unwrap();
    assert_eq!(links.len(), 1, "{links:?}");
    let href = links[0].as_str().unwrap();
    assert!(
        href.starts_with("https://millennium.host/v1/themes/Moon-Dust-main/~r")
            && href.ends_with("/main.css"),
        "{href}"
    );
    // No megabytes of inline CSS: the theme's files come by URL.
    assert_eq!(
        kit::eval(&main, "[...document.querySelectorAll('style[data-stellar]')].filter((s) => s.textContent.includes('moon-main')).length").await,
        json!(0)
    );
    // Its image resolves against the stylesheet's own address, and that
    // address answers with the image. (Requests Stellar answers itself don't
    // show in the page's resource timing, so decode it to be sure.)
    eventually_async(
        &main,
        "(async () => { const m = /url\\(\"(.+)\"\\)/.exec(getComputedStyle(document.querySelector('.libraryroot')).backgroundImage); if (!m || !m[1].startsWith('https://millennium.host/v1/themes/Moon-Dust-main/~r')) return 'bad url ' + (m && m[1]); const img = new Image(); img.src = m[1]; await img.decode(); return img.naturalWidth + 'x' + img.naturalHeight; })()",
        json!("1x1"),
    )
    .await;
    // The dialog patch didn't apply: this window has no .ModalDialogPopup.
    assert_eq!(kit::eval(&main, &var("dialog")).await, json!(""));

    // A window merely containing a dialog's element isn't a dialog: as under
    // Millennium, only the classes on <html> and <body> count.
    kit::eval(
        &main,
        "document.body.insertAdjacentHTML('beforeend', '<div class=\"ModalDialogPopup\"></div>'); true",
    )
    .await;
    // A dialog popup, as Steam opens one, gets dialog.css, and not main.css.
    let dialog = open_popup(&test, &main, "Properties", "<p>Settings</p>").await;
    kit::eval(
        &dialog,
        "document.body.className = 'DesktopUI ModalDialogPopup'; true",
    )
    .await;
    kit::eventually(&dialog, &var("dialog"), json!("1")).await;
    assert_eq!(kit::eval(&dialog, &var("main")).await, json!(""));
    // A popup without the selector gets neither.
    let plain = open_popup(&test, &main, "Some Popup", "<div class=\"other\">Hi</div>").await;
    tokio::time::sleep(Duration::from_millis(800)).await;
    assert_eq!(kit::eval(&plain, &var("dialog")).await, json!(""));
    assert_eq!(kit::eval(&plain, &var("main")).await, json!(""));
    // Classes arriving later still count, as with Steam filling a popup in.
    kit::eval(
        &plain,
        "document.documentElement.classList.add('ModalDialogPopup'); true",
    )
    .await;
    kit::eventually(&plain, &var("dialog"), json!("1")).await;
    // And the main window never took the dialog's file.
    assert_eq!(kit::eval(&main, &var("dialog")).await, json!(""));

    // The theme's own name works as its address too (themes refer to their
    // files that way), and other folders aren't served.
    eventually_async(
        &main,
        "(async () => [(await fetch('https://millennium.host/v1/themes/Moon%20Dust/dialog.css')).status, (await fetch('https://millennium.host/v1/themes/Elsewhere/dialog.css')).status].join())()",
        json!("200,404"),
    )
    .await;

    // Off: the links go.
    Config::default().save(&paths.config_file()).unwrap();
    host.reload();
    kit::eventually(
        &main,
        "document.querySelectorAll('link[data-stellar-millennium]').length",
        json!(0),
    )
    .await;
    kit::eventually(&main, &var("main"), json!("")).await;
    host.shutdown().await;
}

/// Where windows can't load the files Stellar serves (here: a window whose
/// policy allows only its own and inline styles), Millennium themes fall
/// back to inline CSS, so they still show.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn millennium_themes_go_inline_where_served_files_cant_load() {
    let chrome = require_chrome!();
    stellar_testkit::init_tracing();
    let home = tempfile::tempdir().unwrap();
    let paths = Paths::new(home.path());
    paths.ensure().unwrap();

    let dir = paths.themes().join("Moon-Dust-main");
    write(
        &dir.join("skin.json"),
        r#"{"name": "Moon Dust", "author": "someone",
            "Patches": [{"MatchRegexString": "^Steam$", "TargetCss": "main.css"}]}"#,
    );
    write(
        &dir.join("main.css"),
        "@import './parts/colors.css';\nhtml { --moon-main: 1; }",
    );
    write(&dir.join("parts/colors.css"), "html { --moon-colors: 1; }");
    Config {
        enabled: vec!["theme:moon-dust".into()],
        ..Config::default()
    }
    .save(&paths.config_file())
    .unwrap();

    let fixtures = Fixtures::start().await;
    let browser = Browser::launch(&chrome, 0, kit::STEAM_UA).await;
    let test = browser.connect().await;
    let (_id, main) = kit::open_page(&test, &fixtures.url("/library")).await;
    kit::eval(
        &main,
        "document.head.insertAdjacentHTML('afterbegin', `<meta http-equiv=\"Content-Security-Policy\" content=\"style-src 'self' 'unsafe-inline'\">`); true",
    )
    .await;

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
        open_window: None,
    })
    .unwrap();

    let var = |name: &str| {
        format!(
            "getComputedStyle(document.documentElement).getPropertyValue('--moon-{name}').trim()"
        )
    };
    // The probe fails (with retries, a few seconds), then the CSS comes inline,
    // its @import bundled in.
    for _ in 0..3 {
        if kit::eval(&main, &var("main")).await == json!("1") {
            break;
        }
        tokio::time::sleep(Duration::from_secs(3)).await;
    }
    kit::eventually(&main, &var("main"), json!("1")).await;
    kit::eventually(&main, &var("colors"), json!("1")).await;
    assert_eq!(
        kit::eval(
            &main,
            "document.querySelectorAll('link[data-stellar-millennium]').length"
        )
        .await,
        json!(0)
    );
    assert!(
        host.state()
            .logs
            .iter()
            .any(|l| l.level == "warn" && l.message.contains("inline")),
        "the fallback is in the activity log"
    );
    host.shutdown().await;
}

/// Steam builds that only put hashed classes on elements (late-2026 Windows,
/// Linux): Stellar reads Steam's class tables from `steamui/` and adds the
/// readable names the theme uses, so its rules (and its patches matching on
/// classes) apply; turning the theme off takes them away again.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn millennium_themes_get_readable_class_names_on_hashed_steam_builds() {
    let chrome = require_chrome!();
    let home = tempfile::tempdir().unwrap();
    let paths = Paths::new(home.path());
    paths.ensure().unwrap();
    let steam = tempfile::tempdir().unwrap();
    write(
        &steam.path().join("steamui/library.js"),
        r#"!function(){var e={};e.exports={BottomBar:"_3Z7VQ1IMk4E3HsHvrkLNgo",Unused:"_2UyOBeiSdBayaFdRa39N2O"};var t={};t.exports={ModalDialogPopup:"_1Ky59qmywxOUtNcI1cgmkX"}}();"#,
    );

    let dir = paths.themes().join("Moon-Dust-main");
    write(
        &dir.join("skin.json"),
        r#"{"name": "Moon Dust", "author": "someone",
            "Patches": [
              {"MatchRegexString": "^Steam$", "TargetCss": "main.css"},
              {"MatchRegexString": ".ModalDialogPopup", "TargetCss": "dialog.css"}
            ]}"#,
    );
    write(&dir.join("main.css"), "html .BottomBar { --moon-bar: 1; }");
    write(&dir.join("dialog.css"), "html { --moon-dialog: 1; }");
    Config {
        enabled: vec!["theme:moon-dust".into()],
        ..Config::default()
    }
    .save(&paths.config_file())
    .unwrap();

    let fixtures = Fixtures::start().await;
    let browser = Browser::launch(&chrome, 0, kit::STEAM_UA).await;
    let test = browser.connect().await;
    let (_id, main) = kit::open_page(&test, &fixtures.url("/library")).await;
    kit::eval(
        &main,
        "document.body.insertAdjacentHTML('beforeend', '<div id=\"bar\" class=\"_3Z7VQ1IMk4E3HsHvrkLNgo\"></div>'); true",
    )
    .await;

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
        steam_root: Some(steam.path().to_path_buf()),
        http: None,
        open_window: None,
    })
    .unwrap();

    let bar =
        "getComputedStyle(document.getElementById('bar')).getPropertyValue('--moon-bar').trim()";
    kit::eventually(&main, bar, json!("1")).await;
    assert_eq!(
        kit::eval(&main, "document.getElementById('bar').className").await,
        json!("_3Z7VQ1IMk4E3HsHvrkLNgo BottomBar")
    );
    // Elements Steam renders later, and React swapping a class back to the
    // bare hash, get the name again.
    kit::eval(
        &main,
        "document.body.insertAdjacentHTML('beforeend', '<div id=\"late\" class=\"_3Z7VQ1IMk4E3HsHvrkLNgo\"></div>'); document.getElementById('bar').className = '_3Z7VQ1IMk4E3HsHvrkLNgo'; true",
    )
    .await;
    kit::eventually(
        &main,
        "document.getElementById('late').classList.contains('BottomBar') && document.getElementById('bar').classList.contains('BottomBar')",
        json!(true),
    )
    .await;
    // A dialog whose <body> only has the hash is still a .ModalDialogPopup.
    let dialog = open_popup(&test, &main, "Properties", "<p>Settings</p>").await;
    kit::eval(
        &dialog,
        "document.body.className = 'DesktopUI _1Ky59qmywxOUtNcI1cgmkX'; true",
    )
    .await;
    kit::eventually(
        &dialog,
        "getComputedStyle(document.documentElement).getPropertyValue('--moon-dialog').trim()",
        json!("1"),
    )
    .await;

    // Off: Steam's classes are as they were.
    Config::default().save(&paths.config_file()).unwrap();
    host.reload();
    kit::eventually(
        &main,
        "document.getElementById('bar').className + '|' + document.getElementById('late').className",
        json!("_3Z7VQ1IMk4E3HsHvrkLNgo|_3Z7VQ1IMk4E3HsHvrkLNgo"),
    )
    .await;
    host.shutdown().await;
}

/// The December 2026 client (Vite/Rolldown): bundles carry no class tables
/// and every class is a new short hash. Stellar's shipped map gives those
/// elements the readable names and the old hashes themes were written
/// against, so the top bar, bottom bar and library are themed again.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn millennium_themes_work_on_steams_rolldown_build() {
    let chrome = require_chrome!();
    let home = tempfile::tempdir().unwrap();
    let paths = Paths::new(home.path());
    paths.ensure().unwrap();
    let steam = tempfile::tempdir().unwrap();
    write(
        &steam.path().join("steamui/library.js"),
        "import { o as e } from \"./chunk~f025431ab0.js\";\nvar l = `LSS0qxTFA50-`, u = `sVA9AvgOey4-`;\nexport { l as t };",
    );

    let dir = paths.themes().join("Moon-Dust-main");
    write(
        &dir.join("skin.json"),
        r#"{"name": "Moon Dust", "author": "someone",
            "Patches": [{"MatchRegexString": "^Steam$", "TargetCss": "main.css"}]}"#,
    );
    // Readable names (most themes) and an old hash (some themes) alike.
    write(
        &dir.join("main.css"),
        "html .OuterFrame { --moon-frame: 1; } html .BottomBar { --moon-bar: 1; } html ._1_yS5UP7el0aN4vntx3dx { --moon-container: 1; }",
    );
    Config {
        enabled: vec!["theme:moon-dust".into()],
        ..Config::default()
    }
    .save(&paths.config_file())
    .unwrap();

    let fixtures = Fixtures::start().await;
    let browser = Browser::launch(&chrome, 0, kit::STEAM_UA).await;
    let test = browser.connect().await;
    let (_id, main) = kit::open_page(&test, &fixtures.url("/library")).await;
    kit::eval(
        &main,
        "document.body.insertAdjacentHTML('beforeend', '<div id=\"frame\" class=\"sVA9AvgOey4-\"><div id=\"box\" class=\"DzHIT5Uwdts-\"><div id=\"bar\" class=\"LSS0qxTFA50-\"></div></div></div>'); true",
    )
    .await;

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
        steam_root: Some(steam.path().to_path_buf()),
        http: None,
        open_window: None,
    })
    .unwrap();

    let styled = "['frame','bar','box'].map(id => getComputedStyle(document.getElementById(id)).getPropertyValue(id === 'frame' ? '--moon-frame' : id === 'bar' ? '--moon-bar' : '--moon-container').trim()).join()";
    kit::eventually(&main, styled, json!("1,1,1")).await;
    assert_eq!(
        kit::eval(&main, "document.getElementById('bar').className").await,
        json!("LSS0qxTFA50- BottomBar")
    );

    // Off: Steam's classes are as they were.
    Config::default().save(&paths.config_file()).unwrap();
    host.reload();
    kit::eventually(
        &main,
        "['frame','box','bar'].map(id => document.getElementById(id).className).join('|')",
        json!("sVA9AvgOey4-|DzHIT5Uwdts-|LSS0qxTFA50-"),
    )
    .await;
    host.shutdown().await;
}

/// Steam sizes a dropdown window to its content as it opens; a theme that
/// makes the menu bigger would leave it cut off. With a theme on, Stellar
/// grows the window to fit (through Steam's own window call), never shrinks
/// it, and leaves other windows alone.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dropdown_windows_grow_to_fit_a_themes_bigger_menus() {
    let chrome = require_chrome!();
    let home = tempfile::tempdir().unwrap();
    let paths = Paths::new(home.path());
    paths.ensure().unwrap();
    let dir = paths.themes().join("Moon-Dust-main");
    write(
        &dir.join("skin.json"),
        r#"{"name": "Moon Dust", "author": "someone", "Patches": [{"MatchRegexString": "Menu$", "TargetCss": "menu.css"}]}"#,
    );
    write(&dir.join("menu.css"), ".item { height: 240px; }");
    Config {
        enabled: vec!["theme:moon-dust".into()],
        ..Config::default()
    }
    .save(&paths.config_file())
    .unwrap();

    let fixtures = Fixtures::start().await;
    let browser = Browser::launch(&chrome, 0, kit::STEAM_UA).await;
    let test = browser.connect().await;
    let (_id, main) = kit::open_page(&test, &fixtures.url("/library")).await;
    let fake = "window.SteamClient = { Window: { ResizeTo(w, h, css) { window.__resized = [Math.round(w), Math.round(h), css]; } } }; true";
    let items = "<div class=\"item\">Library</div><div class=\"item\">Store</div><div class=\"item\">Sign out</div>";
    let menu = open_popup(&test, &main, "Steam Root Menu", items).await;
    kit::eval(&menu, fake).await;
    let other = open_popup(&test, &main, "Properties", items).await;
    kit::eval(&other, fake).await;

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
        open_window: None,
    })
    .unwrap();

    // Rows taller than the window: it grows, to the screen's edge at most.
    kit::eventually(
        &menu,
        "(window.__resized || [0, 0])[1] > innerHeight && window.__resized[1] <= screen.availHeight",
        json!(true),
    )
    .await;
    assert_eq!(kit::eval(&menu, "window.__resized[2]").await, json!(true));
    // Not a dropdown: untouched.
    tokio::time::sleep(Duration::from_millis(700)).await;
    assert_eq!(
        kit::eval(&other, "window.__resized || null").await,
        json!(null)
    );
    host.shutdown().await;
}

/// Menus load files through the window that opened them. Ones already open
/// when Stellar connects must not ask before that window is ready: they'd
/// go to the network, and one such menu put every window on inline CSS.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn menus_already_open_get_a_themes_files() {
    let chrome = require_chrome!();
    let home = tempfile::tempdir().unwrap();
    let paths = Paths::new(home.path());
    paths.ensure().unwrap();
    let dir = paths.themes().join("Moon-Dust-main");
    write(
        &dir.join("skin.json"),
        r#"{"name": "Moon Dust", "author": "someone", "Patches": [{"MatchRegexString": "Menu$", "TargetCss": "menu.css"}]}"#,
    );
    write(&dir.join("menu.css"), "html { --moon-menu: 1; }");
    Config {
        enabled: vec!["theme:moon-dust".into()],
        ..Config::default()
    }
    .save(&paths.config_file())
    .unwrap();

    let fixtures = Fixtures::start().await;
    let browser = Browser::launch(&chrome, 0, kit::STEAM_UA).await;
    let test = browser.connect().await;
    let (_id, main) = kit::open_page(&test, &fixtures.url("/library")).await;
    let mut menus = Vec::new();
    for n in 0..8 {
        menus.push(open_popup(&test, &main, &format!("{n} Menu"), "<p>Library</p>").await);
    }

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
        open_window: None,
    })
    .unwrap();
    for menu in &menus {
        kit::eventually(
            menu,
            "getComputedStyle(document.documentElement).getPropertyValue('--moon-menu').trim()",
            json!("1"),
        )
        .await;
    }
    // Every window's check has been and gone by now.
    tokio::time::sleep(Duration::from_millis(500)).await;
    let logs = host.state().logs;
    assert!(logs.iter().all(|l| l.level != "warn"), "{logs:?}");
    host.shutdown().await;
}

/// A theme's script that takes over Steam's router and never lets a click
/// through (as Aika's page fade does once a page change fails) must not stop
/// Steam's buttons from working, and nothing of it may stay behind.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_themes_scripts_cant_hold_up_steams_page_changes() {
    let chrome = require_chrome!();
    let home = tempfile::tempdir().unwrap();
    let paths = Paths::new(home.path());
    paths.ensure().unwrap();
    let dir = paths.themes().join("Moon-Dust-main");
    write(
        &dir.join("skin.json"),
        r#"{"name": "Moon Dust", "author": "someone", "Patches": [{"MatchRegexString": "Dialog$", "TargetJs": "main.js"}]}"#,
    );
    write(
        &dir.join("main.js"),
        "const h = window.opener.MainWindowBrowserManager.m_history;\n\
         for (const k of ['push', 'goBack']) h[k] = () => {};\n\
         document.documentElement.dataset.moon = 'ran';\n",
    );
    let mut config = Config {
        enabled: vec!["theme:moon-dust".into()],
        ..Config::default()
    };
    config.grant("theme:moon-dust", Permission::MainWorld);
    config.save(&paths.config_file()).unwrap();

    let fixtures = Fixtures::start().await;
    let browser = Browser::launch(&chrome, 0, kit::STEAM_UA).await;
    let test = browser.connect().await;
    let (_id, steam) = kit::open_page(&test, &fixtures.url("/library")).await;
    // One function of its own, one from its class: both kinds are kept.
    kit::eval(
        &steam,
        "window.went = [];
         class Router { goBack() { went.push('back'); } }
         const router = new Router();
         router.push = function (to) { went.push(to); };
         window.steamsPush = router.push;
         window.MainWindowBrowserManager = { m_history: router };
         true",
    )
    .await;
    let window = open_popup(&test, &steam, "Some Dialog", "<p>Page</p>").await;

    let start = || {
        Host::start(HostConfig {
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
            open_window: None,
        })
        .unwrap()
    };
    // Twice: quitting and coming back must work just as well.
    for _ in 0..2 {
        kit::eval(
            &window,
            "delete document.documentElement.dataset.moon; true",
        )
        .await;
        let host = start();
        kit::eventually(
            &steam,
            "'__stellarRestore' in MainWindowBrowserManager.m_history",
            json!(true),
        )
        .await;
        // (Modules run once per window, so only the first round runs it.)
        if kit::eval(&window, "!window.moonRan").await == json!(true) {
            kit::eventually(
                &window,
                "document.documentElement.dataset.moon || null",
                json!("ran"),
            )
            .await;
            kit::eval(&window, "window.moonRan = true").await;
        }
        assert_eq!(
            kit::eval(
                &steam,
                "(() => { went.length = 0; const r = MainWindowBrowserManager.m_history; r.push('/library/app/1'); r.goBack(); return went.join(); })()"
            )
            .await,
            json!("/library/app/1,back")
        );
        host.shutdown().await;
        assert_eq!(
            kit::eval(
                &steam,
                "(() => { const r = MainWindowBrowserManager.m_history, d = Object.getOwnPropertyDescriptor(r, 'push');
                   return [d.value === steamsPush, d.writable, Object.keys(r).join(), Object.hasOwn(r, 'goBack'), '__stellarRestore' in r]; })()"
            )
            .await,
            json!([true, true, "push", false, false]),
            "Steam's own router is back as it was"
        );
    }
}
