//! The native window (Windows): a WebView2 view of the control panel.
//!
//! The panel is the same one `stellar run --panel` serves to a browser, so
//! the app and the browser always look and behave the same.
//!
//! The window has no system frame. The panel's own top bar is the title bar:
//! it sends window commands (`win:drag`, `win:minimize`, `win:maximize`,
//! `win:close`, `win:focus`, `win:resize:*`) over WebView2's message channel, and the app
//! pushes the window's state back with `window.__stellarShellState(…)`.

use std::cell::RefCell;
use std::process::Child;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use stellar_loader::Paths;
use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::platform::windows::{IconExtWindows, WindowBuilderExtWindows};
use tao::window::{Icon, ResizeDirection, Theme, Window, WindowBuilder};
use wry::{NewWindowResponse, PageLoadEvent, WebContext, WebView, WebViewBuilder};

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
    /// A message from the page: a window command, or a smoke-test answer.
    Message(String),
    /// A page finished loading; it needs the window's current state.
    PageLoaded,
}

/// Tells the page this is the desktop app, before any of its scripts run.
const SHELL_SCRIPT: &str = "window.__stellarShell = 'desktop';";

const BG: (u8, u8, u8, u8) = (4, 6, 13, 255);

pub fn run() -> i32 {
    let smoke = std::env::args().any(|a| a == "--smoke-test");
    let paths = Paths::from_env();
    let view = engine::wanted_view(std::env::args());

    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();

    let window = match WindowBuilder::new()
        .with_title("Stellar")
        .with_inner_size(LogicalSize::new(1280.0, 820.0))
        .with_min_inner_size(LogicalSize::new(420.0, 560.0))
        .with_window_icon(Icon::from_resource(1, None).ok())
        .with_theme(Some(Theme::Dark))
        // No system title bar: the panel draws its own. The undecorated
        // shadow keeps Windows' drop shadow and resizable edges.
        .with_decorations(false)
        .with_undecorated_shadow(true)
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
    let load_proxy = proxy.clone();

    let builder = WebViewBuilder::new_with_web_context(&mut context)
        .with_initialization_script(SHELL_SCRIPT)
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
        })
        .with_ipc_handler(move |req| {
            let _ = ipc_proxy.send_event(UserEvent::Message(req.body().clone()));
        })
        .with_on_page_load_handler(move |event, _| {
            if let PageLoadEvent::Finished = event {
                let _ = load_proxy.send_event(UserEvent::PageLoaded);
            }
        });
    let webview = match builder.build(&window) {
        Ok(v) => v,
        // Most likely the WebView2 runtime is missing (it ships with Windows
        // 10 and 11, but can be removed). The browser still works.
        Err(e) => return browser_instead(&format!("WebView2 is unavailable: {e}")),
    };
    window.set_visible(true);
    if view.is_some() {
        // Asked for from inside Steam, so Steam is in front.
        window.set_focus();
    }

    // Attach to a Stellar that's already running (another window, or a
    // terminal), or start our own engine.
    // The engine outlives the window: closing it leaves themes on. We only
    // keep the child to notice if it stops while the window is open.
    let owned: Arc<Mutex<Option<Child>>> = Arc::new(Mutex::new(None));
    let mut daemon: Option<DaemonInfo> = None;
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
            Ok(child) => {
                if let Ok(mut slot) = owned.lock() {
                    *slot = Some(child);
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
    let mut focused = true;
    let mut maximized = window.is_maximized();
    // Set once the window is on its way out: when to stop waiting for the
    // page to save what was typed last.
    let mut leave_by: Option<Instant> = None;
    event_loop.run(move |event, _, control_flow| {
        *control_flow = match leave_by {
            Some(t) if Instant::now() >= t => ControlFlow::Exit,
            Some(t) => ControlFlow::WaitUntil(t),
            None => ControlFlow::Wait,
        };
        match event {
            Event::UserEvent(UserEvent::Ready(info)) => {
                *origin.borrow_mut() = Some(info.origin());
                let _ = webview.load_url(&info.panel_url(view.as_deref()));
                daemon = Some(info);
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
                    // Booted, showing a view, and drawing its own title bar.
                    let _ = webview.evaluate_script(
                        "window.ipc.postMessage('smoke:' + !!(document.getElementById('boot') && document.getElementById('boot').hidden && document.querySelector('.view h1') && document.documentElement.dataset.shell === 'desktop' && getComputedStyle(document.querySelector('.window-controls')).display !== 'none'))",
                    );
                }
            }
            Event::UserEvent(UserEvent::Message(msg)) => match msg.as_str() {
                "smoke:true" if smoke => {
                    // The panel booted in the window: stop the engine cleanly and pass.
                    closing = true;
                    window.set_visible(false);
                    let code = if stop_engine(&owned, daemon.as_ref()) { 0 } else { 5 };
                    *control_flow = ControlFlow::ExitWithCode(code);
                }
                // The close button, or the panel after "Quit Stellar" (which
                // has already asked the engine to stop).
                "win:close" => {
                    closing = true;
                    window.set_visible(false);
                    *control_flow = ControlFlow::Exit;
                }
                "win:hello" => push_state(&webview, maximized, focused),
                other => window_command(&window, other),
            },
            Event::UserEvent(UserEvent::PageLoaded) => push_state(&webview, maximized, focused),
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                // Alt+F4 or the taskbar's Close: the window goes, Stellar
                // keeps running.
                closing = true;
                window.set_visible(false);
                let by = *leave_by.get_or_insert(Instant::now() + Duration::from_millis(1500));
                *control_flow = ControlFlow::WaitUntil(by);
                let _ = webview.evaluate_script(
                    "window.__stellarClose ? window.__stellarClose() : window.ipc.postMessage('win:close')",
                );
            }
            Event::WindowEvent {
                event: WindowEvent::Focused(now),
                ..
            } => {
                focused = now;
                push_state(&webview, maximized, focused);
            }
            Event::WindowEvent {
                event: WindowEvent::Resized(_),
                ..
            } => {
                let now = window.is_maximized();
                if now != maximized {
                    maximized = now;
                    push_state(&webview, maximized, focused);
                }
            }
            _ => {}
        }
    })
}

