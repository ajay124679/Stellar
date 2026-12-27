//! Every example theme and plugin in a live Chromium standing in for Steam,
//! driven the way a person would use them.
//!
//! Themes are full themes, one at a time, built on SpaceTheme's layout; the
//! add-ons (Instant, System Type) stack on any of them. So one full theme,
//! both add-ons and every plugin run together, and then each full theme is
//! switched on alone, checked, and switched off again.

#![allow(clippy::unwrap_used)]

use std::path::Path;
use std::time::Duration;

use serde_json::{Value, json};
use stellar_core::{IdentityPolicy, LocatorConfig, SupervisorConfig};
use stellar_loader::{Config, Paths};
use stellar_manifest::Permission;
use stellar_runtime::{Host, HostConfig, RouteTable};
use stellar_testkit::{self as kit, Browser, Fixtures, require_chrome};

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        if e.file_type().unwrap().is_dir() {
            copy_dir(&e.path(), &to.join(e.file_name()));
        } else {
            std::fs::copy(e.path(), to.join(e.file_name())).unwrap();
        }
    }
}

/// These tests each drive a Chromium and cycle through heavy stylesheets;
/// run one at a time so a busy machine doesn't starve the others' waits.
static SERIAL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn examples() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples")
}

/// The ready-made theme that ships with Stellar: SpaceTheme, as published
/// for Millennium (Aika is downloaded from its author, so it isn't here).
const SPACETHEME: &str = "theme:spacetheme-for-steam";

/// ProtonDB, Wikidata and HowLongToBeat, answering as they do for a game
/// they know (730) and one they don't.
fn game_sites(url: &str) -> (u16, String) {
    match url {
        "https://www.protondb.com/api/v1/reports/summaries/730.json" => (
            200,
            r#"{"bestReportedTier":"platinum","confidence":"strong","score":0.72,"tier":"gold","total":2088,"trendingTier":"platinum"}"#.into(),
        ),
        "https://howlongtobeat.com/game/1957" => (
            200,
            r#"<html><script>self.__next_f.push([1,"{\"game_id\":1957,\"comp_main\":30600,\"comp_plus\":48960,\"comp_100\":0,\"comp_all_count\":12}"])</script></html>"#.into(),
        ),
        u if u.starts_with("https://query.wikidata.org/sparql?") => {
            let found = if u.contains("%22730%22") {
                r#"{"page":{"type":"literal","value":"1957"}}"#
            } else {
                ""
            };
            (200, format!(r#"{{"results":{{"bindings":[{found}]}}}}"#))
        }
        _ => (404, "<html>not found</html>".into()),
    }
}

/// A Steam install with one game that was played, by someone signed in.
fn fake_steam(root: &Path) {
    let account = root.join("userdata/22202/config");
    std::fs::create_dir_all(&account).unwrap();
    std::fs::create_dir_all(root.join("config")).unwrap();
    std::fs::write(
        root.join("config/loginusers.vdf"),
        r#""users" { "76561197960287930" { "AccountName" "gabe" "MostRecent" "1" } }"#,
    )
    .unwrap();
    std::fs::write(
        account.join("localconfig.vdf"),
        r#""UserLocalConfigStore" { "Software" { "Valve" { "Steam" { "apps"
{ "730" { "LastPlayed" "1700000000" "Playtime" "750" } } } } } }"#,
    )
    .unwrap();
    let apps = root.join("steamapps");
    std::fs::create_dir_all(apps.join("common/Counter-Strike Global Offensive")).unwrap();
    std::fs::write(
        apps.join("appmanifest_730.acf"),
        r#""AppState"
{
    "appid"       "730"
    "name"        "Counter-Strike 2"
    "installdir"  "Counter-Strike Global Offensive"
    "SizeOnDisk"  "37580963840"
}"#,
    )
    .unwrap();
    // Steam's own record of the account's achievements.
    let cache = account.join("librarycache");
    std::fs::create_dir_all(&cache).unwrap();
    std::fs::write(
        cache.join("achievement_progress.json"),
        r#"{"mapCache":[[730,{"appid":730,"unlocked":3,"total":4}]]}"#,
    )
    .unwrap();
    std::fs::write(
        cache.join("730.json"),
        r#"[["achievements",{"version":2,"data":{"nTotal":4,"nAchieved":3,
"vecHighlight":[{"strID":"A","strName":"A New Beginning","bAchieved":true,"rtUnlocked":1700000000,"flAchieved":88.1}],
"vecUnachieved":[{"strID":"B","strName":"Global Expert","bAchieved":false,"flAchieved":12.4}]}}]]"#,
    )
    .unwrap();
    std::fs::create_dir_all(apps.join("workshop")).unwrap();
    std::fs::write(
        apps.join("workshop/appworkshop_730.acf"),
        r#""AppWorkshop" { "appid" "730" "SizeOnDisk" "1073741824" }"#,
    )
    .unwrap();
}

