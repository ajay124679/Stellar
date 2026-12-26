//! Test harness: a real Chromium standing in for Steam's CEF.
//!
//! Steam's UI *is* Chromium (CEF) exposing the same DevTools protocol, so a
//! headless Chromium with a Steam-like user agent and pages titled like
//! Steam's windows exercises the exact code paths Stellar uses in production.
//! What it cannot reproduce — Steam's real page structure and class names —
//! is covered by the fragility strategy in docs/ARCHITECTURE.md, not by tests.

#![allow(
    clippy::unwrap_used,
    clippy::missing_panics_doc,
    missing_debug_implementations
)]

use std::net::SocketAddr;
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

use stellar_core::cdp::commands::{page, runtime, target};
use stellar_core::cdp::{Connection, ConnectionOptions, Session, TargetId};
use stellar_core::{PageKind, Pattern, Rule, SteamProfile};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

pub const STEAM_UA: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36 Valve Steam Client";

pub fn init_tracing() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .with_test_writer()
        .try_init();
}

/// Locate a Chromium binary, or `None` to skip browser tests.
pub fn chrome_path() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("STELLAR_TEST_CHROME") {
        return Some(PathBuf::from(p));
    }
    let candidates = [
        "/opt/pw-browsers/chromium-1243/chrome-linux64/chrome",
        "/usr/bin/chromium",
        "/usr/bin/chromium-browser",
        "/usr/bin/google-chrome",
    ];
    if let Some(p) = candidates.iter().map(PathBuf::from).find(|p| p.exists()) {
        return Some(p);
    }
    // Any Playwright-installed chromium.
    let root = std::fs::read_dir("/opt/pw-browsers").ok()?;
    root.flatten()
        .map(|e| e.path().join("chrome-linux64/chrome"))
        .find(|p| p.exists())
}

/// Early-return from a test when no Chromium is available.
#[macro_export]
macro_rules! require_chrome {
    () => {
        match $crate::chrome_path() {
            Some(p) => p,
            None => {
                eprintln!("skipping: no Chromium found (set STELLAR_TEST_CHROME)");
                return;
            }
        }
    };
}

/// A headless Chromium with remote debugging, killed on drop.
pub struct Browser {
    child: tokio::process::Child,
    pub addr: SocketAddr,
    _profile: tempfile::TempDir,
}

