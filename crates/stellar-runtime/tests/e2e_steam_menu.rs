//! The user's own layer on top of everything: Quick CSS, and Stellar's
//! button and panel in Steam's title bar, in a live Chromium standing in for
//! Steam.

#![allow(clippy::unwrap_used)]

use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};
use stellar_core::{IdentityPolicy, LocatorConfig, SupervisorConfig, cdp::Session};
use stellar_loader::{Config, Paths, QuickArea};
use stellar_runtime::{Host, HostConfig, OpenWindow, Setting};
use stellar_testkit::{self as kit, Browser, Fixtures, require_chrome};

/// The parts of Steam's main window the button looks for, laid out like it.
const STEAM_WINDOW: &str = r#"(() => {
  document.title = 'Steam';
  document.body.innerHTML = `<div style="height:100vh;display:flex;flex-direction:column">
    <div id="top" class="d6lC1DgobB8-"><div id="bar" style="display:flex;height:32px">
      <div>Steam View</div><div style="flex:1"></div>
      <div id="controls" style="width:99px"><div class="title-bar-actions window-controls" style="height:32px"></div></div>
    </div></div>
    <div id="content" style="flex-grow:1;overflow:hidden">Library</div></div>`;
  document.body.style.margin = '0';
  document.body.style.overflow = 'hidden'; // Steam's window never scrolls as a whole
  return true;
})()"#;

fn install_theme(paths: &Paths) {
    let dir = paths.themes().join("Glow");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("skin.json"),
        r#"{"name": "Glow", "author": "someone", "Patches": [{"MatchRegexString": ".*", "TargetCss": "main.css"}]}"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("main.css"),
        "html { --who: theme; --theme-on: 1; } .TopBar { --bar: theme; }",
    )
    .unwrap();
    Config {
        enabled: vec!["theme:glow".into()],
        ..Config::default()
    }
    .save(&paths.config_file())
    .unwrap();
}

fn config(paths: &Paths, browser: &Browser, fixtures: &Fixtures) -> HostConfig {
    HostConfig {
        supervisor: SupervisorConfig {
            locator: LocatorConfig::direct(browser.addr, IdentityPolicy::Steam),
            profile: fixtures.profile(),
            ..Default::default()
        },
        debounce: Duration::from_millis(100),
        ..HostConfig::new(paths.clone())
    }
}

fn var(name: &str, on: &str) -> String {
    format!("getComputedStyle({on}).getPropertyValue('{name}').trim()")
}

async fn key(page: &Session, key: &str, code: &str, vk: u32, text: &str) {
    for kind in ["keyDown", "keyUp"] {
        let mut p = json!({ "type": kind, "key": key, "code": code, "windowsVirtualKeyCode": vk });
        if kind == "keyDown" && !text.is_empty() {
            p["text"] = json!(text);
        }
        page.call_raw("Input.dispatchKeyEvent", p).await.unwrap();
    }
}

async fn click(page: &Session, sel: &str) {
    let at = kit::eval(
        page,
        &format!("(() => {{ const r = document.querySelector('{sel}').getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; }})()"),
    )
    .await;
    for kind in ["mousePressed", "mouseReleased"] {
        page.call_raw(
            "Input.dispatchMouseEvent",
            json!({ "type": kind, "x": at[0], "y": at[1], "button": "left", "clickCount": 1 }),
        )
        .await
        .unwrap();
    }
}

