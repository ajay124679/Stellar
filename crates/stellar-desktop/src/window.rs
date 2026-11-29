//! The native window (Windows): a WebView2 view of the control panel.
//!
//! The panel is the same one `stellar run --panel` serves to a browser, so
//! the app and the browser always look and behave the same.

use std::cell::RefCell;
use std::process::Child;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use stellar_loader::Paths;
use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::platform::windows::IconExtWindows;
use tao::window::{Icon, Theme, WindowBuilder};
use wry::{NewWindowResponse, WebContext, WebViewBuilder};

use crate::engine::{self, DaemonInfo, StartError};

#[derive(Debug)]
enum UserEvent {
    /// The panel is being served at this daemon.
    Ready(DaemonInfo),
    /// The engine couldn't start; the message is shown in the window.
    Failed(String),
    /// The engine we own stopped while the window was open.
    EngineStopped(String),
    /// Smoke test: poll whether the panel finished booting.
    Probe,
    /// Smoke test: the page's answer.
    Ipc(String),
}

const BG: (u8, u8, u8, u8) = (4, 6, 13, 255);

pub fn run() -> i32 {
    let smoke = std::env::args().any(|a| a == "--smoke-test");
    let paths = Paths::from_env();

    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();

    let window = match WindowBuilder::new()
        .with_title("Stellar")
        .with_inner_size(LogicalSize::new(1280.0, 820.0))
        .with_min_inner_size(LogicalSize::new(420.0, 560.0))
        .with_window_icon(Icon::from_resource(1, None).ok())
        .with_theme(Some(Theme::Dark))
        .with_visible(false)
        .build(&event_loop)
    {
        Ok(w) => w,
        Err(e) => return browser_instead(&format!("could not open a window: {e}")),
    };

    // WebView2's cache and settings live with Stellar's own data, not next
    // to the program.
    let data_dir = std::env::var_os("LOCALAPPDATA")
        .map(|d| std::path::PathBuf::from(d).join("Stellar").join("WebView2"));
    let mut context = WebContext::new(data_dir);

    // Where the window may navigate: nowhere until the panel is ready, then
    // only the panel's own origin. Anything else opens in the browser.
    let origin: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
    let nav_origin = origin.clone();
    let ipc_proxy = proxy.clone();

    let mut builder = WebViewBuilder::new_with_web_context(&mut context)
        .with_html(page("Starting Stellar…", "", false))
        .with_background_color(BG)
        .with_devtools(cfg!(debug_assertions))
        .with_navigation_handler(move |url| {
            let allowed = match nav_origin.borrow().as_deref() {
                Some(o) => url.starts_with(o),
                // The built-in loading and error pages.
                None => url.starts_with("about:") || url.starts_with("data:"),
            };
            if !allowed {
                open_external(&url);
            }
            allowed
        })
        .with_new_window_req_handler(|url, _| {
            open_external(&url);
            NewWindowResponse::Deny
        });
    if smoke {
        builder = builder.with_ipc_handler(move |req| {
            let _ = ipc_proxy.send_event(UserEvent::Ipc(req.body().clone()));
        });
    }
    let webview = match builder.build(&window) {
        Ok(v) => v,
        // Most likely the WebView2 runtime is missing (it ships with Windows
        // 10 and 11, but can be removed). The browser still works.
        Err(e) => return browser_instead(&format!("WebView2 is unavailable: {e}")),
    };
    window.set_visible(true);

    // Attach to a Stellar that's already running (another window, or a
    // terminal), or start our own engine.
    let owned: Arc<Mutex<Option<Child>>> = Arc::new(Mutex::new(None));
    let mut lifeline = None;
    if let Some(info) = engine::find_running(&paths) {
        let _ = proxy.send_event(if info.panel {
            UserEvent::Ready(info)
        } else {
            UserEvent::Failed(
                "Stellar is already running in a terminal, without the control panel. \
                 Stop it there with Ctrl+C, then open Stellar again."
                    .into(),
            )
        });
    } else {
        match engine::spawn(&engine::stellar_exe(), &paths) {
            Ok(e) => {
                lifeline = e.lifeline;
                if let Ok(mut slot) = owned.lock() {
                    *slot = Some(e.child);
                }
                watch_engine(owned.clone(), paths.clone(), proxy.clone());
            }
            Err(e) => {
                let _ = proxy.send_event(UserEvent::Failed(format!(
                    "Couldn't start the Stellar engine ({}): {e}. Reinstalling Stellar should fix this.",
                    engine::stellar_exe().display()
                )));
            }
        }
    }

    let started = Instant::now();
    let mut closing = false;
    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::UserEvent(UserEvent::Ready(info)) => {
                *origin.borrow_mut() = Some(info.origin());
                let _ = webview.load_url(&info.panel_url());
                if smoke {
                    probe_until_ready(proxy.clone());
                }
            }
            Event::UserEvent(UserEvent::Failed(msg)) => {
                *origin.borrow_mut() = None;
                let _ = webview.load_html(&page("Stellar couldn't start", &msg, true));
                if smoke {
                    eprintln!("smoke test: {msg}");
                    *control_flow = ControlFlow::ExitWithCode(2);
                }
            }
            Event::UserEvent(UserEvent::EngineStopped(msg)) if !closing => {
                *origin.borrow_mut() = None;
                let _ = webview.load_html(&page("Stellar stopped", &msg, true));
                if smoke {
                    *control_flow = ControlFlow::ExitWithCode(3);
                }
            }
            Event::UserEvent(UserEvent::Probe) => {
                if started.elapsed() > Duration::from_secs(90) {
                    eprintln!("smoke test: the panel didn't finish loading");
                    *control_flow = ControlFlow::ExitWithCode(4);
                } else {
                    let _ = webview.evaluate_script(
                        "window.ipc.postMessage(String(!!(document.getElementById('boot') && document.getElementById('boot').hidden && document.querySelector('.view h1'))))",
                    );
                }
            }
            Event::UserEvent(UserEvent::Ipc(answer)) if answer == "true" => {
                // The panel booted in the window: stop the engine cleanly and pass.
                closing = true;
                stop_engine(&owned, lifeline.take());
                *control_flow = ControlFlow::ExitWithCode(0);
            }
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                // Hide first so closing feels instant, then let the engine
                // remove what it injected before we exit.
                closing = true;
                window.set_visible(false);
                stop_engine(&owned, lifeline.take());
                *control_flow = ControlFlow::Exit;
            }
            _ => {}
        }
    })
}