impl Browser {
    /// `port = 0` lets Chromium choose (read back from DevToolsActivePort).
    pub async fn launch(chrome: &PathBuf, port: u16, user_agent: &str) -> Browser {
        let profile = tempfile::tempdir().unwrap();
        let child = tokio::process::Command::new(chrome)
            .args([
                "--headless=new",
                "--no-sandbox",
                "--disable-gpu",
                "--no-first-run",
                "--no-default-browser-check",
                "--disable-extensions",
                "--disable-background-networking",
                "--window-size=800,600",
                &format!("--remote-debugging-port={port}"),
                &format!("--user-data-dir={}", profile.path().display()),
                &format!("--user-agent={user_agent}"),
                "about:blank",
            ])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .expect("launch chromium");

        // Chromium only writes DevToolsActivePort when it picked the port
        // itself (port 0); for a fixed port, poll the HTTP endpoint instead.
        let file = profile.path().join("DevToolsActivePort");
        let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
        let port = loop {
            if port != 0 {
                let addr = SocketAddr::from(([127, 0, 0, 1], port));
                if stellar_core::cdp::http::version(addr, Duration::from_millis(500))
                    .await
                    .is_ok()
                {
                    break port;
                }
            } else if let Ok(text) = std::fs::read_to_string(&file)
                && let Some(p) = text
                    .lines()
                    .next()
                    .and_then(|l| l.trim().parse::<u16>().ok())
            {
                break p;
            }
            assert!(
                tokio::time::Instant::now() < deadline,
                "chromium did not start"
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        };
        Browser {
            child,
            addr: SocketAddr::from(([127, 0, 0, 1], port)),
            _profile: profile,
        }
    }

    pub fn pid(&self) -> Option<u32> {
        self.child.id()
    }

    pub async fn kill(mut self) {
        let _ = self.child.kill().await;
        let _ = self.child.wait().await;
    }

    /// A raw test-side CDP connection (independent of Stellar's).
    pub async fn connect(&self) -> Connection {
        Connection::connect_browser(self.addr, ConnectionOptions::default())
            .await
            .unwrap()
    }
}

/// Serves Steam-like fixture pages on loopback.
pub struct Fixtures {
    pub origin: String,
}

/// The parts of a Steam Community profile that plugins look for: the two
/// columns, and the profile data Steam puts in a script (vanity URLs carry
/// no SteamID in the path).
const PROFILE_PAGE: &str = r#"<style>body{background:#1b2838;color:#c6d4df;font:13px Arial,sans-serif}
.profile_page{display:grid;grid-template-columns:1fr 268px;gap:24px;max-width:960px;margin:0 auto;padding:24px}
.profile_header{grid-column:1/-1;display:flex;gap:16px;align-items:center;padding:16px;background:#171a21}
.avatar{width:80px;height:80px;background:linear-gradient(135deg,#66c0f4,#1a44c2)}
.persona{font-size:24px;color:#fff}.profile_leftcol{background:rgb(0 0 0 / .2);padding:16px;min-height:300px}
.profile_count_link{padding:6px 0;color:#8f98a0}</style>
<script>g_rgProfileData = {"url":"https://steamcommunity.com/id/ada/","steamid":"76561198000000002","personaname":"Ada"};</script>
<div class="profile_page"><div class="profile_header"><div class="avatar"></div><div class="persona">Ada</div></div>
<div class="profile_leftcol"><h2>Recent Activity</h2><p>Counter-Strike 2 · 41.6 hrs on record</p></div>
<div class="profile_rightcol"><div class="profile_count_link">Games 128</div><div class="profile_count_link">Friends 42</div></div></div>"#;

/// The parts of a game's Store page that plugins look for, named as on the
/// real one: the price's currency and the boxes it's bought from.
const STORE_PAGE: &str = r#"<style>body{background:#1b2838;color:#c6d4df;font:13px Arial,sans-serif}
.leftcol{width:616px;margin:24px auto}.game_area_purchase_game{background:linear-gradient(-60deg,#5b6f7f,#32475a);border-radius:4px;padding:16px;margin-bottom:16px}
h2{margin:0;color:#fff;font-weight:400}</style>
<div class="leftcol game_description_column"><div id="game_area_purchase" class="game_area_purchase"><div class="game_area_purchase_game_wrapper">
<div class="game_area_purchase_game"><h2 class="title">Buy Portal 2</h2><div class="discount_final_price">£1.70</div></div></div></div></div>
<meta itemprop="priceCurrency" content="GBP">"#;

impl Fixtures {
    pub async fn start() -> Fixtures {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move {
            while let Ok((mut s, _)) = listener.accept().await {
                tokio::spawn(async move {
                    let mut buf = vec![0u8; 4096];
                    let n = s.read(&mut buf).await.unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let path = req.split_whitespace().nth(1).unwrap_or("/").to_owned();
                    let (title, body) = match path.as_str() {
                        p if p.starts_with("/friends") => {
                            ("Friends List", "<div class=\"friendlist\">Friends</div>")
                        }
                        p if p.starts_with("/bigpicture") => {
                            ("Steam Big Picture Mode", "<div class=\"bp\">BP</div>")
                        }
                        // A Steam Community profile, as served under its real host
                        // name in the path so `url:steamcommunity.com/...` targets match.
                        p if p.starts_with("/steamcommunity.com/") => {
                            ("Steam Community :: Ada", PROFILE_PAGE)
                        }
                        p if p.starts_with("/store.steampowered.com/") => {
                            ("Portal 2 on Steam", STORE_PAGE)
                        }
                        _ => (
                            "Steam",
                            "<div class=\"libraryroot\"><h1>Library</h1><button id=\"install\" onclick=\"this.dataset.clicked='yes'\">Install Game</button></div>",
                        ),
                    };
                    let html = format!(
                        "<!doctype html><html><head><meta charset=\"utf-8\"><title>{title}</title><style>html,body{{margin:0;height:100%;background:rgb(255,255,255)}}h1{{margin:0}}</style></head><body>{body}</body></html>"
                    );
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{html}",
                        html.len()
                    );
                    let _ = s.write_all(resp.as_bytes()).await;
                });
            }
        });
        Fixtures { origin }
    }

    pub fn url(&self, path: &str) -> String {
        format!("{}{path}", self.origin)
    }

    /// Steam profile treating this fixture origin as Steam's loopback host.
    pub fn profile(&self) -> SteamProfile {
        let mut p = SteamProfile::default();
        p.loopback_origins.push(self.origin.clone());
        p.rules.insert(
            0,
            Rule {
                kind: PageKind::Other,
                title: Some(Pattern::Equals("about:blank".into())),
                url: None,
            },
        );
        p
    }
}

/// Open a page and wait until it has loaded.
pub async fn open_page(conn: &Connection, url: &str) -> (TargetId, Session) {
    let created = conn
        .call(&target::CreateTarget {
            url: url.to_owned(),
        })
        .await
        .unwrap();
    let session = conn.attach(&created.target_id).await.unwrap();
    // A new tab starts on about:blank, which is already "complete" with a
    // body; wait for the requested document itself, or a test can act on the
    // blank page just before the real one replaces it.
    wait_until(
        &session,
        &format!(
            "location.href.startsWith({}) && document.readyState === 'complete' && !!document.body",
            serde_json::Value::String(url.to_owned())
        ),
    )
    .await;
    (created.target_id, session)
}

pub async fn wait_ready(session: &Session) {
    wait_until(
        session,
        "document.readyState === 'complete' && !!document.body",
    )
    .await;
}

async fn wait_until(session: &Session, condition: &str) {
    for _ in 0..200 {
        if let Ok(r) = session.call(&runtime::Evaluate::value(condition)).await
            && r.result.value == Some(serde_json::Value::Bool(true))
        {
            return;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("page never became ready");
}

pub async fn eval(session: &Session, expr: &str) -> serde_json::Value {
    session
        .call(&runtime::Evaluate::value(expr))
        .await
        .unwrap()
        .into_value()
        .unwrap()
}

/// Poll a JS expression until it returns `expected`, for up to ~10 s (CI
/// runners under a full parallel test run can take seconds to attach).
pub async fn eventually(session: &Session, expr: &str, expected: serde_json::Value) {
    let mut last = serde_json::Value::Null;
    for _ in 0..400 {
        if let Ok(r) = session.call(&runtime::Evaluate::value(expr)).await {
            last = r.into_value().unwrap_or_default();
            if last == expected {
                return;
            }
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("`{expr}` was {last}, expected {expected}");
}

/// Screenshot the page and return the RGB of pixel (x, y).
pub async fn pixel(session: &Session, x: u32, y: u32, save_as: Option<&str>) -> [u8; 3] {
    use base64::Engine;
    let shot = session
        .call(&page::CaptureScreenshot {
            format: Some("png".into()),
        })
        .await
        .unwrap();
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(shot.data)
        .unwrap();
    if let Some(name) = save_as {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../artifacts/screenshots");
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(dir.join(name), &bytes);
    }
    let decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    let mut reader = decoder.read_info().unwrap();
    let mut buf = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut buf).unwrap();
    let channels = info.color_type.samples();
    let i = ((y * info.width + x) as usize) * channels;
    [buf[i], buf[i + 1], buf[i + 2]]
}

/// A TCP port that was free a moment ago.
pub fn free_port() -> u16 {
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    l.local_addr().unwrap().port()
}
