//! Stage 3 end to end: real plugins in a live Chromium (Steam stand-in).

#![allow(clippy::unwrap_used)]

use std::path::Path;
use std::time::Duration;

use serde_json::json;
use stellar_core::{IdentityPolicy, LocatorConfig, SupervisorConfig};
use stellar_loader::Paths;
use stellar_manifest::Permission;
use stellar_runtime::{Host, HostConfig, RouteTable};
use stellar_testkit::{self as kit, Browser, Fixtures, require_chrome};

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn plugin(paths: &Paths, id: &str, perms: &str, js: &str) {
    let dir = paths.plugins().join(id);
    write(
        &dir.join("stellar.toml"),
        &format!(
            "manifest = 1\nid = \"{id}\"\nkind = \"plugin\"\nname = \"{id}\"\nversion = \"1.0.0\"\npermissions = [{perms}]\n[[inject]]\ntargets = [\"main-window\"]\njs = [\"main.js\"]\n"
        ),
    );
    write(&dir.join("main.js"), js);
}

const PROBE: &str = r#"
const badge = document.createElement('div');
badge.id = 'stellar-probe';
badge.textContent = 'probe';
document.body.appendChild(badge);
stellar.onUnload(() => badge.remove());
stellar.onLibraryLoad(({ url }) => document.body.setAttribute('data-probe-library', 'yes'));
stellar.onGamePageLoad(({ appId }) => document.body.setAttribute('data-probe-game', String(appId)));
stellar.onNavigate(() => document.body.setAttribute('data-probe-navs', String(Number(document.body.getAttribute('data-probe-navs') || 0) + 1)));
(async () => {
  const n = (await stellar.storage.get('runs')) || 0;
  await stellar.storage.set('runs', n + 1);
  document.body.setAttribute('data-probe-runs', String(n + 1));
})();
const g = {};
try { fetch('/x'); g.fetch = 'allowed'; } catch (e) { g.fetch = 'blocked'; }
try { void document.cookie; g.cookie = 'allowed'; } catch (e) { g.cookie = 'blocked'; }
try { void localStorage; g.localStorage = 'allowed'; } catch (e) { g.localStorage = 'blocked'; }
g.steamGlobal = typeof window.SteamClientFake;
document.body.setAttribute('data-probe-guards', JSON.stringify(g));
stellar.log.info('probe started v' + stellar.version);
"#;

const NOWRITE: &str = r#"
try { document.body.appendChild(document.createElement('i')); stellar.log.error('dom write was allowed'); }
catch (e) { stellar.log.warn('blocked: ' + e.message); }
stellar.storage.set('k', 1).then(() => stellar.log.error('storage allowed'), (e) => stellar.log.warn('storage refused: ' + e.message));
"#;

async fn host(browser: &Browser, fixtures: &Fixtures, paths: &Paths) -> Host {
    Host::start(HostConfig {
        paths: paths.clone(),
        supervisor: SupervisorConfig {
            locator: LocatorConfig::direct(browser.addr, IdentityPolicy::Steam),
            profile: fixtures.profile(),
            ..Default::default()
        },
        routes: RouteTable {
            library: "/library".into(),
            game: r"/library/app/(\d+)".into(),
        },
        watch: true,
        debounce: Duration::from_millis(100),
        steam_root: None,
        http: None,
        open_window: None,
    })
    .unwrap()
}

