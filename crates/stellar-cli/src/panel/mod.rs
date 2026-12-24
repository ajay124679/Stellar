//! The local API and (optionally) the control panel.
//!
//! A deliberately small HTTP/1.1 server: loopback only, `Connection: close`,
//! bounded request sizes. Security model:
//!
//! * binds `127.0.0.1` only;
//! * every API call needs the per-run token (query for GET/SSE, header for
//!   POST); comparisons are constant-time;
//! * the `Host` header must be `127.0.0.1:<port>` or `localhost:<port>`, which
//!   defeats DNS-rebinding attacks from web pages;
//! * state-changing requests must be POST with the token in a custom header
//!   and a same-origin `Origin` (if sent), so a web page cannot forge them;
//! * the panel is served with a strict CSP (no inline script, no remote
//!   origins).

mod assets;
mod window;

pub use window::Window;

use std::hash::{BuildHasher, Hasher};
use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde_json::{Value, json};
use stellar_loader::{MAX_QUICK_CSS, Paths, QuickArea};
use stellar_runtime::{Host, Setting};

use crate::update::Updater;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Notify;
use tokio::task::JoinHandle;

const MAX_HEAD: usize = 16 * 1024;

#[derive(Debug)]
pub struct Server {
    pub addr: SocketAddr,
    pub token: String,
    /// Signalled by `POST /api/quit` (the panel's "Quit Stellar", or
    /// `stellar stop`): `stellar run` then cleans Steam up and exits.
    pub quit: Arc<Notify>,
    task: JoinHandle<()>,
}

impl Server {
    pub fn stop(&self) {
        self.task.abort();
    }
}

fn random_token() -> String {
    let mut a = std::collections::hash_map::RandomState::new().build_hasher();
    a.write_u128(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0),
    );
    let mut b = std::collections::hash_map::RandomState::new().build_hasher();
    b.write_u64(a.finish() ^ u64::from(std::process::id()));
    format!("{:016x}{:016x}", a.finish(), b.finish())
}

pub async fn serve(
    host: Host,
    updater: Updater,
    panel: bool,
    port: Option<u16>,
    paths: Paths,
    profile: String,
    window: Arc<Window>,
) -> Result<Server, String> {
    let listener = TcpListener::bind(("127.0.0.1", port.unwrap_or(0)))
        .await
        .map_err(|e| format!("cannot listen on 127.0.0.1:{}: {e}", port.unwrap_or(0)))?;
    let addr = listener.local_addr().map_err(|e| e.to_string())?;
    let token = random_token();
    let quit = Arc::new(Notify::new());
    if panel {
        window.served_at(crate::daemon::panel_url(addr, &token));
    }
    let ctx = Ctx {
        quit: quit.clone(),
        host,
        updater,
        token: token.clone(),
        addr,
        panel,
        home: paths.home.display().to_string(),
        paths,
        profile,
        window,
    };
    let task = tokio::spawn(async move {
        loop {
            let Ok((stream, _)) = listener.accept().await else {
                continue;
            };
            let ctx = ctx.clone();
            tokio::spawn(async move {
                if let Err(e) = handle(stream, ctx).await {
                    tracing::debug!(%e, "panel connection ended");
                }
            });
        }
    });
    Ok(Server {
        addr,
        token,
        quit,
        task,
    })
}

#[derive(Clone)]
struct Ctx {
    quit: Arc<Notify>,
    paths: Paths,
    host: Host,
    updater: Updater,
    token: String,
    addr: SocketAddr,
    panel: bool,
    home: String,
    profile: String,
    window: Arc<Window>,
}

struct Request {
    method: String,
    path: String,
    query: Vec<(String, String)>,
    headers: Vec<(String, String)>,
    /// What arrived of the body along with the head.
    body: Vec<u8>,
}

impl Request {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
    fn query(&self, name: &str) -> Option<&str> {
        self.query
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }
}

fn eq_ct(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0u8, |acc, (x, y)| acc | (x ^ y))
            == 0
}

fn pct_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => {
                match u8::from_str_radix(
                    std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("zz"),
                    16,
                ) {
                    Ok(b) => {
                        out.push(b);
                        i += 3;
                        continue;
                    }
                    Err(_) => out.push(b'%'),
                }
            }
            b'+' => out.push(b' '),
            b => out.push(b),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