/// Wait for our engine's panel, then keep watching it until it exits.
fn watch_engine(owned: Arc<Mutex<Option<Child>>>, paths: Paths, proxy: EventLoopProxy<UserEvent>) {
    std::thread::spawn(move || {
        let Some(pid) = owned.lock().ok().and_then(|s| s.as_ref().map(Child::id)) else {
            return;
        };
        // Lock only for each quick check, so closing the window during
        // startup never waits on this thread.
        let exited = || match owned.lock().ok()?.as_mut().map(Child::try_wait) {
            Some(Ok(Some(status))) => Some(status.code()),
            Some(Ok(None)) => None,
            // Taken by stop_engine: treat as stopped.
            _ => Some(None),
        };
        let ready = engine::wait_ready(pid, exited, &paths, Duration::from_secs(30));
        match ready {
            Ok(info) => {
                let _ = proxy.send_event(UserEvent::Ready(info));
            }
            Err(e) => {
                let why = match e {
                    StartError::TimedOut => {
                        "The engine didn't come up within 30 seconds.".to_owned()
                    }
                    StartError::Exited(code) => format!(
                        "The engine stopped{}.",
                        code.map(|c| format!(" (exit code {c})"))
                            .unwrap_or_default()
                    ),
                };
                let _ = proxy.send_event(UserEvent::Failed(format!(
                    "{why}\n\n{}\n\nFull log: {}",
                    engine::log_tail(&paths, 6),
                    engine::log_file(&paths).display()
                )));
                return;
            }
        }
        loop {
            std::thread::sleep(Duration::from_millis(500));
            let exited = match owned.lock() {
                Ok(mut slot) => match slot.as_mut().map(Child::try_wait) {
                    Some(Ok(Some(status))) => Some(status.code()),
                    Some(Ok(None)) => None,
                    // Taken by stop_engine, or unreadable: nothing left to watch.
                    _ => return,
                },
                Err(_) => return,
            };
            if let Some(code) = exited {
                let _ = proxy.send_event(UserEvent::EngineStopped(format!(
                    "The Stellar engine stopped unexpectedly{}. Close this window and open Stellar again.\n\n{}\n\nFull log: {}",
                    code.map(|c| format!(" (exit code {c})")).unwrap_or_default(),
                    engine::log_tail(&paths, 6),
                    engine::log_file(&paths).display()
                )));
                return;
            }
        }
    });
}

