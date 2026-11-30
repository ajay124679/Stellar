//! Stage 1 proof: Stellar injects CSS into a live Chromium (Steam stand-in),
//! and the rule visibly renders — verified by computed style *and* by the
//! colour of actual screenshot pixels.

#![allow(clippy::unwrap_used)]

use stellar_testkit as common;

use std::time::Duration;

use serde_json::json;
use stellar_core::cdp::commands::{page, target};
use stellar_core::{
    IdentityPolicy, InjectionSet, LocatorConfig, PageKind, Phase, Supervisor, SupervisorConfig,
    SupervisorHandle, TargetMatcher,
};
use stellar_testkit::{Browser, Fixtures, require_chrome};

const T: Duration = Duration::from_secs(20);
const BG: &str = "getComputedStyle(document.body).backgroundColor";

fn frost_css(r: u8, g: u8, b: u8) -> String {
    format!("body {{ background: rgb({r}, {g}, {b}) !important; }}")
}

fn supervisor(browser: &Browser, fixtures: &Fixtures) -> SupervisorHandle {
    Supervisor::spawn(SupervisorConfig {
        locator: LocatorConfig::direct(browser.addr, IdentityPolicy::Steam),
        profile: fixtures.profile(),
        backoff_initial: Duration::from_millis(100),
        backoff_max: Duration::from_millis(500),
        ..Default::default()
    })
}