async fn read_request(stream: &mut TcpStream) -> Option<Request> {
    let mut buf = Vec::with_capacity(2048);
    let mut chunk = [0u8; 2048];
    loop {
        let n = tokio::time::timeout(Duration::from_secs(5), stream.read(&mut chunk))
            .await
            .ok()?
            .ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&chunk[..n]);
        if buf.windows(4).any(|w| w == b"\r\n\r\n") {
            break;
        }
        if buf.len() > MAX_HEAD {
            return None;
        }
    }
    let end = buf.windows(4).position(|w| w == b"\r\n\r\n")?;
    let body = buf.split_off(end + 4);
    let head = std::str::from_utf8(&buf[..end]).ok()?;
    let mut lines = head.split("\r\n");
    let mut first = lines.next()?.split(' ');
    let method = first.next()?.to_owned();
    let target = first.next()?;
    let (path, qs) = target.split_once('?').unwrap_or((target, ""));
    let query = qs
        .split('&')
        .filter(|p| !p.is_empty())
        .map(|p| {
            let (k, v) = p.split_once('=').unwrap_or((p, ""));
            (pct_decode(k), pct_decode(v))
        })
        .collect();
    let headers = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned()))
        .collect();
    Some(Request {
        method,
        path: pct_decode(path),
        query,
        headers,
        body,
    })
}

/// The rest of the request's body, as text. Only for calls that take one,
/// after the token check; everywhere else a body is ignored.
async fn read_text(
    stream: &mut TcpStream,
    req: &mut Request,
    max: usize,
) -> Result<String, String> {
    let len: usize = req
        .header("content-length")
        .and_then(|v| v.parse().ok())
        .ok_or("the request has no length")?;
    if len > max {
        return Err(format!("that's too big ({} KB at most)", max / 1024));
    }
    let mut body = std::mem::take(&mut req.body);
    let had = body.len().min(len);
    body.resize(len, 0);
    tokio::time::timeout(Duration::from_secs(10), stream.read_exact(&mut body[had..]))
        .await
        .map_err(|_| "the request didn't arrive in time".to_owned())?
        .map_err(|e| e.to_string())?;
    String::from_utf8(body).map_err(|_| "that isn't text".into())
}

async fn respond(
    stream: &mut TcpStream,
    status: u16,
    ctype: &str,
    body: &[u8],
    extra: &[(&str, &str)],
) -> std::io::Result<()> {
    let reason = match status {
        200 => "OK",
        204 => "No Content",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        409 => "Conflict",
        _ => "Error",
    };
    let mut head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nCross-Origin-Resource-Policy: same-origin\r\n",
        body.len()
    );
    for (k, v) in extra {
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes()).await?;
    stream.write_all(body).await?;
    stream.flush().await
}

async fn json_reply(stream: &mut TcpStream, status: u16, v: &Value) -> std::io::Result<()> {
    respond(
        stream,
        status,
        "application/json",
        v.to_string().as_bytes(),
        &[("Cache-Control", "no-store")],
    )
    .await
}

fn snapshot(ctx: &Ctx) -> Value {
    json!({
        "version": env!("CARGO_PKG_VERSION"),
        "home": ctx.home,
        "profile": ctx.profile,
        "status": ctx.host.supervisor().status(),
        "host": ctx.host.state(),
    })
}