/// Run a window command from the page's title bar.
fn window_command(window: &Window, cmd: &str) {
    match cmd {
        "win:drag" => {
            // Hands the drag to Windows, so snapping and Aero Shake work.
            let _ = window.drag_window();
        }
        // The button in Steam asked for this window.
        "win:focus" => {
            window.set_minimized(false);
            window.set_focus();
        }
        "win:minimize" => window.set_minimized(true),
        "win:maximize" => window.set_maximized(!window.is_maximized()),
        "win:resize:n" => drop(window.drag_resize_window(ResizeDirection::North)),
        "win:resize:nw" => drop(window.drag_resize_window(ResizeDirection::NorthWest)),
        "win:resize:ne" => drop(window.drag_resize_window(ResizeDirection::NorthEast)),
        _ => {}
    }
}

/// Tell the page whether the window is maximized and focused, so the title
/// bar can swap the maximize/restore icon and dim when inactive.
fn push_state(webview: &WebView, maximized: bool, focused: bool) {
    let _ = webview.evaluate_script(&format!(
        "window.__stellarShellState && window.__stellarShellState({{ maximized: {maximized}, focused: {focused} }})"
    ));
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
            if code_is_clean_stop(exited) {
                let _ = proxy.send_event(UserEvent::EngineStopped(
                    "Stellar was stopped (with \"Quit Stellar\" or `stellar stop`), and Steam is back to how it was.\n\nOpen Stellar again to turn your themes and plugins back on.".into(),
                ));
                return;
            }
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

/// Smoke test only: ask our engine to stop, give it time to clean Steam up,
/// and only then force it. True if it stopped by itself.
fn stop_engine(owned: &Arc<Mutex<Option<Child>>>, daemon: Option<&DaemonInfo>) -> bool {
    let asked = daemon.is_some_and(engine::quit);
    let Some(mut child) = owned.lock().ok().and_then(|mut slot| slot.take()) else {
        return asked;
    };
    let deadline = Instant::now() + Duration::from_secs(8);
    while asked && Instant::now() < deadline {
        if let Ok(Some(_)) = child.try_wait() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let _ = child.kill();
    let _ = child.wait();
    false
}

/// The engine exited with 0: someone asked it to stop.
fn code_is_clean_stop(exited: Option<Option<i32>>) -> bool {
    exited == Some(Some(0))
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

/// The loading and error screens, in the panel's colours, with the same
/// title bar as the panel so the window can always be moved and closed.
fn page(title: &str, detail: &str, error: bool) -> String {
    let detail = if detail.is_empty() {
        String::new()
    } else {
        format!("<pre>{}</pre>", escape(detail))
    };
    PAGE.replace("{accent}", if error { "#ef8f9f" } else { "#9fd8ff" })
        .replace("{dot}", if error { "dot" } else { "dot pulse" })
        .replace("{title}", &escape(title))
        .replace("{detail}", &detail)
}

const PAGE: &str = r#"<!doctype html><html><head><meta charset="utf-8"><style>
html,body{margin:0;height:100%;background:#04060d;color:#eef3fb;font:15px/1.5 "Segoe UI Variable Text","Segoe UI",system-ui,sans-serif;overflow:hidden}
header{position:fixed;inset:0 0 auto 0;height:56px;display:flex;align-items:center;justify-content:space-between;padding-left:24px;border-bottom:1px solid rgb(205 238 255/.07);user-select:none}
header span{font:500 11px/1 "Cascadia Mono",Consolas,monospace;letter-spacing:.14em;text-transform:uppercase;color:#7a859e}
nav{display:flex;height:100%}
button{display:grid;place-items:center;width:46px;height:100%;border:0;padding:0;background:transparent;color:#a3adc2;transition:background-color .16s,color .16s}
button svg{width:10px;height:10px;overflow:visible}
button:hover{background:rgb(159 216 255/.08);color:#cdeeff}
button.close:hover{background:rgb(239 143 159/.2);color:#ffe3e8}
main{height:100%;display:grid;place-content:center;padding:88px 32px 32px;box-sizing:border-box;max-width:760px;margin:0 auto}
.dot{width:9px;height:9px;border-radius:50%;background:{accent};box-shadow:0 0 14px {accent};margin-bottom:18px}
.pulse{animation:pulse 1.4s ease-in-out infinite}
h1{margin:0 0 12px;font-weight:600;font-size:26px;letter-spacing:-.01em}
pre{margin:0;white-space:pre-wrap;color:#a3adc2;font:13px/1.55 "Cascadia Mono",Consolas,monospace;max-height:50vh;overflow:auto;user-select:text}
@keyframes pulse{50%{opacity:.35}}
@media (prefers-reduced-motion:reduce){.pulse{animation:none}button{transition:none}}
</style></head><body>
<header id="bar"><span>Stellar</span><nav>
<button data-win="minimize" aria-label="Minimize" title="Minimize"><svg viewBox="0 0 10 10" fill="none" stroke="currentColor" stroke-linecap="round"><path d="M0.5 5h9"/></svg></button>
<button data-win="maximize" aria-label="Maximize" title="Maximize"><svg viewBox="0 0 10 10" fill="none" stroke="currentColor"><rect x="0.5" y="0.5" width="9" height="9" rx="1.5"/></svg></button>
<button data-win="close" class="close" aria-label="Close" title="Close"><svg viewBox="0 0 10 10" fill="none" stroke="currentColor" stroke-linecap="round"><path d="M1 1l8 8M9 1L1 9"/></svg></button>
</nav></header>
<main><div class="{dot}"></div><h1>{title}</h1>{detail}</main>
<script>
const send = (m) => window.ipc && window.ipc.postMessage(m);
for (const b of document.querySelectorAll('[data-win]')) b.onclick = () => send('win:' + b.dataset.win);
document.getElementById('bar').addEventListener('mousedown', (e) => {
  if (e.button !== 0 || e.target.closest('button')) return;
  send(e.detail === 2 ? 'win:maximize' : 'win:drag');
});
</script></body></html>"#;