async fn wait_log(host: &Host, needle: &str) -> String {
    for _ in 0..200 {
        if let Some(l) = host
            .state()
            .logs
            .iter()
            .find(|l| l.message.contains(needle))
        {
            return format!("{}: {}", l.source, l.message);
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!(
        "no log containing {needle:?}; logs: {:#?}",
        host.state().logs
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn plugin_lifecycle_storage_guards_and_isolation() {
    let chrome = require_chrome!();
    let home = tempfile::tempdir().unwrap();
    let paths = Paths::new(home.path());
    paths.ensure().unwrap();
    plugin(&paths, "probe", "\"dom-write\", \"storage\"", PROBE);
    plugin(&paths, "nowrite", "", NOWRITE);

    let fixtures = Fixtures::start().await;
    let browser = Browser::launch(&chrome, 0, kit::STEAM_UA).await;
    let test = browser.connect().await;
    let (_id, lib) = kit::open_page(&test, &fixtures.url("/library")).await;
    kit::eval(&lib, "window.SteamClientFake = { secret: 1 }; true").await;

    let host = host(&browser, &fixtures, &paths).await;
    host.set_enabled("probe", true).await.unwrap();
    host.set_enabled("nowrite", true).await.unwrap();

    // Runs, sees the library route, uses host storage.
    kit::eventually(
        &lib,
        "!!document.getElementById('stellar-probe')",
        json!(true),
    )
    .await;
    kit::eventually(
        &lib,
        "document.body.getAttribute('data-probe-library')",
        json!("yes"),
    )
    .await;
    kit::eventually(
        &lib,
        "document.body.getAttribute('data-probe-runs')",
        json!("1"),
    )
    .await;
    assert!(
        wait_log(&host, "probe started v1.0.0")
            .await
            .starts_with("plugin:probe")
    );

    // Guards: undeclared network/cookies and Steam's web storage are blocked;
    // Steam's main-world globals are invisible.
    let guards: serde_json::Value = serde_json::from_str(
        kit::eval(&lib, "document.body.getAttribute('data-probe-guards')")
            .await
            .as_str()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        guards,
        json!({"fetch": "blocked", "cookie": "blocked", "localStorage": "blocked", "steamGlobal": "undefined"})
    );
    // …and none of it leaks into Steam's world: there, everything still works.
    assert_eq!(kit::eval(&lib, "typeof fetch + ',' + typeof localStorage + ',' + typeof window.__stellarDispatch + ',' + typeof window.__stellarPlugin").await, json!("function,object,undefined,undefined"));

    // Undeclared DOM writes and storage are refused (in-page and by the host).
    wait_log(
        &host,
        "blocked: [stellar:nowrite] Node.appendChild requires the \"dom-write\" permission",
    )
    .await;
    wait_log(&host, "storage refused").await;

    // SPA navigation inside Steam → onNavigate + onGamePageLoad.
    kit::eval(&lib, "history.pushState({}, '', '/library/app/730'); true").await;
    kit::eventually(
        &lib,
        "document.body.getAttribute('data-probe-game')",
        json!("730"),
    )
    .await;
    let navs: u32 = kit::eval(&lib, "document.body.getAttribute('data-probe-navs')")
        .await
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    assert_eq!(
        navs, 2,
        "initial + one navigation, deduplicated across CDP and the Navigation API"
    );

    // Hot update: the old instance unloads (badge removed), the new one runs.
    write(
        &paths.plugins().join("probe/main.js"),
        &PROBE.replace("textContent = 'probe'", "textContent = 'probe v2'"),
    );
    kit::eventually(&lib, "document.getElementById('stellar-probe') && document.getElementById('stellar-probe').textContent", json!("probe v2")).await;
    assert_eq!(
        kit::eval(&lib, "document.querySelectorAll('#stellar-probe').length").await,
        json!(1),
        "previous instance cleaned up"
    );
    kit::eventually(
        &lib,
        "document.body.getAttribute('data-probe-runs')",
        json!("2"),
    )
    .await;
    let stored = std::fs::read_to_string(paths.state().join("storage/probe.json")).unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&stored).unwrap(),
        json!({"runs": 2})
    );

    // Disable: onUnload runs and removes the plugin's DOM.
    host.set_enabled("plugin:probe", false).await.unwrap();
    kit::eventually(
        &lib,
        "!!document.getElementById('stellar-probe')",
        json!(false),
    )
    .await;
    host.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn sensitive_permissions_are_blocked_until_granted() {
    let chrome = require_chrome!();
    let home = tempfile::tempdir().unwrap();
    let paths = Paths::new(home.path());
    paths.ensure().unwrap();
    plugin(
        &paths,
        "spy",
        "\"cookies\", \"dom-write\"",
        "document.body.setAttribute('data-spy', 'ran');",
    );

    let fixtures = Fixtures::start().await;
    let browser = Browser::launch(&chrome, 0, kit::STEAM_UA).await;
    let test = browser.connect().await;
    let (_id, lib) = kit::open_page(&test, &fixtures.url("/library")).await;
    let host = host(&browser, &fixtures, &paths).await;

    host.set_enabled("spy", true).await.unwrap();
    let pkg = host.state().package("plugin:spy").cloned().unwrap();
    assert_eq!(pkg.state, "blocked");
    assert_eq!(pkg.needs, vec![Permission::Cookies]);
    assert!(pkg.findings.is_empty() || pkg.findings.iter().all(|f| f.api != "document.cookie"));
    host.supervisor()
        .wait_for(Duration::from_secs(10), |s| s.is_connected())
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(
        kit::eval(&lib, "document.body.getAttribute('data-spy')").await,
        json!(null),
        "blocked plugins never run"
    );

    // Granting something it doesn't declare is refused.
    assert!(
        host.grant("spy", Permission::MainWorld, true)
            .await
            .is_err()
    );

    host.grant("spy", Permission::Cookies, true).await.unwrap();
    assert_eq!(host.state().package("spy").unwrap().state, "active");
    kit::eventually(&lib, "document.body.getAttribute('data-spy')", json!("ran")).await;
    host.shutdown().await;
}

/// Real Steam's main window is a blank popup (`about:blank?createflags=…`)
/// whose address never changes: plugins still hear about game pages, read
/// from the game's banner on screen, and about going back to the library.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn game_pages_are_recognised_in_steams_blank_main_window() {
    let chrome = require_chrome!();
    let home = tempfile::tempdir().unwrap();
    let paths = Paths::new(home.path());
    paths.ensure().unwrap();
    plugin(&paths, "probe", "\"dom-write\", \"storage\"", PROBE);

    let fixtures = Fixtures::start().await;
    let browser = Browser::launch(&chrome, 0, kit::STEAM_UA).await;
    let test = browser.connect().await;
    let (_id, shared) = kit::open_page(&test, &fixtures.url("/library")).await;
    // As Steam does: the hidden context opens the main window, then renders into it.
    kit::eval(&shared, "document.title = 'SharedJSContext'; true").await;
    shared
        .call_raw(
            "Runtime.evaluate",
            json!({ "expression": "(() => { const w = window.open('about:blank?createflags=274&minwidth=1010', '_blank', 'width=900,height=600'); w.document.title = 'Steam'; w.document.body.innerHTML = '<div id=\"games\" class=\"ReactVirtualized__Grid ReactVirtualized__List\" style=\"width:200px;height:400px\"></div>'; return true; })()", "userGesture": true, "returnByValue": true }),
        )
        .await
        .unwrap();
    let main = loop {
        let targets = test
            .call(&stellar_core::cdp::commands::target::GetTargets {})
            .await
            .unwrap();
        if let Some(t) = targets.target_infos.iter().find(|t| t.title == "Steam") {
            break test.attach(&t.target_id).await.unwrap();
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    };

    let host = host(&browser, &fixtures, &paths).await;
    host.set_enabled("probe", true).await.unwrap();
    kit::eventually(
        &main,
        "!!document.getElementById('stellar-probe')",
        json!(true),
    )
    .await;
    kit::eventually(
        &main,
        "document.body.getAttribute('data-probe-library')",
        json!("yes"),
    )
    .await;

    // A game page: its banner, art URL with the app id (and Steam's hash folder).
    kit::eval(
        &main,
        "const i = document.createElement('img'); i.id = 'hero'; i.src = 'https://shared.steamstatic.com/store_item_assets/steam/apps/730/8f1c0a/library_hero.jpg?t=1'; document.body.append(i); true",
    )
    .await;
    kit::eventually(
        &main,
        "document.body.getAttribute('data-probe-game')",
        json!("730"),
    )
    .await;
    // Another game, the same element reused.
    kit::eval(&main, "document.getElementById('hero').src = 'https://steamloopback.host/assets/440/library_hero.jpg'; true").await;
    kit::eventually(
        &main,
        "document.body.getAttribute('data-probe-game')",
        json!("440"),
    )
    .await;
    // Back to the library: no banner.
    kit::eval(&main, "document.body.removeAttribute('data-probe-library'); document.getElementById('hero').remove(); true").await;
    kit::eventually(
        &main,
        "document.body.getAttribute('data-probe-library')",
        json!("yes"),
    )
    .await;
    // The Store or Downloads: neither a banner nor the list of games.
    kit::eval(&main, "document.body.removeAttribute('data-probe-library'); document.getElementById('games').remove(); true").await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    let library = "document.body.getAttribute('data-probe-library')";
    assert_eq!(kit::eval(&main, library).await, serde_json::Value::Null);
    // And back: the list again.
    kit::eval(&main, "document.body.insertAdjacentHTML('beforeend', '<div class=\"ReactVirtualized__List\" style=\"width:200px;height:400px\"></div>'); true").await;
    kit::eventually(&main, library, json!("yes")).await;
    host.shutdown().await;
}