/// Ask our engine to stop (closing its stdin), give it time to clean Steam
/// up, and only then force it.
fn stop_engine(owned: &Arc<Mutex<Option<Child>>>, lifeline: Option<std::process::ChildStdin>) {
    drop(lifeline);
    let Some(mut child) = owned.lock().ok().and_then(|mut slot| slot.take()) else {
        return;
    };
    let deadline = Instant::now() + Duration::from_secs(8);
    while Instant::now() < deadline {
        if let Ok(Some(_)) = child.try_wait() {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let _ = child.kill();
    let _ = child.wait();
}

fn probe_until_ready(proxy: EventLoopProxy<UserEvent>) {
    std::thread::spawn(move || {
        while proxy.send_event(UserEvent::Probe).is_ok() {
            std::thread::sleep(Duration::from_millis(500));
        }
    });
}

/// Open http(s) links in the user's browser; ignore anything else.
fn open_external(url: &str) {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return;
    }
    use std::os::windows::process::CommandExt;
    let _ = std::process::Command::new("rundll32")
        .args(["url.dll,FileProtocolHandler", url])
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .spawn();
}

/// No window possible: run the panel in the browser instead, so Stellar
/// still works.
fn browser_instead(why: &str) -> i32 {
    eprintln!("{why}; opening the control panel in your browser instead");
    match std::process::Command::new(engine::stellar_exe())
        .args(["run", "--panel", "--open"])
        .status()
    {
        Ok(s) => s.code().unwrap_or(1),
        Err(_) => 1,
    }
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// The loading and error screens, in the panel's colours.
fn page(title: &str, detail: &str, error: bool) -> String {
    let accent = if error { "#ef8f9f" } else { "#9fd8ff" };
    let detail = if detail.is_empty() {
        String::new()
    } else {
        format!("<pre>{}</pre>", escape(detail))
    };
    format!(
        r#"<!doctype html><html><head><meta charset="utf-8"><style>
html,body{{margin:0;height:100%;background:#04060d;color:#eef3fb;font:15px/1.5 "Segoe UI Variable Text","Segoe UI",system-ui,sans-serif}}
main{{height:100%;display:grid;place-content:center;padding:32px;box-sizing:border-box;max-width:760px;margin:0 auto}}
.dot{{width:9px;height:9px;border-radius:50%;background:{accent};box-shadow:0 0 14px {accent};margin-bottom:18px;{anim}}}
h1{{margin:0 0 12px;font-weight:600;font-size:26px;letter-spacing:-.01em}}
pre{{margin:0;white-space:pre-wrap;color:#a3adc2;font:13px/1.55 "Cascadia Mono",Consolas,monospace}}
@keyframes pulse{{50%{{opacity:.35}}}}
@media (prefers-reduced-motion:reduce){{.dot{{animation:none}}}}
</style></head><body><main><div class="dot"></div><h1>{title}</h1>{detail}</main></body></html>"#,
        accent = accent,
        anim = if error {
            ""
        } else {
            "animation:pulse 1.4s ease-in-out infinite"
        },
        title = escape(title),
        detail = detail,
    )
}