async fn applied(sup: &SupervisorHandle, set: &str) {
    sup.wait_for(T, |s| s.is_applied_anywhere(set))
        .await
        .unwrap_or_else(|| panic!("{set} never applied: {:?}", sup.status()));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn css_rule_is_injected_and_visibly_rendered() {
    let chrome = require_chrome!();
    common::init_tracing();
    let fixtures = Fixtures::start().await;
    let browser = Browser::launch(&chrome, 0, common::STEAM_UA).await;
    let test = browser.connect().await;
    let (_lib, lib) = common::open_page(&test, &fixtures.url("/library")).await;
    let (_fr, friends) = common::open_page(&test, &fixtures.url("/friends")).await;

    assert_eq!(
        common::pixel(&lib, 400, 300, Some("01-before.png")).await,
        [255, 255, 255]
    );

    let sup = supervisor(&browser, &fixtures);
    sup.set_layer(
        "poc",
        vec![InjectionSet::css(
            "poc:frost",
            TargetMatcher::Kinds(vec![PageKind::MainWindow]),
            frost_css(11, 16, 32),
        )],
    );
    applied(&sup, "poc:frost").await;

    // 1. The rule is in effect…
    common::eventually(&lib, BG, json!("rgb(11, 16, 32)")).await;
    // 2. …and it actually rendered: the screenshot pixel is our colour.
    assert_eq!(
        common::pixel(&lib, 400, 300, Some("02-injected.png")).await,
        [11, 16, 32]
    );
    // 3. Targeting is respected: the friends list is untouched.
    assert_eq!(
        common::eval(&friends, BG).await,
        json!("rgb(255, 255, 255)")
    );
    // 4. Nothing leaks into Steam's main-world JS globals.
    assert_eq!(
        common::eval(&lib, "typeof window.__stellarStyles").await,
        json!("undefined")
    );
    assert_eq!(
        common::eval(
            &lib,
            "document.querySelectorAll('style[data-stellar]').length"
        )
        .await,
        json!(1)
    );

    let status = sup.status();
    assert_eq!(status.phase, Phase::Connected);
    let kinds: Vec<PageKind> = status.pages.iter().map(|p| p.kind).collect();
    assert!(
        kinds.contains(&PageKind::MainWindow) && kinds.contains(&PageKind::FriendsList),
        "{kinds:?}"
    );
    sup.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn injection_survives_reload_updates_in_place_and_unloads_cleanly() {
    let chrome = require_chrome!();
    let fixtures = Fixtures::start().await;
    let browser = Browser::launch(&chrome, 0, common::STEAM_UA).await;
    let test = browser.connect().await;
    let (_id, lib) = common::open_page(&test, &fixtures.url("/library")).await;

    let sup = supervisor(&browser, &fixtures);
    let matcher = TargetMatcher::Kinds(vec![PageKind::MainWindow]);
    sup.set_layer(
        "themes",
        vec![InjectionSet::css(
            "theme:frost",
            matcher.clone(),
            frost_css(1, 2, 3),
        )],
    );
    applied(&sup, "theme:frost").await;
    common::eventually(&lib, BG, json!("rgb(1, 2, 3)")).await;

    // Reload: the document-start script re-applies before first paint.
    lib.call(&page::Reload::default()).await.unwrap();
    tokio::time::sleep(Duration::from_millis(200)).await;
    common::wait_ready(&lib).await;
    common::eventually(&lib, BG, json!("rgb(1, 2, 3)")).await;
    assert_eq!(
        common::eval(
            &lib,
            "document.querySelectorAll('style[data-stellar]').length"
        )
        .await,
        json!(1)
    );

    // Hot update: same set id, new content → replaced, never duplicated.
    sup.set_layer(
        "themes",
        vec![InjectionSet::css(
            "theme:frost",
            matcher.clone(),
            frost_css(4, 5, 6),
        )],
    );
    common::eventually(&lib, BG, json!("rgb(4, 5, 6)")).await;
    assert_eq!(
        common::eval(
            &lib,
            "document.querySelectorAll('style[data-stellar]').length"
        )
        .await,
        json!(1)
    );

    // Steam-style head churn: something wipes <head>'s children → we come back.
    common::eval(&lib, "document.head.replaceChildren(); true").await;
    common::eventually(&lib, BG, json!("rgb(4, 5, 6)")).await;

    // Later stylesheet with equal specificity: ours is moved back to the end.
    common::eval(&lib, "const s=document.createElement('style'); s.textContent='body{background:rgb(9,9,9)!important}'; document.head.appendChild(s); true").await;
    common::eventually(&lib, BG, json!("rgb(4, 5, 6)")).await;

    // Unload: removal reverts the page and survives a reload (no zombie script).
    sup.set_layer("themes", vec![]);
    common::eventually(
        &lib,
        "document.querySelectorAll('style[data-stellar]').length",
        json!(0),
    )
    .await;
    common::eventually(&lib, BG, json!("rgb(9, 9, 9)")).await;
    lib.call(&page::Reload::default()).await.unwrap();
    tokio::time::sleep(Duration::from_millis(200)).await;
    common::wait_ready(&lib).await;
    assert_eq!(common::eval(&lib, BG).await, json!("rgb(255, 255, 255)"));
    sup.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn new_windows_and_retargeting_follow_steam() {
    let chrome = require_chrome!();
    let fixtures = Fixtures::start().await;
    let browser = Browser::launch(&chrome, 0, common::STEAM_UA).await;
    let test = browser.connect().await;

    let sup = supervisor(&browser, &fixtures);
    sup.set_layer(
        "poc",
        vec![InjectionSet::css(
            "poc:bp",
            TargetMatcher::Kinds(vec![PageKind::BigPicture]),
            frost_css(7, 8, 9),
        )],
    );
    sup.wait_for(T, |s| s.is_connected()).await.unwrap();

    // A Steam window opened *after* we connected.
    let (id, bp) = common::open_page(&test, &fixtures.url("/bigpicture")).await;
    common::eventually(&bp, BG, json!("rgb(7, 8, 9)")).await;

    // The same window navigates to something else → no longer a target → removed.
    bp.call(&page::Navigate {
        url: fixtures.url("/friends"),
    })
    .await
    .unwrap();
    common::wait_ready(&bp).await;
    sup.wait_for(T, |s| {
        s.page(&id)
            .is_some_and(|p| p.kind == PageKind::FriendsList && p.applied.is_empty())
    })
    .await
    .unwrap_or_else(|| panic!("{:?}", sup.status()));
    assert_eq!(common::eval(&bp, BG).await, json!("rgb(255, 255, 255)"));

    // Window closes → dropped from status.
    test.call(&target::CloseTarget {
        target_id: id.clone(),
    })
    .await
    .unwrap();
    sup.wait_for(T, |s| s.page(&id).is_none()).await.unwrap();
    sup.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn shutdown_removes_everything() {
    let chrome = require_chrome!();
    let fixtures = Fixtures::start().await;
    let browser = Browser::launch(&chrome, 0, common::STEAM_UA).await;
    let test = browser.connect().await;
    let (_id, lib) = common::open_page(&test, &fixtures.url("/library")).await;

    let sup = supervisor(&browser, &fixtures);
    sup.set_layer(
        "poc",
        vec![InjectionSet::css(
            "poc:x",
            TargetMatcher::Any,
            frost_css(1, 1, 1),
        )],
    );
    common::eventually(&lib, BG, json!("rgb(1, 1, 1)")).await;
    sup.shutdown().await;
    assert_eq!(sup.status().phase, Phase::Stopped);
    common::eventually(&lib, BG, json!("rgb(255, 255, 255)")).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn url_targeted_sets_follow_in_page_route_changes() {
    let chrome = require_chrome!();
    let fixtures = Fixtures::start().await;
    let browser = Browser::launch(&chrome, 0, stellar_testkit::STEAM_UA).await;
    let test = browser.connect().await;
    let (id, page) = stellar_testkit::open_page(&test, &fixtures.url("/library")).await;
    let sup = supervisor(&browser, &fixtures);
    sup.set_layer(
        "poc",
        vec![InjectionSet::css(
            "poc:route",
            TargetMatcher::UrlContains("tab=store".into()),
            frost_css(3, 3, 3),
        )],
    );
    sup.wait_for(T, |s| s.page(&id).is_some_and(|p| p.attached))
        .await
        .unwrap();
    assert_eq!(
        stellar_testkit::eval(&page, BG).await,
        json!("rgb(255, 255, 255)")
    );
    // A history-API route change: the URL changes, the window's kind does not.
    stellar_testkit::eval(
        &page,
        "history.pushState({}, '', '/library?tab=store'); true",
    )
    .await;
    stellar_testkit::eventually(&page, BG, json!("rgb(3, 3, 3)")).await;
    assert_eq!(sup.status().page(&id).unwrap().kind, PageKind::MainWindow);
    sup.shutdown().await;
}

/// Stellar's styles stay after the page's own stylesheets, so they win ties,
/// but they don't move for every script a page adds to `<head>`: moving a
/// `<style>` makes the browser parse it again, and Steam's store adds dozens
/// of scripts while it loads.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn styles_stay_last_without_moving_for_scripts() {
    let chrome = require_chrome!();
    let fixtures = Fixtures::start().await;
    let browser = Browser::launch(&chrome, 0, common::STEAM_UA).await;
    let test = browser.connect().await;
    let (_lib, lib) = common::open_page(&test, &fixtures.url("/library")).await;
    let sup = supervisor(&browser, &fixtures);
    sup.set_layer(
        "poc",
        vec![InjectionSet::css(
            "poc:frost",
            TargetMatcher::Kinds(vec![PageKind::MainWindow]),
            frost_css(11, 16, 32),
        )],
    );
    applied(&sup, "poc:frost").await;
    common::eventually(&lib, BG, json!("rgb(11, 16, 32)")).await;

    // Count how often the style is put back into <head>.
    common::eval(
        &lib,
        "(() => { window.__moves = 0; new MutationObserver((ms) => { for (const m of ms) for (const n of m.addedNodes) if (n.dataset && n.dataset.stellar) window.__moves++; }).observe(document.head, { childList: true }); return true; })()",
    )
    .await;
    common::eval(
        &lib,
        "(() => { for (let i = 0; i < 40; i++) document.head.appendChild(Object.assign(document.createElement('script'), { type: 'text/x-none' })); return true; })()",
    )
    .await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(common::eval(&lib, "window.__moves").await, json!(0));

    // A stylesheet of the page's own, added later, still lands before ours.
    common::eval(
        &lib,
        "(() => { const s = document.createElement('style'); s.textContent = 'body { background: rgb(200, 0, 0) !important; }'; document.head.appendChild(s); return true; })()",
    )
    .await;
    common::eventually(&lib, BG, json!("rgb(11, 16, 32)")).await;
    common::eventually(
        &lib,
        "document.head.lastElementChild.getAttribute('data-stellar') !== null",
        json!(true),
    )
    .await;
    assert_eq!(common::eval(&lib, "window.__moves").await, json!(1));

    // Loaded as `preload`, then switched to a stylesheet: ours still ends last.
    common::eval(
        &lib,
        "(() => { const l = document.createElement('link'); l.rel = 'preload'; l.as = 'style'; l.href = 'data:text/css,body%7Bbackground:rgb(0,200,0)!important%7D'; document.head.appendChild(l); setTimeout(() => { l.rel = 'stylesheet'; }, 50); return true; })()",
    )
    .await;
    common::eventually(&lib, "window.__moves", json!(2)).await;
    common::eventually(&lib, BG, json!("rgb(11, 16, 32)")).await;
    sup.shutdown().await;
}