async fn handle(mut stream: TcpStream, ctx: Ctx) -> std::io::Result<()> {
    let Some(mut req) = read_request(&mut stream).await else {
        return respond(&mut stream, 400, "text/plain", b"bad request", &[]).await;
    };

    // DNS-rebinding defence: only our own loopback authority is acceptable.
    let port = ctx.addr.port();
    let host_ok = req
        .header("host")
        .is_some_and(|h| h == format!("127.0.0.1:{port}") || h == format!("localhost:{port}"));
    if !host_ok {
        return respond(&mut stream, 403, "text/plain", b"forbidden host", &[]).await;
    }

    if !req.path.starts_with("/api/") {
        if !ctx.panel || req.method != "GET" {
            return respond(&mut stream, 404, "text/plain", b"not found", &[]).await;
        }
        let path = if req.path == "/" {
            "/index.html"
        } else {
            req.path.as_str()
        };
        return match assets::get(path) {
            Some((ctype, body)) => {
                let csp = "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' data:; font-src 'self'; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'";
                let cache = if path == "/index.html" {
                    "no-cache"
                } else {
                    "max-age=3600"
                };
                respond(
                    &mut stream,
                    200,
                    ctype,
                    body,
                    &[("Content-Security-Policy", csp), ("Cache-Control", cache)],
                )
                .await
            }
            None => respond(&mut stream, 404, "text/plain", b"not found", &[]).await,
        };
    }

    // ── API ──
    let is_post = req.method == "POST";
    let token = if is_post {
        req.header("x-stellar-token")
    } else {
        req.header("x-stellar-token").or_else(|| req.query("token"))
    };
    if !token.is_some_and(|t| eq_ct(t, &ctx.token)) {
        return json_reply(
            &mut stream,
            401,
            &json!({"error": "missing or wrong token"}),
        )
        .await;
    }
    if is_post
        && let Some(origin) = req.header("origin")
        && origin != format!("http://127.0.0.1:{port}")
        && origin != format!("http://localhost:{port}")
    {
        return json_reply(
            &mut stream,
            403,
            &json!({"error": "cross-origin request refused"}),
        )
        .await;
    }

    let path = req.path.clone();
    let parts: Vec<&str> = path.trim_start_matches("/api/").split('/').collect();
    match (req.method.as_str(), parts.as_slice()) {
        ("GET", ["ping"]) => json_reply(&mut stream, 200, &json!({"ok": true})).await,
        ("GET", ["state"]) => json_reply(&mut stream, 200, &snapshot(&ctx)).await,
        ("GET", ["events"]) => {
            let app = req.query("shell") == Some("desktop");
            stream_events(stream, ctx, app).await
        }
        ("POST", ["reload"]) => {
            ctx.host.reload();
            json_reply(&mut stream, 200, &json!({"ok": true})).await
        }
        ("POST", ["packages", id, action @ ("enable" | "disable")]) => {
            let r = ctx.host.set_enabled(id, *action == "enable").await;
            result_reply(&mut stream, r).await
        }
        ("POST", ["packages", id, action @ ("grant" | "revoke"), perm]) => {
            let Ok(p) = perm.parse::<stellar_manifest::Permission>() else {
                return json_reply(
                    &mut stream,
                    400,
                    &json!({"error": format!("unknown permission {perm}")}),
                )
                .await;
            };
            let r = ctx.host.grant(id, p, *action == "grant").await;
            result_reply(&mut stream, r).await
        }
        // Remove a package: its folder moves to backups/, nothing is deleted.
        ("POST", ["packages", id, "remove"]) => match ctx.host.remove(id).await {
            Ok((id, kept)) => {
                crate::plugins::forget(&ctx.paths, &id);
                json_reply(
                    &mut stream,
                    200,
                    &json!({ "ok": true, "id": id, "kept": kept }),
                )
                .await
            }
            Err(e) => json_reply(&mut stream, 409, &json!({ "error": e })).await,
        },
        // A Millennium theme's options: set one (`?name=&value=`), reset one
        // (`?name=`), or reset all (no name). The host checks each value
        // against what the theme offers.
        ("POST", ["packages", id, "options", action @ ("set" | "reset")]) => {
            let name = req.query("name").unwrap_or("").to_owned();
            let value = (*action == "set").then(|| req.query("value").unwrap_or("").to_owned());
            if *action == "set" && name.is_empty() {
                return json_reply(&mut stream, 400, &json!({"error": "which option?"})).await;
            }
            let r = ctx.host.set_option(id, &name, value.as_deref()).await;
            result_reply(&mut stream, r).await
        }
        // The user's Quick CSS: `steam` (its own windows) or `web` (Store and
        // Community). The body of a POST is the whole new text.
        ("GET", ["quick", area]) => {
            let Ok(a) = area.parse::<QuickArea>() else {
                return json_reply(&mut stream, 404, &json!({ "error": "no such file" })).await;
            };
            let r = ctx.host.quick_css(a).await;
            let rev = ctx.host.state().quick.rev;
            // A file that can't be read is an answer about it, not a failure.
            let v = match r {
                Ok(css) => json!({ "css": css, "rev": rev }),
                Err(e) => json!({ "error": e, "rev": rev }),
            };
            json_reply(&mut stream, 200, &v).await
        }
        ("POST", ["quick", area]) => {
            let r = match area.parse::<QuickArea>() {
                Ok(a) => match read_text(&mut stream, &mut req, MAX_QUICK_CSS).await {
                    Ok(css) => ctx.host.set_quick_css(a, css).await,
                    Err(e) => Err(e),
                },
                Err(e) => Err(e),
            };
            match r {
                Ok(rev) => json_reply(&mut stream, 200, &json!({ "ok": true, "rev": rev })).await,
                Err(e) => json_reply(&mut stream, 409, &json!({ "error": e })).await,
            }
        }
        (
            "POST",
            [
                "settings",
                which @ ("quick-css" | "steam-button"),
                state @ ("on" | "off"),
            ],
        ) => {
            let setting = if *which == "quick-css" {
                Setting::QuickCss
            } else {
                Setting::SteamButton
            };
            let r = ctx.host.set_setting(setting, *state == "on").await;
            result_reply(&mut stream, r).await
        }
        ("GET", ["update"]) => json_reply(&mut stream, 200, &json!(ctx.updater.view())).await,
        ("POST", ["update", "check"]) => {
            let v = ctx.updater.check(true).await;
            json_reply(&mut stream, 200, &json!(v)).await
        }
        ("POST", ["update", "dismiss"]) => {
            json_reply(&mut stream, 200, &json!(ctx.updater.dismiss())).await
        }
        ("POST", ["update", "auto", state @ ("on" | "off")]) => {
            match ctx.updater.set_enabled(*state == "on") {
                Ok(v) => json_reply(&mut stream, 200, &json!(v)).await,
                Err(e) => json_reply(&mut stream, 500, &json!({ "error": e })).await,
            }
        }
        // Download, verify and start the installer. The installer closes
        // Stellar before it replaces any files.
        ("POST", ["update", "install"]) => match ctx.updater.install().await {
            Ok(()) => json_reply(&mut stream, 200, &json!({ "ok": true })).await,
            Err(e) => json_reply(&mut stream, 409, &json!({ "error": e })).await,
        },
        ("GET", ["steam"]) => match crate::steam::state().await {
            Ok(state) => json_reply(&mut stream, 200, &json!({ "state": state })).await,
            Err(e) => json_reply(&mut stream, 500, &json!({ "error": e })).await,
        },
        // Stop Stellar: the reply goes out first, then `stellar run` removes
        // everything it injected and exits.
        ("POST", ["quit"]) => {
            let r = json_reply(&mut stream, 200, &json!({ "ok": true })).await;
            ctx.quit.notify_one();
            r
        }
        // Open Stellar's own themes or plugins folder in the file manager, so
        // packages can be dragged in (the watcher picks them up). Only these
        // two folders: the page never names a path.
        ("POST", ["open", which @ ("themes" | "plugins")]) => {
            let dir = if *which == "themes" {
                ctx.paths.themes()
            } else {
                ctx.paths.plugins()
            };
            let shown = dir.display().to_string();
            // Not opening is no failure: the panel then shows where it is.
            let opened = std::fs::create_dir_all(&dir)
                .and_then(|()| stellar_runtime::open_folder(&dir))
                .map_err(|e| e.to_string());
            json_reply(
                &mut stream,
                200,
                &json!({ "opened": opened.is_ok(), "dir": shown, "error": opened.err() }),
            )
            .await
        }
        // The Workshop: Millennium's theme catalogue. Installs and previews
        // are only ever for themes the catalogue lists.
        ("GET", ["workshop"]) => {
            let paths = ctx.paths.clone();
            let refresh = req.query("refresh") == Some("1");
            match tokio::task::spawn_blocking(move || crate::workshop::view(&paths, refresh))
                .await
                .unwrap_or_else(|e| Err(e.to_string()))
            {
                Ok(v) => json_reply(&mut stream, 200, &v).await,
                Err(e) => json_reply(&mut stream, 502, &json!({ "error": e })).await,
            }
        }
        (
            "GET",
            [
                "workshop",
                "image",
                owner,
                repo,
                which @ ("header" | "splash"),
            ],
        ) => {
            let (paths, owner, repo, which) = (
                ctx.paths.clone(),
                owner.to_string(),
                repo.to_string(),
                which.to_string(),
            );
            match tokio::task::spawn_blocking(move || {
                crate::workshop::image(&paths, &owner, &repo, &which)
            })
            .await
            .unwrap_or_else(|e| Err(e.to_string()))
            {
                Ok((mime, bytes)) => {
                    respond(
                        &mut stream,
                        200,
                        mime,
                        &bytes,
                        &[("Cache-Control", "private, max-age=86400")],
                    )
                    .await
                }
                Err(_) => respond(&mut stream, 404, "text/plain", b"no image", &[]).await,
            }
        }
        ("POST", ["workshop", owner, repo, "install"]) => {
            let (paths, owner, repo) = (ctx.paths.clone(), owner.to_string(), repo.to_string());
            match tokio::task::spawn_blocking(move || crate::workshop::install(&paths, &owner, &repo))
                .await
                .unwrap_or_else(|e| Err(e.to_string()))
            {
                Ok(g) => json_reply(&mut stream, 200, &json!({ "ok": true, "version": g.version, "folder": g.dir.file_name().map(|f| f.to_string_lossy().into_owned()) })).await,
                Err(e) => json_reply(&mut stream, 502, &json!({ "error": e })).await,
            }
        }
        // The plugin Workshop: the catalogue, a look at any GitHub address, and
        // installs. An install from an address names the commit that was
        // looked at, so what arrives is what was shown.
        ("GET", ["plugins"]) => {
            let paths = ctx.paths.clone();
            let refresh = req.query("refresh") == Some("1");
            match tokio::task::spawn_blocking(move || crate::plugins::view(&paths, refresh)).await {
                Ok(v) => json_reply(&mut stream, 200, &v).await,
                Err(e) => json_reply(&mut stream, 500, &json!({ "error": e.to_string() })).await,
            }
        }
        ("GET", ["plugins", "look"]) => {
            let paths = ctx.paths.clone();
            let from = req.query("from").unwrap_or("").to_owned();
            let r = tokio::task::spawn_blocking(move || crate::plugins::look(&paths, &from))
                .await
                .unwrap_or_else(|e| Err(e.to_string()));
            match r {
                Ok(v) => json_reply(&mut stream, 200, &v).await,
                // Not a failure of Stellar's: the answer is that there's no
                // plugin to install there, and why.
                Err(e) => json_reply(&mut stream, 200, &json!({ "error": e })).await,
            }
        }
        ("POST", ["plugins", action @ ("install" | "add")]) => {
            let paths = ctx.paths.clone();
            let get = |k: &str| req.query(k).unwrap_or("").to_owned();
            let (id, from, commit) = (get("id"), get("from"), get("commit"));
            let listed = *action == "install";
            // One at a time: two installs of one plugin would share a folder.
            static ONE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
            let _one = ONE.lock().await;
            let r = tokio::task::spawn_blocking(move || {
                if listed {
                    crate::plugins::install(&paths, &id)
                } else {
                    crate::plugins::add(&paths, &from, &commit)
                }
            })
            .await
            .unwrap_or_else(|e| Err(e.to_string()));
            match r {
                Ok(g) => json_reply(&mut stream, 200, &json!({ "ok": true, "plugin": g })).await,
                Err(e) => json_reply(&mut stream, 502, &json!({ "error": e })).await,
            }
        }
        // Featured Millennium themes Stellar can download from their authors'
        // GitHub. The page only names one of them; it never gives a URL.
        ("GET", ["featured"]) => {
            let list: Vec<Value> = crate::featured::FEATURED
                .iter()
                .map(|f| {
                    json!({
                        "name": f.name, "title": f.title, "author": f.author,
                        "repo": f.repo, "id": f.id, "blurb": f.blurb,
                        "installed": crate::featured::installed(&ctx.paths, f),
                    })
                })
                .collect();
            json_reply(&mut stream, 200, &json!(list)).await
        }
        ("POST", ["featured", name, "get"]) => match crate::featured::find(name) {
            None => json_reply(&mut stream, 404, &json!({ "error": "no such theme" })).await,
            Some(f) => {
                let paths = ctx.paths.clone();
                let got = tokio::task::spawn_blocking(move || crate::featured::get(&paths, &f))
                    .await
                    .unwrap_or_else(|e| Err(e.to_string()));
                match got {
                    Ok(g) => {
                        json_reply(
                            &mut stream,
                            200,
                            &json!({ "ok": true, "version": g.version, "id": f.id }),
                        )
                        .await
                    }
                    Err(e) => json_reply(&mut stream, 502, &json!({ "error": e })).await,
                }
            }
        },
        // Background settings: start at sign-in, and Steam starting ready.
        ("GET", ["system"]) => {
            let ready = crate::steam::ready().await.unwrap_or(None);
            json_reply(
                &mut stream,
                200,
                &json!({ "startup": crate::startup::enabled(), "steamReady": ready }),
            )
            .await
        }
        ("POST", ["system", "startup", state @ ("on" | "off")]) => {
            match crate::startup::set(*state == "on") {
                Ok(on) => json_reply(&mut stream, 200, &json!({ "startup": on })).await,
                Err(e) => json_reply(&mut stream, 409, &json!({ "error": e })).await,
            }
        }
        ("POST", ["system", "steam-ready", state @ ("on" | "off")]) => {
            match crate::steam::set_ready(*state == "on").await {
                Ok(c) => json_reply(&mut stream, 200, &json!(c)).await,
                Err(e) => json_reply(&mut stream, 409, &json!({ "error": e })).await,
            }
        }
        // Start Steam with debugging, closing it cleanly first if it's open
        // without. The panel asks the user before calling this.
        ("POST", ["steam", "start"]) => {
            static STARTING: AtomicBool = AtomicBool::new(false);
            if STARTING.swap(true, Ordering::SeqCst) {
                return json_reply(
                    &mut stream,
                    409,
                    &json!({"error": "Steam is already being started"}),
                )
                .await;
            }
            let r = if req.query("fresh") == Some("1") {
                crate::steam::restart().await
            } else {
                crate::steam::start(true).await
            };
            STARTING.store(false, Ordering::SeqCst);
            match r {
                Ok(outcome) => {
                    json_reply(&mut stream, 200, &json!({ "ok": true, "outcome": outcome })).await
                }
                Err(e) => json_reply(&mut stream, 409, &json!({ "error": e })).await,
            }
        }
        (_, _) => json_reply(&mut stream, 404, &json!({"error": "no such endpoint"})).await,
    }
}