/// Evaluate in the page's main world and parse a JSON string result.
async fn probe(page: &stellar_core::cdp::Session, expr: &str) -> Value {
    let v = kit::eval(page, &format!("JSON.stringify(({expr}))")).await;
    serde_json::from_str(v.as_str().unwrap_or("null")).unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn all_examples_work_together() {
    let _serial = SERIAL.lock().await;
    let chrome = require_chrome!();
    let home = tempfile::tempdir().unwrap();
    let paths = Paths::new(home.path());
    paths.ensure().unwrap();

    let mut ids = Vec::new();
    for kind in ["themes", "plugins"] {
        for e in std::fs::read_dir(examples().join(kind)).unwrap() {
            let dir = e.unwrap().path();
            let id = dir.file_name().unwrap().to_string_lossy().into_owned();
            // Every package is installed, and every one is switched on.
            copy_dir(&dir, &paths.home.join(kind).join(&id));
            if kind == "plugins" {
                ids.push(format!("plugin:{id}"));
            }
        }
    }
    let steam = tempfile::tempdir().unwrap();
    fake_steam(steam.path());
    ids.push(SPACETHEME.into());
    let mut cfg = Config {
        enabled: ids.clone(),
        design_tokens: true,
        ..Config::default()
    };
    // These two wait for their `web` grant, as a user would give it.
    const WEB: [&str; 2] = ["plugin:faceit-stats", "plugin:price-history"];
    for id in WEB {
        cfg.grant(id, Permission::Web);
    }
    cfg.save(&paths.config_file()).unwrap();

    // Pre-seed storage: a break reminder due almost at once.
    let storage = paths.state().join("storage");
    std::fs::create_dir_all(&storage).unwrap();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis();
    std::fs::write(
        storage.join("break-reminder.json"),
        format!(r#"{{"state":{{"intervalMin":0.01,"sessionStart":{now},"lastSeen":{now}}}}}"#),
    )
    .unwrap();

    let fixtures = Fixtures::start().await;
    let browser = Browser::launch(&chrome, 0, kit::STEAM_UA).await;
    let test = browser.connect().await;
    let (_id, page) = kit::open_page(&test, &fixtures.url("/library")).await;

    let host = Host::start(HostConfig {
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
        watch: false,
        debounce: Duration::from_millis(100),
        steam_root: Some(steam.path().to_path_buf()),
        open_window: None,
        http: Some(stellar_runtime::HttpOverride(std::sync::Arc::new(
            |url: &str, _: &[(String, String)]| Ok(game_sites(url)),
        ))),
    })
    .unwrap();

    // Everything loads and is active.
    let mut watch = host.watch_state();
    let state = tokio::time::timeout(
        Duration::from_secs(10),
        watch.wait_for(|s| s.generation > 0),
    )
    .await
    .unwrap()
    .unwrap()
    .clone();
    assert!(state.errors.is_empty(), "{:?}", state.errors);
    for id in &ids {
        let p = state.packages.iter().find(|p| &p.id == id).unwrap();
        assert_eq!(p.state, "active", "{} is {}", p.id, p.state);
        assert!(
            // SpaceTheme ships exactly as its authors publish it, warnings and all.
            p.warnings.is_empty() || WEB.contains(&p.id.as_str()) || p.id == SPACETHEME,
            "{}: {:?}",
            p.id,
            p.warnings
        );
    }
    kit::eventually(
        &page,
        "document.querySelectorAll('[data-stellar-plugin]').length",
        json!(11),
    )
    .await;

    // ── Theme: SpaceTheme, read from its skin.json, its files linked ──
    kit::eventually(
        &page,
        "(document.documentElement.dataset.stellarThemes || '')",
        json!("spacetheme-for-steam"),
    )
    .await;
    kit::eventually(
        &page,
        "[...document.querySelectorAll('link[data-stellar-millennium]')].some((l) => l.href.includes('/src/css/root.css'))",
        json!(true),
    )
    .await;

    // ── Command Palette: Ctrl+K, type, Enter → clicks the real button ──
    let sr = "document.querySelector('[data-stellar-plugin=\"command-palette\"]').shadowRoot";
    kit::eval(&page, "window.dispatchEvent(new KeyboardEvent('keydown', { key: 'k', code: 'KeyK', ctrlKey: true, bubbles: true })); true").await;
    kit::eventually(
        &page,
        &format!("{sr}.querySelector('.scrim').classList.contains('open')"),
        json!(true),
    )
    .await;
    kit::eval(&page, &format!("const i = {sr}.querySelector('input'); i.value = 'instgam'; i.dispatchEvent(new Event('input')); true")).await;
    kit::eventually(
        &page,
        &format!("{sr}.querySelector('li .label') && {sr}.querySelector('li .label').textContent"),
        json!("Install Game"),
    )
    .await;
    kit::eval(&page, &format!("{sr}.querySelector('input').dispatchEvent(new KeyboardEvent('keydown', {{ key: 'Enter', bubbles: true }})); true")).await;
    kit::eventually(
        &page,
        "document.getElementById('install').dataset.clicked || null",
        json!("yes"),
    )
    .await;
    assert_eq!(
        kit::eval(
            &page,
            &format!("{sr}.querySelector('.scrim').classList.contains('open')")
        )
        .await,
        json!(false)
    );
    for _ in 0..40 {
        if std::fs::read_to_string(storage.join("command-palette.json"))
            .is_ok_and(|s| s.contains("Install Game"))
        {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(
        std::fs::read_to_string(storage.join("command-palette.json"))
            .unwrap()
            .contains("Install Game"),
        "recent picks persist"
    );

    // ── Field Notes: Alt+N, type, saved; game pages get their own notes ──
    let notes = "document.querySelector('[data-stellar-plugin=\"field-notes\"]').shadowRoot";
    kit::eval(&page, "window.dispatchEvent(new KeyboardEvent('keydown', { key: 'n', code: 'KeyN', altKey: true, bubbles: true })); true").await;
    kit::eventually(
        &page,
        &format!("{notes}.querySelector('aside').classList.contains('open')"),
        json!(true),
    )
    .await;
    kit::eval(&page, &format!("const t = {notes}.querySelector('textarea'); t.value = 'Remember the cake'; t.dispatchEvent(new Event('input')); true")).await;
    for _ in 0..60 {
        if std::fs::read_to_string(storage.join("field-notes.json"))
            .is_ok_and(|s| s.contains("Remember the cake"))
        {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let saved: Value =
        serde_json::from_str(&std::fs::read_to_string(storage.join("field-notes.json")).unwrap())
            .unwrap();
    assert_eq!(saved["notes:general"], "Remember the cake");
    // Install Size is hidden in the library and shows on an installed game's page.
    let size = "document.querySelector('[data-stellar-plugin=\"install-size\"]')";
    assert_eq!(
        kit::eval(&page, &format!("{size}.hidden")).await,
        json!(true)
    );
    kit::eval(&page, "history.pushState({}, '', '/library/app/730'); true").await;
    let editor = format!(
        "[{notes}.querySelector('.title').textContent, {notes}.querySelector('textarea').value, {notes}.querySelector('textarea').readOnly]"
    );
    kit::eventually(&page, &editor, json!(["App 730", "", false])).await;
    kit::eventually(&page, &format!("{size}.hidden"), json!(false)).await;
    let chip = probe(
        &page,
        &format!(
            "{{ total: {size}.shadowRoot.querySelector('.main').textContent, \
               rows: [...{size}.shadowRoot.querySelectorAll('dt, dd')].map((e) => e.textContent), \
               title: {size}.shadowRoot.querySelector('h2').textContent, \
               top: {size}.getBoundingClientRect().top }}"
        ),
    )
    .await;
    assert_eq!(
        chip,
        json!({
            "total": "36.0 GB",
            "rows": ["Game", "35.0 GB", "Workshop", "1.0 GB"],
            "title": "Counter-Strike 2",
            "top": 96,
        }),
        "Steam's size plus Workshop, from the library files"
    );
    kit::eval(&page, "history.pushState({}, '', '/library/app/440'); true").await;
    kit::eventually(&page, &format!("{size}.hidden"), json!(true)).await; // not installed
    kit::eval(&page, "history.pushState({}, '', '/library'); true").await;
    kit::eventually(
        &page,
        &editor,
        json!(["General", "Remember the cake", false]),
    )
    .await;
    assert_eq!(
        kit::eval(&page, &format!("{size}.hidden")).await,
        json!(true)
    );

    // ── The new pills: each says its piece, on the page it belongs to ──
    let pill = |id: &str| {
        format!(
            "(() => {{ const p = document.querySelector('[data-stellar-plugin=\"{id}\"]'); \
             return p.hidden ? null : p.shadowRoot.querySelector('.pill').textContent.trim(); }})()"
        )
    };
    let tools = "document.querySelector('[data-stellar-plugin=\"library-tools\"]').shadowRoot";
    let press = |text: &str| {
        format!(
            "[...{tools}.querySelectorAll('.card button')].find((b) => b.textContent === '{text}').click(); true"
        )
    };
    kit::eventually(&page, &pill("playtime-stats"), json!("0 minpast 2 weeks")).await;
    kit::eventually(&page, &pill("library-tools"), json!("Pick a game")).await;
    kit::eventually(
        &page,
        &pill("achievement-progress"),
        json!("Nearly done75%"),
    )
    .await;
    assert_eq!(kit::eval(&page, &pill("protondb")).await, Value::Null);
    kit::eval(&page, "history.pushState({}, '', '/library/app/730'); true").await;
    kit::eventually(&page, &pill("protondb"), json!("Gold")).await;
    kit::eventually(&page, &pill("achievement-progress"), json!("3/475%")).await;
    assert_eq!(
        kit::eval(&page, "[...document.querySelector('[data-stellar-plugin=\"achievement-progress\"]').shadowRoot.querySelectorAll('.name')].map((e) => e.textContent)").await,
        json!(["Global Expert", "A New Beginning"])
    );
    kit::eventually(&page, &pill("howlongtobeat"), json!("8½ hmain story")).await;
    kit::eventually(&page, &pill("library-tools"), json!("Tag")).await;
    assert_eq!(kit::eval(&page, &pill("playtime-stats")).await, Value::Null);
    kit::eval(&page, &press("Finished")).await;
    kit::eventually(&page, &pill("library-tools"), json!("Finished")).await;
    kit::eval(&page, &press("Hide from library")).await;
    kit::eventually(&page, &pill("library-tools"), json!("Finishedhidden")).await;
    // Games the sites don't know get no pill.
    kit::eval(&page, "history.pushState({}, '', '/library/app/440'); true").await;
    kit::eventually(&page, &pill("library-tools"), json!("Tag")).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(kit::eval(&page, &pill("protondb")).await, Value::Null);
    assert_eq!(kit::eval(&page, &pill("howlongtobeat")).await, Value::Null);
    assert_eq!(
        kit::eval(&page, &pill("achievement-progress")).await,
        Value::Null
    );
    kit::eval(&page, "history.pushState({}, '', '/library'); true").await;
    kit::eventually(&page, &pill("library-tools"), json!("Pick a game1 hidden")).await;
    // What was saved: marks and history under an opaque account key.
    let read = |id: &str| std::fs::read_to_string(storage.join(format!("{id}.json"))).unwrap();
    let marks: Value = serde_json::from_str(&read("library-tools")).unwrap();
    let (key, saved) = marks.as_object().unwrap().iter().next().unwrap();
    assert!(key.starts_with("marks:") && !key.contains("22202"), "{key}");
    assert_eq!(
        saved["games"]["730"],
        json!({ "name": "Counter-Strike 2", "tag": "green", "hidden": true })
    );
    assert!(read("playtime-stats").contains("history:"));

    // ── Break Reminder: due almost immediately with the seeded interval ──
    kit::eventually(&page, "document.querySelector('[data-stellar-plugin=\"break-reminder\"]').shadowRoot.querySelector('.toast').classList.contains('show')", json!(true)).await;

    // No plugin threw.
    let errors: Vec<_> = host
        .state()
        .logs
        .into_iter()
        .filter(|l| l.level == "error")
        .collect();
    assert!(errors.is_empty(), "{errors:#?}");

    // ── Disable everything: the page is left exactly as it was ──
    Config {
        enabled: vec![],
        ..cfg
    }
    .save(&paths.config_file())
    .unwrap();
    host.reload();
    kit::eventually(
        &page,
        "document.querySelectorAll('[data-stellar-plugin], [data-stellar-pills], [data-stellar-library-tools], style[data-stellar]').length",
        json!(0),
    )
    .await;
    kit::eventually(
        &page,
        "document.documentElement.hasAttribute('data-stellar-themes') || document.querySelectorAll('link[data-stellar-millennium]').length > 0",
        json!(false),
    )
    .await;
    host.shutdown().await;
}

/// Steam's own record of a game, in the window that opened the library's.
/// `days` ago bought; `over` changes the rest.
fn steam_app(id: u32, days: f64, over: &str) -> String {
    format!(
        "(() => {{ const now = Date.now() / 1000; \
         const app = Object.assign({{ appid: {id}, display_name: 'Game {id}', app_type: 1, \
           rt_purchased_time: Math.floor(now - {days} * 86400), rt_steam_release_date: 1500000000, \
           minutes_playtime_forever: 48, visible_in_game_list: true, subscribed_to: true, \
           local_per_client_data: {{ display_status: 11 }}, \
           details: {{ bIsFreeApp: false }} }}, {over}); \
         window.opener = window.opener || {{ appStore: {{ m_mapApps: new Map() }}, \
           appDetailsStore: {{ m_mapAppData: new Map() }} }}; \
         window.opener.appDetailsStore.m_mapAppData.set({id}, {{ details: app.details }}); \
         window.opener.appStore.m_mapApps.set({id}, app); return true; }})()"
    )
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn refund_countdown_follows_steams_rule() {
    let _serial = SERIAL.lock().await;
    let chrome = require_chrome!();
    let home = tempfile::tempdir().unwrap();
    let paths = Paths::new(home.path());
    paths.ensure().unwrap();
    copy_dir(
        &examples().join("plugins/refund-countdown"),
        &paths.home.join("plugins/refund-countdown"),
    );
    Config {
        enabled: vec!["plugin:refund-countdown".into()],
        ..Config::default()
    }
    .save(&paths.config_file())
    .unwrap();

    let fixtures = Fixtures::start().await;
    let browser = Browser::launch(&chrome, 0, kit::STEAM_UA).await;
    let test = browser.connect().await;
    let (_id, page) = kit::open_page(&test, &fixtures.url("/library/app/1")).await;
    // Bought 4½ days ago, played 48 minutes and then a little more: Steam's
    // own count is ahead of its library's.
    kit::eval(&page, &steam_app(730, 4.5, "{}")).await;
    kit::eval(&page, "window.opener.SteamClient = { Apps: { GetPlaytime: async () => ({ nPlaytimeForever: window.live || 0 }) } }; window.live = 50; true").await;

    let host = Host::start(HostConfig {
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
        watch: false,
        debounce: Duration::from_millis(100),
        steam_root: None,
        open_window: None,
        http: None,
    })
    .unwrap();

    let root = "document.querySelector('[data-stellar-plugin=\"refund-countdown\"]')";
    let pill = format!(
        "(() => {{ const p = {root}; return !p ? 'none' : p.hidden ? null : \
         [...p.shadowRoot.querySelectorAll('.main, .sub')].map((e) => e.textContent); }})()"
    );
    let soon = format!("{root}.shadowRoot.querySelector('.pill').classList.contains('soon')");
    let go = |path: &str| format!("history.pushState({{}}, '', '{path}'); true");

    kit::eventually(&page, &pill, Value::Null).await; // app 1 isn't theirs
    kit::eval(&page, &go("/library/app/730")).await;
    kit::eventually(
        &page,
        &pill,
        json!(["9 days to refund", "1 h 10 m of play left"]),
    )
    .await;
    assert_eq!(kit::eval(&page, &soon).await, json!(false));
    let card = kit::eval(
        &page,
        &format!("{root}.shadowRoot.querySelector('.card').textContent"),
    )
    .await;
    let card = card.as_str().unwrap();
    for part in [
        "9 days left",
        "Until ",
        "1 h 10 m left",
        "50 min of 2 h played",
        "Steam decides each request",
        "Open Steam Support",
    ] {
        assert!(card.contains(part), "{part:?} in {card}");
    }
    // Back from playing: the count goes on.
    kit::eval(
        &page,
        "window.live = 95; window.dispatchEvent(new Event('focus')); true",
    )
    .await;
    kit::eventually(
        &page,
        &pill,
        json!(["9 days to refund", "25 min of play left"]),
    )
    .await;
    assert_eq!(kit::eval(&page, &soon).await, json!(true));
    // …to its end, on the page that's open.
    kit::eval(
        &page,
        "window.live = 120; window.dispatchEvent(new Event('focus')); true",
    )
    .await;
    kit::eventually(&page, &pill, Value::Null).await;
    kit::eval(&page, "window.live = 0; true").await;
    kit::eval(&page, &go("/library/app/1")).await;

    // Each case on a page of its own. `null`: nothing to count, no pill.
    let cases = [
        (
            13.5,
            "{}",
            json!(["11 hours to refund", "1 h 12 m of play left"]),
        ),
        // Early access and pre-orders: 14 days from release.
        (
            40.0,
            "{ rt_steam_release_date: now - 2.5 * 86400, minutes_playtime_forever: 0 }",
            json!(["11 days to refund", "2 h of play left"]),
        ),
        (
            60.0,
            "{ rt_steam_release_date: 0, minutes_playtime_forever: 0, local_per_client_data: { display_status: 13 } }",
            json!(["Refundable", "not out yet"]),
        ),
        (14.1, "{}", Value::Null),
        (1.0, "{ minutes_playtime_forever: 120 }", Value::Null),
        (1.0, "{ owner_account_id: 7 }", Value::Null), // family sharing
        (1.0, "{ subscribed_to: false }", Value::Null),
        (1.0, "{ app_type: 8 }", Value::Null), // a demo
        (1.0, "{ details: { bIsFreeApp: true } }", Value::Null),
        (
            1.0,
            "{ details: undefined, BHasStoreTag: (t) => t === 113 }",
            Value::Null,
        ), // free
        // Steam never says whether it is free: shown after a moment.
        (
            3.5,
            "{ details: undefined }",
            json!(["10 days to refund", "1 h 12 m of play left"]),
        ),
        (1.0, "{ rt_purchased_time: undefined }", Value::Null),
    ];
    for (i, (days, over, want)) in cases.iter().enumerate() {
        let id = 1000 + u32::try_from(i).unwrap();
        kit::eval(&page, &steam_app(id, *days, over)).await;
        // From a page that has a pill, so that none is an answer.
        kit::eval(&page, &go("/library/app/730")).await;
        kit::eventually(
            &page,
            &pill,
            json!(["9 days to refund", "1 h 12 m of play left"]),
        )
        .await;
        kit::eval(&page, &go(&format!("/library/app/{id}"))).await;
        if want.is_null() {
            tokio::time::sleep(Duration::from_millis(400)).await;
            assert_eq!(kit::eval(&page, &pill).await, Value::Null, "{over}");
        } else {
            kit::eventually(&page, &pill, want.clone()).await;
        }
    }

    // The library: what can still go back, soonest first.
    kit::eval(&page, &go("/library")).await;
    kit::eventually(
        &page,
        &pill,
        json!(["5 refundable", "first ends in 11 hours"]),
    )
    .await;
    let names =
        format!("[...{root}.shadowRoot.querySelectorAll('.name')].map((e) => e.textContent)");
    assert_eq!(
        kit::eval(&page, &names).await,
        json!([
            "Game 1000",
            "Game 730",
            "Game 1010",
            "Game 1001",
            "Game 1002"
        ])
    );

    // Steam changed and nothing is where it was: no pill, and no errors.
    kit::eval(&page, "window.opener.appStore = {}; true").await;
    kit::eval(&page, &go("/library/app/730")).await;
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(kit::eval(&page, &pill).await, Value::Null);
    let logs: Vec<_> = host
        .state()
        .logs
        .into_iter()
        .filter(|l| l.source.contains("refund") || l.level == "error")
        .collect();
    assert!(logs.is_empty(), "{logs:#?}");
    host.shutdown().await;
}

/// CheapShark, as it answered for Portal 2.
fn cheapshark(url: &str) -> (u16, String) {
    match url.strip_prefix("https://www.cheapshark.com/api/1.0/games?") {
        Some("steamAppID=620") => (200, r#"[{"gameID":"36","steamAppID":"620","cheapest":"1.99","external":"Portal 2"}]"#.into()),
        Some("id=36") => (200, r#"{"info":{"title":"Portal 2"},"cheapestPriceEver":{"price":"0.99","date":1561480000},"deals":[{"storeID":"3","dealID":"xy%3D","price":"2.49","retailPrice":"9.99"},{"storeID":"1","dealID":"rwQ2%2BmM6b2VE%3D","price":"1.99","retailPrice":"9.99"}]}"#.into()),
        _ => (404, "[]".into()),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn price_history_on_a_store_page() {
    let _serial = SERIAL.lock().await;
    use std::sync::{Arc, Mutex};
    let chrome = require_chrome!();
    let home = tempfile::tempdir().unwrap();
    let paths = Paths::new(home.path());
    paths.ensure().unwrap();
    copy_dir(
        &examples().join("plugins/price-history"),
        &paths.home.join("plugins/price-history"),
    );
    Config {
        enabled: vec!["plugin:price-history".into()],
        ..Config::default()
    }
    .save(&paths.config_file())
    .unwrap();
    type Seen = Arc<Mutex<Vec<(String, Vec<(String, String)>)>>>;
    let seen: Seen = Arc::default();
    let log = seen.clone();
    let fixtures = Fixtures::start().await;
    let browser = Browser::launch(&chrome, 0, kit::STEAM_UA).await;
    let test = browser.connect().await;
    let host = Host::start(HostConfig {
        paths: paths.clone(),
        supervisor: SupervisorConfig {
            locator: LocatorConfig::direct(browser.addr, IdentityPolicy::Steam),
            profile: stellar_core::SteamProfile::default(),
            ..Default::default()
        },
        routes: RouteTable::default(),
        watch: false,
        debounce: Duration::from_millis(100),
        steam_root: None,
        open_window: None,
        http: Some(stellar_runtime::HttpOverride(Arc::new(
            move |url: &str, headers: &[(String, String)]| {
                log.lock().unwrap().push((url.to_owned(), headers.to_vec()));
                Ok(cheapshark(url))
            },
        ))),
    })
    .unwrap();

    // Nothing on the Store until it's allowed there.
    let (_a, page) = kit::open_page(
        &test,
        &fixtures.url("/store.steampowered.com/app/620/Portal_2/"),
    )
    .await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    let there = "!!document.querySelector('[data-stellar-plugin]')";
    assert_eq!(kit::eval(&page, there).await, json!(false));
    assert!(seen.lock().unwrap().is_empty());
    host.grant("plugin:price-history", Permission::Web, true)
        .await
        .unwrap();

    // Above the buy box, dressed like it, and plain about whose prices these are.
    let card = "document.querySelector('#game_area_purchase > [data-stellar-plugin=\"price-history\"]:first-child')";
    let words = |sel: &str| {
        format!(
            "{card} && [...{card}.shadowRoot.querySelectorAll('{sel}')].map((e) => e.textContent)"
        )
    };
    kit::eventually(
        &page,
        &words(".amount, .fact:nth-child(2) .aside, .verdict, .from"),
        json!([
            "US$0.99-90%",
            "US$1.99-80%",
            "at Steam",
            "Has been 50% cheaper",
            "US prices from CheapShark; yours may differ"
        ]),
    )
    .await;
    assert_eq!(
        kit::eval(&page, &words("li .shop")).await,
        json!(["Steam", "Green Man Gaming"])
    );
    assert_eq!(
        kit::eval(&page, &format!("getComputedStyle({card}).backgroundImage === getComputedStyle(document.querySelector('.game_area_purchase_game')).backgroundImage")).await,
        json!(true)
    );
    // Two questions, with nothing in them but numbers; none on the next visit.
    let asked = |n: usize| {
        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), n, "{seen:?}");
        for (url, headers) in seen.iter() {
            assert!(url.starts_with("https://www.cheapshark.com/"), "{url}");
            assert!(headers.iter().all(|(n, _)| n == "accept"), "{headers:?}");
        }
    };
    asked(2);
    let (_b, again) =
        kit::open_page(&test, &fixtures.url("/store.steampowered.com/app/620/")).await;
    kit::eventually(&again, &format!("!!{card}"), json!(true)).await;
    asked(2);

    // Not on the cart, and not for a game CheapShark doesn't follow.
    let (_c, cart) = kit::open_page(&test, &fixtures.url("/store.steampowered.com/cart/")).await;
    let (_d, free) = kit::open_page(&test, &fixtures.url("/store.steampowered.com/app/730/")).await;
    tokio::time::sleep(Duration::from_millis(700)).await;
    assert_eq!(kit::eval(&cart, there).await, json!(false));
    assert_eq!(kit::eval(&free, there).await, json!(false));
    asked(3);
    assert!(
        host.state().logs.iter().all(|l| l.level != "error"),
        "{:?}",
        host.state().logs
    );
    host.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn faceit_stats_on_a_community_profile() {
    let _serial = SERIAL.lock().await;
    use std::sync::{Arc, Mutex};
    let chrome = require_chrome!();
    let home = tempfile::tempdir().unwrap();
    let paths = Paths::new(home.path());
    paths.ensure().unwrap();
    copy_dir(
        &examples().join("plugins/faceit-stats"),
        &paths.home.join("plugins/faceit-stats"),
    );
    Config {
        enabled: vec!["plugin:faceit-stats".into()],
        ..Config::default()
    }
    .save(&paths.config_file())
    .unwrap();

    // Steam's public profile XML, Leetify and FACEIT, as the host would see them.
    type Seen = Arc<Mutex<Vec<(String, Vec<(String, String)>)>>>;
    let seen: Seen = Arc::default();
    let log = seen.clone();
    let http =
        stellar_runtime::HttpOverride(Arc::new(move |url: &str, headers: &[(String, String)]| {
            log.lock().unwrap().push((url.to_owned(), headers.to_vec()));
            Ok(faceit_world(url))
        }));

    let fixtures = Fixtures::start().await;
    let browser = Browser::launch(&chrome, 0, kit::STEAM_UA).await;
    let test = browser.connect().await;
    let host = Host::start(HostConfig {
        paths: paths.clone(),
        supervisor: SupervisorConfig {
            locator: LocatorConfig::direct(browser.addr, IdentityPolicy::Steam),
            // Steam's own rules: the profile is a web page, as in Steam.
            profile: stellar_core::SteamProfile::default(),
            ..Default::default()
        },
        routes: RouteTable::default(),
        watch: false,
        debounce: Duration::from_millis(100),
        steam_root: None,
        open_window: None,
        http: Some(http),
    })
    .unwrap();

    // A signed-in web page: nothing runs there until `web` is granted.
    let (_a, page) = kit::open_page(
        &test,
        &fixtures.url("/steamcommunity.com/profiles/76561198000000001"),
    )
    .await;
    let view = host
        .state()
        .packages
        .into_iter()
        .find(|p| p.id == "plugin:faceit-stats")
        .unwrap();
    assert_eq!(view.needs, vec![Permission::Web]);
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(
        kit::eval(&page, "!!document.querySelector('[data-stellar-plugin]')").await,
        json!(false)
    );
    host.grant("plugin:faceit-stats", Permission::Web, true)
        .await
        .unwrap();

    // No key needed: Steam's public facts, and the FACEIT level from Leetify.
    let card =
        "document.querySelector('.profile_rightcol > [data-stellar-plugin=\"faceit-stats\"]')";
    let sr = format!("{card}.shadowRoot");
    let rows = format!(
        "[...{sr}.querySelectorAll('.steam li')].map((l) => `${{l.className}}|${{l.textContent}}`)"
    );
    kit::eventually(
        &page,
        &format!("{card} && {sr}.querySelector('.stats') ? {rows} : null"),
        json!([
            "|Created:August 31, 2016",
            "restr bad|Restrictions:VACTradeLimited",
            "|CS2 since:February 11, 2024",
            "|CS total hours:1,424",
            "|CS2 last 2 weeks hours:70.9"
        ]),
    )
    .await;
    let faceit = |sr: &str| {
        format!(
            "({{ flags: [...{sr}.querySelectorAll('.restr b')].map((b) => b.className), \
               level: {sr}.querySelector('.level svg').getAttribute('aria-label'), \
               name: {sr}.querySelector('.title').textContent, \
               stats: {sr}.querySelector('.stats').textContent, \
               via: {sr}.querySelector('.faceit').dataset.source, \
               more: {sr}.querySelector('a.more').href, \
               sites: [...{sr}.querySelectorAll('.sites a')].map((a) => a.href) }})"
        )
    };
    assert_eq!(
        kit::eval(&page, &faceit(&sr)).await,
        json!({
            "flags": ["flag-bad", "flag-ok", "flag-ok"],
            "level": "FACEIT level 8",
            "name": "FACEITLevel 8",
            "stats": "18,250Premier54%Win rate312Matches",
            "via": "leetify",
            "more": "https://faceitfinder.com/profile/76561198000000001",
            "sites": [
                "https://csstats.gg/player/76561198000000001",
                "https://leetify.com/app/profile/76561198000000001"
            ]
        })
    );
    // The stats row pages through more numbers.
    kit::eval(
        &page,
        &format!("{sr}.querySelector('.pager').click(); true"),
    )
    .await;
    assert_eq!(
        kit::eval(&page, &format!("{sr}.querySelector('.stats').textContent")).await,
        json!("71Aim48Utility+2.1Leetify")
    );
    kit::pixel(&page, 0, 0, Some("faceit-stats-leetify.png")).await;
    {
        let seen = seen.lock().unwrap();
        let urls: Vec<&str> = seen.iter().map(|(u, _)| u.as_str()).collect();
        assert_eq!(seen.len(), 4, "{urls:?}");
        for (url, headers) in seen.iter() {
            assert!(
                url.starts_with("https://steamcommunity.com/profiles/76561198000000001/")
                    || url.starts_with("https://api-public.cs-prod.leetify.com/"),
                "{url}"
            );
            assert!(
                headers.iter().all(|(n, _)| n == "accept"),
                "{url}: {headers:?}"
            );
        }
    }

    // The key is optional, behind the gear.
    kit::eval(&page, &format!("{sr}.querySelector('.gear').click(); true")).await;
    kit::eventually(
        &page,
        &format!("!!{sr}.querySelector('input[type=password]')"),
        json!(true),
    )
    .await;

    // A malformed key is refused in the card; a real-looking one is saved and used.
    let submit = |key: &str| {
        format!(
            "(() => {{ const r = {sr}; r.querySelector('input').value = '{key}'; \
             r.querySelector('form').requestSubmit(); return true; }})()"
        )
    };
    kit::eval(&page, &submit("nope")).await;
    kit::eventually(
        &page,
        &format!("{sr}.querySelector('.err') !== null"),
        json!(true),
    )
    .await;
    let key = "0f1e2d3c-4b5a-6978-8796-a5b4c3d2e1f0";
    kit::eval(&page, &submit(key)).await;
    kit::eventually(
        &page,
        &format!("{sr}.querySelector('.faceit').dataset.source ?? null"),
        json!("faceit"),
    )
    .await;
    let shown = probe(
        &page,
        &format!(
            "{{ name: {sr}.querySelector('.title .name').textContent, \
               link: {sr}.querySelector('.title a').href, \
               flag: ({sr}.querySelector('.title img') || {{}}).alt || {sr}.querySelector('.title .cc').textContent, \
               stats: {sr}.querySelector('.stats').textContent, \
               more: {sr}.querySelector('a.more').href }}"
        ),
    )
    .await;
    assert_eq!(
        shown,
        json!({
            "name": "ada_frags",
            "link": "https://www.faceit.com/en/players/ada_frags",
            "flag": "GB",
            "stats": "1,204Matches2,145ELO1.21K/D",
            "more": "https://faceittracker.net/players/ada_frags"
        })
    );
    kit::eval(
        &page,
        &format!("{sr}.querySelector('.pager').click(); true"),
    )
    .await;
    assert_eq!(
        kit::eval(&page, &format!("{sr}.querySelector('.stats').textContent")).await,
        json!("48%Headshots86.4ADR54%Win rate")
    );
    kit::pixel(&page, 0, 0, Some("faceit-stats.png")).await;

    // The key went to FACEIT and nowhere else.
    {
        let seen = seen.lock().unwrap();
        for (url, headers) in seen.iter() {
            let keyed = headers.iter().any(|(n, _)| n == "authorization");
            assert_eq!(
                keyed,
                url.starts_with("https://open.faceit.com/data/v4/"),
                "{url}"
            );
            if keyed {
                assert!(headers.contains(&("authorization".into(), format!("Bearer {key}"))));
            }
        }
    }
    let stored = std::fs::read_to_string(paths.state().join("storage/faceit-stats.json")).unwrap();
    assert!(
        stored.contains(key) && !stored.contains("segments"),
        "{stored}"
    );

    // A vanity URL: the SteamID comes from the page; this one has no FACEIT
    // account, and its Steam profile is private.
    let (_b, vanity) = kit::open_page(&test, &fixtures.url("/steamcommunity.com/id/ada")).await;
    kit::eventually(
        &vanity,
        &format!(
            "{sr}.querySelector('.msg strong') && {sr}.querySelector('.msg strong').textContent"
        ),
        json!("No FACEIT account"),
    )
    .await;
    assert_eq!(
        kit::eval(
            &vanity,
            &format!("{sr}.querySelector('.steam li:nth-child(4)').textContent")
        )
        .await,
        json!("CS total hours:Private")
    );
    assert!(
        seen.lock()
            .unwrap()
            .iter()
            .any(|(u, _)| u.ends_with("game_player_id=76561198000000002")),
        "read from g_rgProfileData"
    );

    // A profile's sub-page and Steam's own UI get no card.
    let (_c, games) = kit::open_page(
        &test,
        &fixtures.url("/steamcommunity.com/profiles/76561198000000001/games"),
    )
    .await;
    let (_d, library) = kit::open_page(&test, &fixtures.url("/library")).await;
    tokio::time::sleep(Duration::from_millis(800)).await;
    for p in [&games, &library] {
        assert_eq!(
            kit::eval(
                p,
                "document.querySelectorAll('[data-stellar-plugin]').length"
            )
            .await,
            json!(0)
        );
    }
    host.shutdown().await;
}

/// What Steam's public profile XML, Leetify and FACEIT answer in the FACEIT
/// Stats tests. Player ...01 has everything; ...02 is private on Steam and
/// has no FACEIT; anyone else is unknown everywhere.
fn faceit_world(url: &str) -> (u16, String) {
    let steam = "https://steamcommunity.com/profiles/76561198000000001/";
    let private = "https://steamcommunity.com/profiles/76561198000000002/";
    let xml = |body: &str| {
        (
            200,
            format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>{body}"#),
        )
    };
    match url {
        u if u == format!("{steam}?xml=1") => xml(
            "<profile><steamID64>76561198000000001</steamID64><privacyState>public</privacyState>\
             <vacBanned>1</vacBanned><tradeBanState>None</tradeBanState><isLimitedAccount>0</isLimitedAccount>\
             <memberSince>August 31, 2016</memberSince></profile>",
        ),
        u if u == format!("{steam}games/?tab=all&xml=1") => xml(
            "<gamesList><games><game><appID>440</appID><hoursOnRecord>3.2</hoursOnRecord></game>\
             <game><appID>730</appID><name><![CDATA[Counter-Strike 2]]></name>\
             <hoursLast2Weeks>70.9</hoursLast2Weeks><hoursOnRecord>1,424</hoursOnRecord></game></games></gamesList>",
        ),
        u if u == format!("{steam}stats/CSGO/?xml=1") => xml(
            "<playerstats><achievements>\
             <achievement closed=\"1\"><unlockTimestamp>1717652800</unlockTimestamp></achievement>\
             <achievement closed=\"1\"><unlockTimestamp>1707652800</unlockTimestamp></achievement>\
             <achievement closed=\"0\"><name>Not yet</name></achievement></achievements></playerstats>",
        ),
        u if u == format!("{private}?xml=1") => xml(
            "<profile><steamID64>76561198000000002</steamID64><privacyState>private</privacyState>\
             <vacBanned>0</vacBanned><tradeBanState>None</tradeBanState><isLimitedAccount>0</isLimitedAccount></profile>",
        ),
        "https://api-public.cs-prod.leetify.com/v3/profile?steam64_id=76561198000000001" => (
            200,
            json!({
                "name": "Ada", "steam64_id": "76561198000000001", "winrate": 0.54, "total_matches": 312,
                "ranks": { "leetify": 2.1, "premier": 18250, "faceit": 8, "faceit_elo": 2145, "competitive": [] },
                "rating": { "aim": 71.2, "utility": 48.4 }
            })
            .to_string(),
        ),
        "https://open.faceit.com/data/v4/players?game=cs2&game_player_id=76561198000000001" => (
            200,
            json!({
                "player_id": "f00d-1",
                "nickname": "ada_frags",
                "country": "gb",
                "faceit_url": "https://www.faceit.com/{lang}/players/ada_frags",
                "games": { "cs2": { "skill_level": 8, "faceit_elo": 2145 } }
            })
            .to_string(),
        ),
        "https://open.faceit.com/data/v4/players/f00d-1/stats/cs2" => (
            200,
            json!({ "lifetime": {
                "Matches": "1204", "Win Rate %": "54", "Average K/D Ratio": "1.21",
                "Average Headshots %": "48", "ADR": "86.37", "Longest Win Streak": "9",
                "segments": "dropped before caching"
            }})
            .to_string(),
        ),
        _ => (404, r#"{"errors":[{"message":"not found"}]}"#.into()),
    }
}

/// A release carries Stellar's own FACEIT key (the release build writes it
/// into the plugin): nobody enters one, and every player's FACEIT shows. If
/// that key is refused, Leetify still answers.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn faceit_stats_with_the_key_a_release_carries() {
    let _serial = SERIAL.lock().await;
    use std::sync::{Arc, Mutex};
    let chrome = require_chrome!();
    let home = tempfile::tempdir().unwrap();
    let paths = Paths::new(home.path());
    paths.ensure().unwrap();
    let dir = paths.home.join("plugins/faceit-stats");
    copy_dir(&examples().join("plugins/faceit-stats"), &dir);
    // What the release workflow does to the plugin.
    let shipped = "11111111-2222-3333-4444-555555555555";
    let js = std::fs::read_to_string(dir.join("faceit.js")).unwrap();
    let line = "const SHIPPED_KEY = '';";
    assert!(js.contains(line), "release.yml replaces this exact line");
    std::fs::write(
        dir.join("faceit.js"),
        js.replace(line, &format!("const SHIPPED_KEY = '{shipped}';")),
    )
    .unwrap();
    let mut cfg = Config {
        enabled: vec!["plugin:faceit-stats".into()],
        ..Config::default()
    };
    cfg.grant("plugin:faceit-stats", Permission::Web);
    cfg.save(&paths.config_file()).unwrap();

    // FACEIT takes the key for player ...01 and refuses it for ...03, whom
    // Leetify knows.
    type Seen = Arc<Mutex<Vec<(String, Vec<(String, String)>)>>>;
    let seen: Seen = Arc::default();
    let log = seen.clone();
    let http =
        stellar_runtime::HttpOverride(Arc::new(move |url: &str, headers: &[(String, String)]| {
            log.lock().unwrap().push((url.to_owned(), headers.to_vec()));
            if url.starts_with("https://open.faceit.com/") && url.contains("76561198000000003") {
                return Ok((401, "{}".into()));
            }
            if url.ends_with("steam64_id=76561198000000003") {
                return Ok(faceit_world(&url.replace("003", "001")));
            }
            Ok(faceit_world(url))
        }));
    let fixtures = Fixtures::start().await;
    let browser = Browser::launch(&chrome, 0, kit::STEAM_UA).await;
    let test = browser.connect().await;
    let host = Host::start(HostConfig {
        paths: paths.clone(),
        supervisor: SupervisorConfig {
            locator: LocatorConfig::direct(browser.addr, IdentityPolicy::Steam),
            profile: stellar_core::SteamProfile::default(),
            ..Default::default()
        },
        routes: RouteTable::default(),
        watch: false,
        debounce: Duration::from_millis(100),
        steam_root: None,
        open_window: None,
        http: Some(http),
    })
    .unwrap();

    let sr = "document.querySelector('[data-stellar-plugin=\"faceit-stats\"]').shadowRoot";
    let source = format!(
        "document.querySelector('[data-stellar-plugin]') && {sr}.querySelector('.stats') \
         ? [{sr}.querySelector('.faceit').dataset.source, !!{sr}.querySelector('input')] : null"
    );
    let (_a, page) = kit::open_page(
        &test,
        &fixtures.url("/steamcommunity.com/profiles/76561198000000001"),
    )
    .await;
    kit::eventually(&page, &source, json!(["faceit", false])).await;
    assert_eq!(
        probe(
            &page,
            &format!(
                "{{ name: {sr}.querySelector('.title .name').textContent, \
                   level: {sr}.querySelector('.level svg').getAttribute('aria-label'), \
                   stats: {sr}.querySelector('.stats').textContent }}"
            )
        )
        .await,
        json!({
            "name": "ada_frags",
            "level": "FACEIT level 8",
            "stats": "1,204Matches2,145ELO1.21K/D"
        })
    );
    // The key went to FACEIT and nowhere else, and isn't stored.
    for (url, headers) in seen.lock().unwrap().iter() {
        let keyed = headers.contains(&("authorization".into(), format!("Bearer {shipped}")));
        assert_eq!(keyed, url.starts_with("https://open.faceit.com/"), "{url}");
    }
    let stored = std::fs::read_to_string(paths.state().join("storage/faceit-stats.json"))
        .unwrap_or_default();
    assert!(!stored.contains(shipped), "{stored}");

    // FACEIT refuses the key for this player: Leetify answers, no key form.
    page.call_raw(
        "Page.navigate",
        json!({ "url": fixtures.url("/steamcommunity.com/profiles/76561198000000003") }),
    )
    .await
    .unwrap();
    kit::eventually(&page, &source, json!(["leetify", false])).await;
    host.shutdown().await;
}

/// Steam loads each Community page anew. FACEIT Stats must come back on
/// every profile, straight from one to the next, by ID or custom URL, not
/// only on the first (plugins once ran before the page had any content).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn faceit_stats_on_every_profile_you_open() {
    let _serial = SERIAL.lock().await;
    let chrome = require_chrome!();
    let home = tempfile::tempdir().unwrap();
    let paths = Paths::new(home.path());
    paths.ensure().unwrap();
    copy_dir(
        &examples().join("plugins/faceit-stats"),
        &paths.home.join("plugins/faceit-stats"),
    );
    let mut cfg = Config {
        enabled: vec!["plugin:faceit-stats".into()],
        ..Config::default()
    };
    cfg.grant("plugin:faceit-stats", Permission::Web);
    cfg.save(&paths.config_file()).unwrap();

    let fixtures = Fixtures::start().await;
    let browser = Browser::launch(&chrome, 0, kit::STEAM_UA).await;
    let test = browser.connect().await;
    let (_a, page) = kit::open_page(&test, &fixtures.url("/library")).await;
    let http =
        stellar_runtime::HttpOverride(std::sync::Arc::new(|url: &str, _: &[(String, String)]| {
            Ok(faceit_world(url))
        }));
    let host = Host::start(HostConfig {
        paths: paths.clone(),
        supervisor: SupervisorConfig {
            locator: LocatorConfig::direct(browser.addr, IdentityPolicy::Steam),
            profile: stellar_core::SteamProfile::default(),
            ..Default::default()
        },
        routes: RouteTable::default(),
        watch: false,
        debounce: Duration::from_millis(100),
        steam_root: None,
        open_window: None,
        http: Some(http),
    })
    .unwrap();

    let card = "document.querySelector('.profile_rightcol > [data-stellar-plugin=\"faceit-stats\"]') ? document.querySelector('[data-stellar-plugin=\"faceit-stats\"]').shadowRoot.querySelector('.sites a')?.href ?? null : null";
    for (path, id) in [
        (
            "/steamcommunity.com/profiles/76561198000000001",
            "76561198000000001",
        ),
        (
            "/steamcommunity.com/profiles/76561198000000003",
            "76561198000000003",
        ),
        // A custom URL: the ID comes from the page, which must exist by then.
        ("/steamcommunity.com/id/ada", "76561198000000002"),
        ("/library", ""),
        (
            "/steamcommunity.com/profiles/76561198000000004",
            "76561198000000004",
        ),
    ] {
        page.call_raw("Page.navigate", json!({ "url": fixtures.url(path) }))
            .await
            .unwrap();
        let want = if id.is_empty() {
            Value::Null
        } else {
            json!(format!("https://csstats.gg/player/{id}"))
        };
        kit::eventually(&page, card, want).await;
    }
    host.shutdown().await;
}

/// A Millennium theme's own settings (its skin.json "Conditions"): a choice
/// swaps the stylesheet it links, a slider sets its CSS variable, and both
/// show in the open window without a reload.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn theme_settings_restyle_the_open_window() {
    let _serial = SERIAL.lock().await;
    let chrome = require_chrome!();
    let home = tempfile::tempdir().unwrap();
    let paths = Paths::new(home.path());
    paths.ensure().unwrap();
    let dir = paths.themes().join("Tinted");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("skin.json"),
        json!({
            "name": "Tinted",
            "Patches": [{ "MatchRegexString": ".*", "TargetCss": "main.css" }],
            "Conditions": {
                "Accent": {
                    "default": "Blue",
                    "values": {
                        "Blue": { "TargetCss": { "affects": [".*"], "src": "blue.css" } },
                        "Red": { "TargetCss": { "affects": [".*"], "src": "red.css" } }
                    }
                },
                "Radius": {
                    "default": "4",
                    "slider": { "cssVariable": "--tint-radius", "min": 0, "max": 20, "step": 1, "unit": "px" }
                }
            }
        })
        .to_string(),
    )
    .unwrap();
    std::fs::write(dir.join("main.css"), "html { --tinted: 1; }").unwrap();
    std::fs::write(dir.join("blue.css"), "html { --tint: blue; }").unwrap();
    std::fs::write(dir.join("red.css"), "html { --tint: red; }").unwrap();
    let id = "theme:tinted";
    Config {
        enabled: vec![id.into()],
        ..Config::default()
    }
    .save(&paths.config_file())
    .unwrap();

    let fixtures = Fixtures::start().await;
    let browser = Browser::launch(&chrome, 0, kit::STEAM_UA).await;
    let test = browser.connect().await;
    let (_id, page) = kit::open_page(&test, &fixtures.url("/library")).await;
    let host = Host::start(HostConfig {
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
        watch: false,
        debounce: Duration::from_millis(100),
        steam_root: None,
        http: None,
        open_window: None,
    })
    .unwrap();

    let var = |name: &str| {
        format!("getComputedStyle(document.documentElement).getPropertyValue('{name}').trim()")
    };
    kit::eventually(&page, &var("--tinted"), json!("1")).await;
    kit::eventually(&page, &var("--tint"), json!("blue")).await;
    kit::eventually(&page, &var("--tint-radius"), json!("4px")).await;

    // The panel's options, as the host describes them.
    let state = host.watch_state().borrow().clone();
    let pkg = state.packages.iter().find(|p| p.id == id).unwrap();
    let opts = serde_json::to_value(&pkg.options).unwrap();
    assert_eq!(opts[0]["name"], "Accent");
    assert_eq!(opts[0]["choices"], json!(["Blue", "Red"]));
    assert_eq!(opts[1]["kind"], "slider");

    host.set_option(id, "Accent", Some("Red")).await.unwrap();
    kit::eventually(&page, &var("--tint"), json!("red")).await;
    host.set_option(id, "Radius", Some("12")).await.unwrap();
    kit::eventually(&page, &var("--tint-radius"), json!("12px")).await;
    // Out of range or unknown: refused, nothing changes.
    assert!(host.set_option(id, "Accent", Some("Purple")).await.is_err());
    assert!(host.set_option(id, "Nope", Some("1")).await.is_err());
    let saved = Config::load(&paths.config_file()).unwrap();
    assert_eq!(saved.theme_options[id]["Accent"], "Red");

    // Reset everything: back to the theme's defaults, and out of the config.
    host.set_option(id, "", None).await.unwrap();
    kit::eventually(&page, &var("--tint"), json!("blue")).await;
    kit::eventually(&page, &var("--tint-radius"), json!("4px")).await;
    let saved = Config::load(&paths.config_file()).unwrap();
    assert!(!saved.theme_options.contains_key(id));
    host.shutdown().await;
}