async fn wait_state(host: &Host, what: impl Fn(&stellar_runtime::HostState) -> bool) {
    for _ in 0..100 {
        if what(&host.state()) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("the host never got there: {:?}", host.state().quick);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn quick_css_has_the_last_word_over_any_theme() {
    let chrome = require_chrome!();
    let home = tempfile::tempdir().unwrap();
    let paths = Paths::new(home.path());
    paths.ensure().unwrap();
    install_theme(&paths);
    std::fs::write(
        QuickArea::Steam.file(&paths),
        "html { --who: mine; } .TopBar { --bar: mine; }",
    )
    .unwrap();

    let fixtures = Fixtures::start().await;
    let browser = Browser::launch(&chrome, 0, kit::STEAM_UA).await;
    let test = browser.connect().await;
    let (_id, page) = kit::open_page(&test, &fixtures.url("/library")).await;
    kit::eval(&page, STEAM_WINDOW).await;
    let host = Host::start(config(&paths, &browser, &fixtures)).unwrap();
    let html = "document.documentElement";
    let bar = "document.getElementById('top')";

    // Both are on; the user's own rules win, by Steam's readable names too.
    kit::eventually(&page, &var("--theme-on", html), json!("1")).await;
    kit::eventually(&page, &var("--who", html), json!("mine")).await;
    kit::eventually(&page, &var("--bar", bar), json!("mine")).await;

    // Typing: applied at once, without going through the library again, and
    // still last after Steam adds stylesheets of its own.
    let before = host.state();
    let rev = host
        .set_quick_css(QuickArea::Steam, "html { --who: typed; }".into())
        .await
        .unwrap();
    kit::eventually(&page, &var("--who", html), json!("typed")).await;
    assert_ne!(rev, before.quick.rev);
    assert_eq!(host.quick_css(QuickArea::Web).await.unwrap(), "");
    kit::eval(
        &page,
        "document.head.append(Object.assign(document.createElement('style'), { textContent: 'html { --who: steam; }' })), true",
    )
    .await;
    kit::eventually(&page, &var("--who", html), json!("typed")).await;
    // The theme keeps its own readable names when Quick CSS stops using them.
    kit::eventually(&page, &var("--bar", bar), json!("theme")).await;

    // An edit in the user's own editor counts too.
    tokio::time::sleep(Duration::from_millis(300)).await;
    std::fs::write(QuickArea::Steam.file(&paths), "html { --who: by-hand; }").unwrap();
    kit::eventually(&page, &var("--who", html), json!("by-hand")).await;
    wait_state(&host, |s| s.quick.rev != rev).await;
    assert_eq!(
        host.state().generation,
        before.generation,
        "Quick CSS alone never rescans the library"
    );

    // Off: the theme (and Steam's later sheet) again, the text kept.
    host.set_setting(Setting::QuickCss, false).await.unwrap();
    kit::eventually(
        &page,
        "document.querySelectorAll('style[data-stellar*=\"quick\"]').length",
        json!(0),
    )
    .await;
    assert_ne!(
        kit::eval(&page, &var("--who", html)).await,
        json!("by-hand")
    );
    assert!(!Config::load(&paths.config_file()).unwrap().quick_css);
    assert_eq!(
        host.quick_css(QuickArea::Steam).await.unwrap(),
        "html { --who: by-hand; }"
    );
    host.set_setting(Setting::QuickCss, true).await.unwrap();
    kit::eventually(&page, &var("--who", html), json!("by-hand")).await;
    host.shutdown().await;
    kit::eventually(
        &page,
        "document.querySelectorAll('[data-stellar], [data-stellar-menu]').length",
        json!(0),
    )
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_button_in_steam_opens_a_panel_that_works() {
    let chrome = require_chrome!();
    let home = tempfile::tempdir().unwrap();
    let paths = Paths::new(home.path());
    paths.ensure().unwrap();
    install_theme(&paths);

    let fixtures = Fixtures::start().await;
    let browser = Browser::launch(&chrome, 0, kit::STEAM_UA).await;
    let test = browser.connect().await;
    let (_id, page) = kit::open_page(&test, &fixtures.url("/library")).await;
    kit::eval(&page, STEAM_WINDOW).await;

    let opened: Arc<Mutex<Vec<String>>> = Arc::default();
    let seen = opened.clone();
    let host = Host::start(HostConfig {
        open_window: Some(OpenWindow(Arc::new(move |view: &str| {
            seen.lock().unwrap().push(view.to_owned());
            Ok(())
        }))),
        ..config(&paths, &browser, &fixtures)
    })
    .unwrap();

    // In the title bar, just before the window's buttons.
    let button = "[data-stellar-menu=button]";
    kit::eventually(
        &page,
        &format!("document.querySelector('{button}')?.nextElementSibling?.id || null"),
        json!("controls"),
    )
    .await;
    let panels = "document.querySelectorAll('[data-stellar-menu=panel]').length";

    // Steam's page can neither press it nor reach what's behind it.
    kit::eval(&page, &format!("document.querySelector('{button}').click(), document.querySelector('{button}').dispatchEvent(new MouseEvent('click', {{ bubbles: true, composed: true }})), true")).await;
    assert_eq!(kit::eval(&page, panels).await, json!(0));
    assert_eq!(
        kit::eval(&page, &format!("document.querySelector('{button}').shadowRoot === null && !Object.getOwnPropertyNames(window).some((k) => k.startsWith('__stellar_') || k === '__stellarMenu')")).await,
        json!(true)
    );

    // Open: the content makes room, so a Store page would too.
    let width = "document.getElementById('content').getBoundingClientRect().width";
    let full = kit::eval(&page, width).await.as_f64().unwrap();
    click(&page, button).await;
    kit::eventually(&page, panels, json!(1)).await;
    let beside = kit::eval(&page, width).await.as_f64().unwrap();
    assert!((full - beside - 344.0).abs() < 1.0, "{full} → {beside}");
    tokio::time::sleep(Duration::from_millis(400)).await;

    // By keyboard: Close, the theme's switch, Quick CSS's switch, its link.
    for _ in 0..2 {
        key(&page, "Tab", "Tab", 9, "").await;
    }
    key(&page, " ", "Space", 32, " ").await;
    wait_state(&host, |s| {
        s.package("theme:glow").is_some_and(|p| !p.enabled)
    })
    .await;
    kit::eventually(
        &page,
        &var("--theme-on", "document.documentElement"),
        json!(""),
    )
    .await;
    // The panel redraws with the new state and keeps the keyboard's place.
    tokio::time::sleep(Duration::from_millis(300)).await;
    key(&page, " ", "Space", 32, " ").await;
    wait_state(&host, |s| {
        s.package("theme:glow").is_some_and(|p| p.enabled)
    })
    .await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    key(&page, "Tab", "Tab", 9, "").await;
    key(&page, " ", "Space", 32, " ").await;
    wait_state(&host, |s| !s.quick.on).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    key(&page, "Tab", "Tab", 9, "").await;
    key(&page, "Enter", "Enter", 13, "\r").await;
    for _ in 0..50 {
        if !opened.lock().unwrap().is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(*opened.lock().unwrap(), ["css"]);

    key(&page, "Escape", "Escape", 27, "").await;
    kit::eventually(&page, panels, json!(0)).await;
    assert_eq!(kit::eval(&page, width).await.as_f64().unwrap(), full);

    // Steam builds its title bar anew: the button is there again.
    kit::eval(&page, "(() => { const b = document.getElementById('bar'); b.outerHTML = b.outerHTML.replace(/<div data-stellar-menu[^>]*><\\/div>/, ''); return document.querySelectorAll('[data-stellar-menu]').length; })()").await;
    kit::eventually(
        &page,
        &format!("document.querySelectorAll('{button}').length"),
        json!(1),
    )
    .await;

    // Off, and gone, even with the panel open.
    click(&page, button).await;
    kit::eventually(&page, panels, json!(1)).await;
    host.set_setting(Setting::SteamButton, false).await.unwrap();
    kit::eventually(
        &page,
        "document.querySelectorAll('[data-stellar-menu]').length",
        json!(0),
    )
    .await;
    assert_eq!(kit::eval(&page, width).await.as_f64().unwrap(), full);
    assert_eq!(
        kit::eval(
            &page,
            "document.getElementById('content').style.cssText.includes('margin')"
        )
        .await,
        Value::Bool(false)
    );
    host.shutdown().await;
}

/// Ended in Task Manager, Stellar takes nothing back. The next one tidies up
/// instead of adding a second button beside a dead one.
#[test]
fn a_button_left_by_a_crash_is_replaced() {
    let new_runtime = || {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap()
    };
    let steam = new_runtime();
    steam.block_on(async {
        let chrome = require_chrome!();
        let home = tempfile::tempdir().unwrap();
        let paths = Paths::new(home.path());
        paths.ensure().unwrap();
        // A plugin too: cut off from its host, it has to start afresh.
        let dir = paths.plugins().join("beat");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("stellar.toml"), "manifest = 1\nid = \"beat\"\nname = \"Beat\"\nversion = \"1.0.0\"\nkind = \"plugin\"\npermissions = [\"dom-read\", \"dom-write\", \"storage\"]\n\n[[inject]]\ntargets = [\"main-window\"]\njs = [\"main.js\"]\n").unwrap();
        std::fs::write(dir.join("main.js"), "(async () => { const n = 1 + ((await stellar.storage.get('n')) || 0); await stellar.storage.set('n', n); const el = document.createElement('i'); el.className = 'beat'; el.textContent = n; document.body.append(el); stellar.onUnload(() => el.remove()); })();").unwrap();
        Config { enabled: vec!["plugin:beat".into()], ..Config::default() }.save(&paths.config_file()).unwrap();
        let beat = "[...document.querySelectorAll('.beat')].map((e) => e.textContent).join()";

        let fixtures = Fixtures::start().await;
        let browser = Browser::launch(&chrome, 0, kit::STEAM_UA).await;
        let test = browser.connect().await;
        let (_id, page) = kit::open_page(&test, &fixtures.url("/library")).await;
        kit::eval(&page, STEAM_WINDOW).await;
        let count =
            |what: &str| format!("document.querySelectorAll('[data-stellar-menu={what}]').length");
        let margin = "document.getElementById('content').style.marginRight";

        let first = new_runtime();
        let cfg = config(&paths, &browser, &fixtures);
        let host = first
            .spawn(async move { Host::start(cfg).unwrap() })
            .await
            .unwrap();
        kit::eventually(&page, &count("button"), json!(1)).await;
        click(&page, "[data-stellar-menu=button]").await;
        kit::eventually(&page, &count("panel"), json!(1)).await;
        kit::eventually(&page, beat, json!("1")).await;
        first.shutdown_background();
        std::mem::forget(host);
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert_eq!(
            kit::eval(&page, &count("panel")).await,
            json!(1),
            "left behind"
        );

        let host = Host::start(config(&paths, &browser, &fixtures)).unwrap();
        kit::eventually(&page, &count("panel"), json!(0)).await;
        kit::eventually(&page, &count("button"), json!(1)).await;
        assert_eq!(
            kit::eval(&page, margin).await,
            json!(""),
            "the content is full width again"
        );
        kit::eventually(&page, beat, json!("2")).await;
        // For good: the old script would have put its own back by now.
        tokio::time::sleep(Duration::from_millis(2300)).await;
        assert_eq!(kit::eval(&page, &count("button")).await, json!(1));
        click(&page, "[data-stellar-menu=button]").await;
        kit::eventually(&page, &count("panel"), json!(1)).await;
        host.shutdown().await;
    });
}