async fn result_reply(stream: &mut TcpStream, r: Result<String, String>) -> std::io::Result<()> {
    match r {
        Ok(id) => json_reply(stream, 200, &json!({"ok": true, "id": id})).await,
        Err(e) => json_reply(stream, 409, &json!({"error": e})).await,
    }
}

/// Server-sent events: the full state on connect and after every change
/// (coalesced), plus a heartbeat so dead connections are noticed.
async fn stream_events(stream: TcpStream, ctx: Ctx, app: bool) -> std::io::Result<()> {
    // Nothing more comes from the page, so a read only ends when it's gone.
    // Knowing at once matters: a window that has closed can't be shown.
    let (mut gone, mut stream) = stream.into_split();
    let mut rest = [0u8; 64];
    stream
        .write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-store\r\nConnection: close\r\nX-Content-Type-Options: nosniff\r\n\r\n")
        .await?;
    let mut status = ctx.host.supervisor().watch_status();
    let mut state = ctx.host.watch_state();
    let mut heartbeat = tokio::time::interval(Duration::from_secs(15));
    // Stellar's own window (not a browser tab, which couldn't come to the
    // front) can be asked to show a view.
    let mut asked = app.then(|| ctx.window.connected());
    loop {
        let frame = format!("event: state\ndata: {}\n\n", snapshot(&ctx));
        stream.write_all(frame.as_bytes()).await?;
        tokio::select! {
            r = gone.read(&mut rest) => { if matches!(r, Ok(0) | Err(_)) { return Ok(()); } continue; }
            r = status.changed() => { if r.is_err() { return Ok(()); } }
            r = state.changed() => { if r.is_err() { return Ok(()); } }
            Some(view) = async { asked.as_mut()?.recv().await.ok() }, if asked.is_some() => {
                let frame = format!("event: show\ndata: {}\n\n", json!({ "view": view }));
                stream.write_all(frame.as_bytes()).await?;
                continue;
            }
            _ = heartbeat.tick() => {
                stream.write_all(b": keep-alive\n\n").await?;
                continue;
            }
        }
        // Coalesce bursts (a reload changes many things at once).
        tokio::time::sleep(Duration::from_millis(120)).await;
        status.borrow_and_update();
        state.borrow_and_update();
    }
}
