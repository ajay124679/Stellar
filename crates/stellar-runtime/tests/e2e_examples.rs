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

/// The full themes, tested one at a time.
const SOLO_THEMES: [&str; 12] = [
    "afterglow",
    "aurora",
    "deep-space",
    "glacier",
    "nebula",
    "noir",
    "oled",
    "sakura",
    "snowfall",
    "spacetheme",
    "stellar",
    "synthwave",
];

/// What runs together: one full theme, the add-ons, and every plugin.
const TOGETHER_THEMES: [&str; 3] = ["instant", "snowfall", "system-type"];

/// A Steam install with one game, for Install Size.
fn fake_steam(root: &Path) {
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
            // Every package is installed (Snowfall builds on Stellar's base).
            copy_dir(&dir, &paths.home.join(kind).join(&id));
            if kind == "plugins" || TOGETHER_THEMES.contains(&id.as_str()) {
                ids.push(format!("{}:{id}", &kind[..kind.len() - 1]));
            }
        }
    }
    let steam = tempfile::tempdir().unwrap();
    fake_steam(steam.path());
    let mut cfg = Config {
        enabled: ids.clone(),
        design_tokens: true,
        ..Config::default()
    };
    // FACEIT Stats waits for its `web` grant, as a user would give it.
    cfg.grant("plugin:faceit-stats", Permission::Web);
    cfg.save(&paths.config_file()).unwrap();

    // Pre-seed storage: a tuned Nebula, and a break reminder due almost at once.
    let storage = paths.state().join("storage");
    std::fs::create_dir_all(&storage).unwrap();
    std::fs::write(
        storage.join("theme-tuner.json"),
        r#"{"values":{"--nebula-tint":0.5}}"#,
    )
    .unwrap();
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
        http: None,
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
            p.warnings.is_empty() || p.id == "plugin:faceit-stats",
            "{}: {:?}",
            p.id,
            p.warnings
        );
    }
    kit::eventually(
        &page,
        "document.querySelectorAll('[data-stellar-plugin]').length",
        json!(6),
    )
    .await;

    // ── Themes ──
    let themes = probe(
        &page,
        "(document.documentElement.dataset.stellarThemes || '').split(' ').sort()",
    )
    .await;
    assert_eq!(themes, json!(["instant", "snowfall", "system-type"]));
    let look = probe(&page, r#"{
        snow: [getComputedStyle(document.body, '::before').animationName, getComputedStyle(document.body, '::after').animationName],
        snowStilledByInstant: getComputedStyle(document.body, '::before').animationDuration,
        font: getComputedStyle(document.body).fontFamily.split(',')[0],
        palette: getComputedStyle(document.documentElement).getPropertyValue('--sl-accent').trim(),
        layout: [...document.querySelectorAll('style[data-stellar]')].some((s) => (s.dataset.stellar || s.id).includes('base-')),
    }"#)
    .await;
    assert_eq!(
        look["layout"], true,
        "Stellar's base comes in under Snowfall"
    );
    assert_eq!(
        look["palette"], "rgb(205 238 255)",
        "with Snowfall's palette on top"
    );
    assert_eq!(
        look["snow"],
        json!(["stellar-snowfall-far", "stellar-snowfall-near"])
    );
    assert_eq!(
        look["snowStilledByInstant"], "1e-05s",
        "Instant overrides every animation, as documented"
    );
    assert_eq!(look["font"], "system-ui");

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
            "{{ total: {size}.shadowRoot.querySelector('.total').textContent, \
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

    // ── Break Reminder: due almost immediately with the seeded interval ──
    kit::eventually(&page, "document.querySelector('[data-stellar-plugin=\"break-reminder\"]').shadowRoot.querySelector('.toast').classList.contains('show')", json!(true)).await;

    // ── Theme Tuner: stored value applied; Alt+T shows controls for the active themes ──
    assert_eq!(
        kit::eval(
            &page,
            "document.documentElement.style.getPropertyValue('--nebula-tint')"
        )
        .await,
        json!("0.5")
    );
    kit::eval(&page, "window.dispatchEvent(new KeyboardEvent('keydown', { key: 't', code: 'KeyT', altKey: true, bubbles: true })); true").await;
    kit::eventually(&page, "document.querySelector('[data-stellar-plugin=\"theme-tuner\"]').shadowRoot.querySelectorAll('input[type=range]').length", json!(1)).await;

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
        "document.querySelectorAll('[data-stellar-plugin], style[data-stellar]').length",
        json!(0),
    )
    .await;
    let after = probe(
        &page,
        r#"{
        themes: document.documentElement.hasAttribute('data-stellar-themes'),
        vars: document.documentElement.style.length,
        overlay: getComputedStyle(document.documentElement, '::after').content,
        font: getComputedStyle(document.body).fontFamily.split(',')[0],
    }"#,
    )
    .await;
    assert_eq!(after["themes"], false);
    assert_eq!(after["vars"], 0, "Theme Tuner removed its variables");
    assert_eq!(after["overlay"], "none");
    assert_ne!(after["font"], "system-ui");
    host.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn each_colour_layer_theme_applies_alone_and_leaves_cleanly() {
    let _serial = SERIAL.lock().await;
    let chrome = require_chrome!();
    let home = tempfile::tempdir().unwrap();
    let paths = Paths::new(home.path());
    paths.ensure().unwrap();
    for id in SOLO_THEMES {
        copy_dir(
            &examples().join("themes").join(id),
            &paths.home.join("themes").join(id),
        );
    }
    Config::default().save(&paths.config_file()).unwrap();

    let fixtures = Fixtures::start().await;
    let browser = Browser::launch(&chrome, 0, kit::STEAM_UA).await;
    let test = browser.connect().await;
    let (_id, page) = kit::open_page(&test, &fixtures.url("/library")).await;
    // Stand-ins for the Steam components the themes style by their readable
    // class names (the real ones carry generated classes alongside).
    kit::eval(
        &page,
        r#"document.body.insertAdjacentHTML('beforeend', `
          <div class="DesktopUI _3xKZ1" id="ui">
            <div class="Wrapper ForceOpaqueBackground" id="wrap"><div class="OuterFrame">
              <div class="TopBar _7aQ" id="topbar"><div class="TitleBar _9aZq" id="title"></div></div>
            </div></div>
            <button class="DialogButton _1fRl" id="btn">Settings</button>
            <button class="DialogButton Primary _1fRl" id="primary">OK</button>
            <div class="PlayButtonContainer"><button class="PlayButton _2hYt" id="play"><svg class="SVGIcon_Play"></svg>Play</button></div>
          </div>`); true"#,
    )
    .await;
    let before = probe(&page, SIGNATURE).await;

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

    for id in SOLO_THEMES {
        Config {
            enabled: vec![format!("theme:{id}")],
            ..Config::default()
        }
        .save(&paths.config_file())
        .unwrap();
        host.reload();
        kit::eventually(
            &page,
            "document.documentElement.dataset.stellarThemes || ''",
            json!(id),
        )
        .await;
        let look = probe(&page, SIGNATURE).await;
        let expect = |key: &str, want: Value| {
            assert_eq!(look[key], want, "{id}: {key} in {look:#}");
        };
        // SpaceTheme is its own layout; every other full look builds on Stellar's base.
        expect(
            "base",
            json!(if id == "spacetheme" {
                "spacetheme"
            } else {
                "stellar"
            }),
        );
        let accent = |want: &str| expect("slAccent", json!(want));
        let radius = |want: &str| expect("slRadius", json!(want));
        let play_gradient = || expect("playGradient", json!(true));
        match id {
            "spacetheme" => {
                expect("stAccent", json!("102, 108, 255"));
                expect("stRadius", json!("8px"));
            }
            "stellar" => {
                accent("#7aa7ff");
                radius("10px");
                play_gradient();
                expect("topbarLine", json!(true));
            }
            "afterglow" => {
                accent("rgb(180 155 255)");
                radius("14px");
                expect("playRadius", json!("999px"));
                play_gradient();
                expect("after", json!(["screen", "0.7"]));
            }
            "aurora" => {
                accent("rgb(127 220 196)");
                radius("16px");
                play_gradient();
                expect("after", json!(["screen", "0.6"]));
                expect("afterAnimation", json!("stellar-aurora-drift"));
            }
            "deep-space" => {
                accent("rgb(143 124 255)");
                play_gradient();
                expect("after", json!(["screen", "0.6"]));
            }
            "glacier" => {
                accent("rgb(159 216 255)");
                play_gradient();
            }
            "nebula" => {
                accent("rgb(168 156 255)");
                expect("after", json!(["soft-light", "0.5"]));
            }
            "noir" => {
                accent("rgb(235 235 235)");
                radius("3px");
                expect("before", json!("saturation"));
            }
            "oled" => {
                accent("rgb(235 235 235)");
                expect("wrapBg", json!("rgb(0, 0, 0)"));
            }
            "sakura" => {
                accent("rgb(255 159 195)");
                expect("playRadius", json!("999px"));
                expect(
                    "petals",
                    json!(["stellar-sakura-far", "stellar-sakura-near"]),
                );
            }
            "snowfall" => {
                accent("rgb(205 238 255)");
                expect(
                    "petals",
                    json!(["stellar-snowfall-far", "stellar-snowfall-near"]),
                );
            }
            "synthwave" => {
                accent("rgb(255 79 216)");
                radius("4px");
                play_gradient();
                expect("after", json!(["screen", "0.5"]));
            }
            other => panic!("no checks for {other}"),
        }
        assert_ne!(look, before, "{id} changed nothing");
    }

    // Off again: back exactly to how the page looked before any theme.
    Config::default().save(&paths.config_file()).unwrap();
    host.reload();
    kit::eventually(
        &page,
        "document.querySelectorAll('style[data-stellar]').length",
        json!(0),
    )
    .await;
    assert_eq!(probe(&page, SIGNATURE).await, before);
    host.shutdown().await;
}

/// The computed styles the solo themes change.
const SIGNATURE: &str = r#"(() => {
  const html = document.documentElement;
  const after = getComputedStyle(html, '::after');
  const s = (id) => getComputedStyle(document.getElementById(id));
  return {
    after: after.content === 'none' ? null : [after.mixBlendMode, after.opacity],
    afterAnimation: after.content === 'none' ? null : after.animationName,
    petals: getComputedStyle(document.body, '::before').content === 'none' ? null
      : [getComputedStyle(document.body, '::before').animationName, getComputedStyle(document.body, '::after').animationName],
    font: getComputedStyle(document.body).fontFamily.split(',')[0].replaceAll('"', ''),
    bodyBg: getComputedStyle(document.body).backgroundColor,
    uiBg: s('ui').backgroundColor,
    buttonRadius: s('btn').borderTopLeftRadius,
    buttonColor: s('btn').color,
    primaryBg: s('primary').backgroundColor,
    primaryImage: s('primary').backgroundImage.includes('gradient'),
    playStyle: s('play').fontStyle,
    titleImage: s('title').backgroundImage,
    uiFilter: s('ui').filter,
    stAccent: getComputedStyle(document.body).getPropertyValue('--st-accent-1').trim() || null,
    before: getComputedStyle(html, '::before').content === 'none' ? null : getComputedStyle(html, '::before').mixBlendMode,
    base: (() => { const keys = [...document.querySelectorAll('style[data-stellar]')].map((st) => st.dataset.stellar || st.id || '');
      return keys.some((k) => k.includes('src/css/regular.css') || k.includes('src-css-regular.css')) ? 'spacetheme' : keys.some((k) => k.includes('stellar.css')) ? 'stellar' : null; })(),
    stRadius: getComputedStyle(html).getPropertyValue('--st-border-radius').trim() || null,
    slAccent: getComputedStyle(html).getPropertyValue('--sl-accent').trim() || null,
    slRadius: getComputedStyle(html).getPropertyValue('--sl-radius').trim() || null,
    playGradient: s('play').backgroundImage.includes('gradient'),
    playRadius: s('play').borderTopLeftRadius,
    wrapBg: s('wrap').backgroundColor,
    topbarLine: s('topbar').borderBottomWidth === '1px',
    titleFilter: s('title').filter,
  };
})()"#;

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

    // FACEIT's API, as the host would see it.
    type Seen = Arc<Mutex<Vec<(String, Vec<(String, String)>)>>>;
    let seen: Seen = Arc::default();
    let log = seen.clone();
    let http =
        stellar_runtime::HttpOverride(Arc::new(move |url: &str, headers: &[(String, String)]| {
            log.lock().unwrap().push((url.to_owned(), headers.to_vec()));
            let api = "https://open.faceit.com/data/v4/";
            Ok(match url.strip_prefix(api).unwrap_or(url) {
                "players?game=cs2&game_player_id=76561198000000001" => (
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
                "players/f00d-1/stats/cs2" => (
                    200,
                    json!({ "lifetime": {
                        "Matches": "1204", "Win Rate %": "54", "Average K/D Ratio": "1.21",
                        "Average Headshots %": "48", "Recent Results": ["1", "0", "1", "1", "0"],
                        "segments": "dropped before caching"
                    }})
                    .to_string(),
                ),
                _ => (404, r#"{"errors":[{"message":"not found"}]}"#.into()),
            })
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

    // No key yet: the card asks for one, and nothing is requested.
    let card =
        "document.querySelector('.profile_rightcol > [data-stellar-plugin=\"faceit-stats\"]')";
    let sr = format!("{card}.shadowRoot");
    kit::eventually(
        &page,
        &format!("!!({card} && {sr}.querySelector('input[type=password]'))"),
        json!(true),
    )
    .await;
    assert!(seen.lock().unwrap().is_empty());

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
        &format!("{sr}.querySelector('.elo') && {sr}.querySelector('.elo').textContent"),
        json!("2,145ELO"),
    )
    .await;
    let shown = probe(
        &page,
        &format!(
            "{{ level: {sr}.querySelector('.level').textContent, \
               nick: {sr}.querySelector('.nick').textContent, \
               link: {sr}.querySelector('.nick').href, \
               stats: [...{sr}.querySelectorAll('dd')].map((d) => d.textContent), \
               recent: [...{sr}.querySelectorAll('.recent b')].map((b) => b.textContent).join('') }}"
        ),
    )
    .await;
    assert_eq!(
        shown,
        json!({
            "level": "8",
            "nick": "ada_frags ↗",
            "link": "https://www.faceit.com/en/players/ada_frags",
            "stats": ["1,204", "54%", "1.21", "48%"],
            "recent": "WLWWL",
        })
    );
    kit::pixel(&page, 0, 0, Some("faceit-stats.png")).await;

    // Only FACEIT's API was asked, always with the user's key.
    {
        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), 2);
        for (url, headers) in seen.iter() {
            assert!(url.starts_with("https://open.faceit.com/data/v4/"), "{url}");
            assert!(headers.contains(&("authorization".into(), format!("Bearer {key}"))));
        }
    }
    let stored = std::fs::read_to_string(paths.state().join("storage/faceit-stats.json")).unwrap();
    assert!(
        stored.contains(key) && !stored.contains("segments"),
        "{stored}"
    );

    // A vanity URL: the SteamID comes from the page; this one has no FACEIT account.
    let (_b, vanity) = kit::open_page(&test, &fixtures.url("/steamcommunity.com/id/ada")).await;
    kit::eventually(
        &vanity,
        &format!("{sr}.querySelector('.note') && {sr}.querySelector('.note').textContent"),
        json!("No FACEIT CS2 account is linked to this Steam profile."),
    )
    .await;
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
