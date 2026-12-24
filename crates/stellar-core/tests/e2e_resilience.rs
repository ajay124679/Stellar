//! Stage 1 resilience: debug port not up yet, Steam restarting, wrong
//! process on the port, and real process-table discovery.

#![allow(clippy::unwrap_used)]

use stellar_testkit as common;

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use serde_json::json;
use stellar_core::discovery::{DiscoveryConfig, SystemProcesses};
use stellar_core::{
    IdentityPolicy, InjectionSet, LocateError, LocatorConfig, PageKind, Phase, Source, Supervisor,
    SupervisorConfig, TargetMatcher,
};
use stellar_testkit::{Browser, Fixtures, require_chrome};

const T: Duration = Duration::from_secs(30);
const BG: &str = "getComputedStyle(document.body).backgroundColor";

fn cfg(addr: SocketAddr, fixtures: &Fixtures) -> SupervisorConfig {
    SupervisorConfig {
        locator: LocatorConfig::direct(addr, IdentityPolicy::Steam),
        profile: fixtures.profile(),
        backoff_initial: Duration::from_millis(100),
        backoff_max: Duration::from_millis(400),
        ..Default::default()
    }
}

fn css() -> InjectionSet {
    InjectionSet::css(
        "poc:frost",
        TargetMatcher::Kinds(vec![PageKind::MainWindow]),
        "body{background:rgb(20,30,40)!important}",
    )
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn waits_for_debug_port_then_connects() {
    let chrome = require_chrome!();
    let fixtures = Fixtures::start().await;
    let port = common::free_port();
    let addr = SocketAddr::from(([127, 0, 0, 1], port));

    let sup = Supervisor::spawn(cfg(addr, &fixtures));
    sup.set_layer("poc", vec![css()]);
    // Nothing listening yet → it waits and retries instead of failing.
    let waiting = sup
        .wait_for(T, |s| matches!(s.phase, Phase::Waiting { .. }))
        .await
        .unwrap();
    assert!(
        matches!(waiting.phase, Phase::Waiting { ref code, .. } if code == "unreachable"),
        "{:?}",
        waiting.phase
    );

    tokio::time::sleep(Duration::from_millis(600)).await;
    let browser = Browser::launch(&chrome, port, common::STEAM_UA).await;
    let test = browser.connect().await;
    let (_id, lib) = common::open_page(&test, &fixtures.url("/library")).await;
    common::eventually(&lib, BG, json!("rgb(20, 30, 40)")).await;
    assert_eq!(sup.status().connections, 1);
    sup.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn reconnects_and_reinjects_after_steam_restart() {
    let chrome = require_chrome!();
    let fixtures = Fixtures::start().await;
    let port = common::free_port();
    let addr = SocketAddr::from(([127, 0, 0, 1], port));

    let first = Browser::launch(&chrome, port, common::STEAM_UA).await;
    let test = first.connect().await;
    let (_id, lib) = common::open_page(&test, &fixtures.url("/library")).await;
    let sup = Supervisor::spawn(cfg(addr, &fixtures));
    sup.set_layer("poc", vec![css()]);
    common::eventually(&lib, BG, json!("rgb(20, 30, 40)")).await;

    // "Steam quits."
    drop(test);
    first.kill().await;
    let lost = sup
        .wait_for(T, |s| matches!(s.phase, Phase::Waiting { .. }))
        .await
        .unwrap();
    assert!(
        lost.pages.is_empty(),
        "pages are cleared when the connection drops"
    );

    // "Steam starts again" on the same port, with a fresh window.
    let second = Browser::launch(&chrome, port, common::STEAM_UA).await;
    let test = second.connect().await;
    let (_id, lib) = common::open_page(&test, &fixtures.url("/library")).await;
    common::eventually(&lib, BG, json!("rgb(20, 30, 40)")).await;
    let s = sup
        .wait_for(T, |s| {
            s.is_connected() && s.is_applied_anywhere("poc:frost")
        })
        .await
        .unwrap();
    assert_eq!(s.connections, 2);
    sup.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn refuses_a_non_steam_endpoint() {
    let chrome = require_chrome!();
    let fixtures = Fixtures::start().await;
    let browser = Browser::launch(&chrome, 0, "Mozilla/5.0 Chrome/158 NotSteam").await;
    let err = stellar_core::locate(&LocatorConfig::direct(browser.addr, IdentityPolicy::Steam))
        .await
        .unwrap_err();
    assert!(matches!(err, LocateError::NotSteam { .. }), "{err:?}");

    let sup = Supervisor::spawn(cfg(browser.addr, &fixtures));
    let s = sup
        .wait_for(
            T,
            |s| matches!(&s.phase, Phase::Waiting { code, .. } if code == "not-steam"),
        )
        .await;
    assert!(s.is_some(), "{:?}", sup.status());
    sup.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn discovers_port_from_the_real_process_table() {
    let chrome = require_chrome!();
    // Unique marker so parallel tests' browsers can't be mistaken for ours.
    let marker = format!("StellarDiscovery{}", std::process::id());
    let ua = format!("{} {marker}", common::STEAM_UA);
    // `--remote-debugging-port=0`: the port is only knowable through the
    // DevToolsActivePort file in the helper's --user-data-dir.
    let browser = Browser::launch(&chrome, 0, &ua).await;

    let cfg = LocatorConfig {
        source: Source::Discover(DiscoveryConfig {
            client_names: vec![],
            helper_names: vec!["chrome".into(), "chromium".into(), "headless_shell".into()],
            fallback_ports: vec![],
            explicit_ports: vec![],
        }),
        identity: IdentityPolicy::UserAgentContains(marker),
        processes: Arc::new(SystemProcesses),
        ..LocatorConfig::default()
    };
    let ep = stellar_core::locate(&cfg).await.unwrap();
    assert_eq!(ep.addr, browser.addr);
    assert!(
        ep.source.contains("DevToolsActivePort"),
        "found via {}",
        ep.source
    );
    assert!(ep.ws_url.starts_with("ws://127.0.0.1:"));
}

/// Steam started long after Stellar: the window is themed about a second
/// after its debug port answers, not whenever a long back-off happens to end.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn notices_steam_soon_after_a_long_wait() {
    use std::sync::Mutex;
    use stellar_core::discovery::{ProcessInfo, ProcessSource};

    /// A process table that "Steam" shows up in when the test says so.
    #[derive(Default)]
    struct Later(Mutex<Vec<ProcessInfo>>);
    impl ProcessSource for Later {
        fn processes(&self) -> Vec<ProcessInfo> {
            self.0.lock().unwrap().clone()
        }
    }

    let chrome = require_chrome!();
    let fixtures = Fixtures::start().await;
    let procs = Arc::new(Later::default());
    let sup = Supervisor::spawn(SupervisorConfig {
        locator: LocatorConfig {
            processes: procs.clone(),
            ..LocatorConfig::default()
        },
        profile: fixtures.profile(),
        ..Default::default()
    });
    sup.set_layer("poc", vec![css()]);
    // Long enough for an unlimited back-off to be pausing for 4 to 8 s.
    tokio::time::sleep(Duration::from_secs(8)).await;
    assert!(
        matches!(&sup.status().phase, Phase::Waiting { code, .. } if code == "steam-not-running"),
        "{:?}",
        sup.status().phase
    );

    let browser = Browser::launch(&chrome, 0, common::STEAM_UA).await;
    let test = browser.connect().await;
    let (_id, lib) = common::open_page(&test, &fixtures.url("/library")).await;
    let started = std::time::Instant::now();
    *procs.0.lock().unwrap() = vec![ProcessInfo {
        pid: 1,
        name: "steamwebhelper".into(),
        cmd: vec![
            "/steam/steamwebhelper".into(),
            format!("--remote-debugging-port={}", browser.addr.port()),
        ],
        exe: None,
    }];
    common::eventually(&lib, BG, json!("rgb(20, 30, 40)")).await;
    let took = started.elapsed();
    assert!(took < Duration::from_secs(3), "took {took:?}");
    sup.shutdown().await;
}
