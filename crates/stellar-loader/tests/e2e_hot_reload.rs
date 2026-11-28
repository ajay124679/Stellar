//! Stage 2 end to end: files on disk → watcher → loader → supervisor → a
//! live Chromium page, with hot reload, theme switching and clean unload.

#![allow(clippy::unwrap_used)]

use std::path::Path;
use std::time::Duration;

use serde_json::json;
use stellar_core::{IdentityPolicy, LocatorConfig, Supervisor, SupervisorConfig, SupervisorHandle};
use stellar_loader::{Config, Library, Paths, compile_themes};
use stellar_testkit::{self as kit, Browser, Fixtures, require_chrome};

const BG: &str = "getComputedStyle(document.body).backgroundColor";

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn theme(paths: &Paths, id: &str, css: &str) {
    let dir = paths.themes().join(id);
    write(
        &dir.join("stellar.toml"),
        &format!(
            "manifest = 1\nid = \"{id}\"\nkind = \"theme\"\nname = \"{id}\"\nversion = \"1.0.0\"\n[[inject]]\ntargets = [\"main-window\"]\ncss = [\"theme.css\"]\n"
        ),
    );
    write(&dir.join("theme.css"), css);
}

fn enable(paths: &Paths, ids: &[&str]) {
    let mut cfg = Config::load(&paths.config_file()).unwrap();
    cfg.enabled = ids.iter().map(|s| (*s).to_owned()).collect();
    cfg.save(&paths.config_file()).unwrap();
}

/// The same loop `stellar run` uses, minus plugins.
fn spawn_reloader(paths: Paths, sup: SupervisorHandle) {
    let apply = move |paths: &Paths, sup: &SupervisorHandle| {
        let lib = Library::scan(paths, "steam-react-2023");
        let cfg = Config::load(&paths.config_file()).unwrap_or_default();
        sup.set_layer("themes", compile_themes(&lib, &cfg));
    };
    let mut watcher = stellar_loader::watch(&paths, Duration::from_millis(100)).unwrap();
    apply(&paths, &sup);
    tokio::spawn(async move {
        while watcher.changed().await.is_some() {
            apply(&paths, &sup);
        }
    });
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn hot_reload_switch_and_unload_on_a_live_page() {
    let chrome = require_chrome!();
    let home = tempfile::tempdir().unwrap();
    let paths = Paths::new(home.path());
    paths.ensure().unwrap();

    let fixtures = Fixtures::start().await;
    let browser = Browser::launch(&chrome, 0, kit::STEAM_UA).await;
    let test = browser.connect().await;
    let (_id, lib) = kit::open_page(&test, &fixtures.url("/library")).await;
    kit::eval(&lib, "window.__alive = 'same-document'; window.__ev = []; document.addEventListener('stellar:themechange', e => __ev.push(e.detail.theme + ':' + e.detail.active)); true").await;

    let sup = Supervisor::spawn(SupervisorConfig {
        locator: LocatorConfig::direct(browser.addr, IdentityPolicy::Steam),
        profile: fixtures.profile(),
        ..Default::default()
    });

    theme(
        &paths,
        "frost",
        "body { background: rgb(1, 2, 3) !important; }",
    );
    theme(
        &paths,
        "aurora",
        "body { background: rgb(7, 8, 9) !important; }",
    );
    enable(&paths, &["theme:frost"]);
    spawn_reloader(paths.clone(), sup.clone());

    // Enabled theme applies, with conventions in place.
    kit::eventually(&lib, BG, json!("rgb(1, 2, 3)")).await;
    kit::eventually(
        &lib,
        "document.documentElement.dataset.stellarThemes",
        json!("frost"),
    )
    .await;
    kit::eventually(
        &lib,
        "getComputedStyle(document.documentElement).getPropertyValue('--stellar-ice').trim()",
        json!("#9fd8ff"),
    )
    .await;

    // Edit the CSS on disk → the live page updates, without reloading.
    write(
        &paths.themes().join("frost/theme.css"),
        "body { background: rgb(4, 5, 6) !important; }",
    );
    kit::eventually(&lib, BG, json!("rgb(4, 5, 6)")).await;
    assert_eq!(
        kit::eval(&lib, "window.__alive").await,
        json!("same-document")
    );
    assert_eq!(
        kit::eval(
            &lib,
            "document.querySelectorAll('style[data-stellar]').length"
        )
        .await,
        json!(2),
        "tokens + one theme sheet"
    );

    // Switch themes in one config write.
    enable(&paths, &["theme:aurora"]);
    kit::eventually(&lib, BG, json!("rgb(7, 8, 9)")).await;
    kit::eventually(
        &lib,
        "document.documentElement.dataset.stellarThemes",
        json!("aurora"),
    )
    .await;
    kit::eventually(
        &lib,
        "__ev.join(',')",
        json!("frost:true,frost:false,aurora:true"),
    )
    .await;

    // A broken manifest does not take down the working theme.
    write(
        &paths.themes().join("aurora/stellar.toml"),
        "manifest = 1\nid = \"aurora\"",
    );
    tokio::time::sleep(Duration::from_millis(600)).await;
    // The broken package is now absent from the library, so aurora unloads —
    // but nothing crashes and the page is clean, not half-styled.
    kit::eventually(
        &lib,
        "document.querySelectorAll('style[data-stellar]').length",
        json!(0),
    )
    .await;

    // Disable everything → fully clean, still the same document.
    enable(&paths, &[]);
    kit::eventually(&lib, BG, json!("rgb(255, 255, 255)")).await;
    assert_eq!(
        kit::eval(
            &lib,
            "document.documentElement.hasAttribute('data-stellar-themes')"
        )
        .await,
        json!(false)
    );
    assert_eq!(
        kit::eval(&lib, "window.__alive").await,
        json!("same-document")
    );
    sup.shutdown().await;
}
