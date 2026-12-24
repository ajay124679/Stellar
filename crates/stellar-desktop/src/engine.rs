//! Finding or starting the Stellar engine (`stellar run --panel`) behind the
//! window. Plain std, so it builds and is tested on every platform.
//!
//! The engine is the ordinary `stellar` program, started hidden and on its
//! own: it keeps running after the window closes, so themes and plugins stay
//! on. It stops when asked to (the panel's "Quit Stellar", `stellar stop`, or
//! [`quit`]), and then removes everything it injected into Steam.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use serde::Deserialize;
use stellar_loader::Paths;

/// The parts of `state/daemon.json` the app needs (written by `stellar run`).
#[derive(Debug, Clone, Deserialize)]
pub struct DaemonInfo {
    pub pid: u32,
    pub api: SocketAddr,
    pub token: String,
    pub panel: bool,
}

impl DaemonInfo {
    /// The panel address, at a view if given; the token travels in the
    /// fragment, never over HTTP.
    pub fn panel_url(&self, view: Option<&str>) -> String {
        let view = view.map(|v| format!("&view={v}")).unwrap_or_default();
        format!("http://{}/#token={}{view}", self.api, self.token)
    }

    /// The origin the window is allowed to stay on.
    pub fn origin(&self) -> String {
        format!("http://{}/", self.api)
    }
}

/// The page to open the window at: `--view=css`, as the button in Steam asks
/// for. Anything but a plain word is ignored.
pub fn wanted_view(args: impl Iterator<Item = String>) -> Option<String> {
    args.filter_map(|a| a.strip_prefix("--view=").map(str::to_owned))
        .find(|v| !v.is_empty() && v.bytes().all(|b| b.is_ascii_lowercase()))
}

fn daemon_file(paths: &Paths) -> PathBuf {
    paths.state().join("daemon.json")
}

pub fn read_daemon(paths: &Paths) -> Option<DaemonInfo> {
    let text = std::fs::read_to_string(daemon_file(paths)).ok()?;
    serde_json::from_str(&text).ok()
}

/// True if the daemon answers `/api/ping` with its token.
pub fn ping(info: &DaemonInfo) -> bool {
    let Ok(mut s) = TcpStream::connect_timeout(&info.api, Duration::from_millis(600)) else {
        return false;
    };
    let _ = s.set_read_timeout(Some(Duration::from_millis(800)));
    let req = format!(
        "GET /api/ping?token={} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\r\n",
        info.token, info.api
    );
    if s.write_all(req.as_bytes()).is_err() {
        return false;
    }
    let mut head = [0u8; 12];
    s.read_exact(&mut head).is_ok() && head.starts_with(b"HTTP/1.1 200")
}

/// A Stellar that is already running and answering, if any.
pub fn find_running(paths: &Paths) -> Option<DaemonInfo> {
    read_daemon(paths).filter(ping)
}

/// `stellar` next to this program (the installer puts both in one folder),
/// or on PATH.
pub fn stellar_exe() -> PathBuf {
    let name = if cfg!(windows) {
        "stellar.exe"
    } else {
        "stellar"
    };
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join(name)))
        .filter(|p| p.is_file())
        .unwrap_or_else(|| PathBuf::from(name))
}

pub fn log_file(paths: &Paths) -> PathBuf {
    paths.state().join("stellar-app.log")
}

/// The last few lines of the engine's log, for error screens.
pub fn log_tail(paths: &Paths, lines: usize) -> String {
    let text = std::fs::read_to_string(log_file(paths)).unwrap_or_default();
    let all: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    all[all.len().saturating_sub(lines)..].join("\n")
}

/// Start `stellar run --panel` hidden, logging to `state/stellar-app.log`.
///
/// The engine is its own process: closing (or a crash of) the app leaves it
/// running.
pub fn spawn(exe: &Path, paths: &Paths) -> std::io::Result<Child> {
    std::fs::create_dir_all(paths.state())?;
    let log = std::fs::File::create(log_file(paths))?;
    let mut cmd = Command::new(exe);
    cmd.args(["--color", "never", "run", "--panel"])
        .env("STELLAR_HOME", &paths.home)
        .stdin(Stdio::null())
        .stdout(log.try_clone()?)
        .stderr(log);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP: no console, and no
        // Ctrl+C or console close reaching it from whatever started the app.
        cmd.creation_flags(0x0800_0000 | 0x0000_0200);
    }
    cmd.spawn()
}

/// Ask a running engine to stop (`POST /api/quit`). True once it accepted;
/// it then cleans Steam up and exits on its own.
pub fn quit(info: &DaemonInfo) -> bool {
    let Ok(mut s) = TcpStream::connect_timeout(&info.api, Duration::from_millis(800)) else {
        return false;
    };
    let _ = s.set_read_timeout(Some(Duration::from_secs(3)));
    let req = format!(
        "POST /api/quit HTTP/1.1\r\nHost: {}\r\nX-Stellar-Token: {}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        info.api, info.token
    );
    if s.write_all(req.as_bytes()).is_err() {
        return false;
    }
    let mut head = [0u8; 12];
    s.read_exact(&mut head).is_ok() && head.starts_with(b"HTTP/1.1 200")
}

/// The running engine, starting one if there is none. For signing in to
/// Windows (`stellar-app --background`): no window, nothing to show.
pub fn ensure_running(exe: &Path, paths: &Paths) -> Result<DaemonInfo, String> {
    if let Some(info) = find_running(paths) {
        return Ok(info);
    }
    let mut child =
        spawn(exe, paths).map_err(|e| format!("couldn't start {}: {e}", exe.display()))?;
    let pid = child.id();
    let exited = || match child.try_wait() {
        Ok(Some(status)) => Some(status.code()),
        Ok(None) => None,
        Err(_) => Some(None),
    };
    wait_ready(pid, exited, paths, Duration::from_secs(30)).map_err(|e| match e {
        StartError::TimedOut => "the engine didn't come up within 30 seconds".to_owned(),
        StartError::Exited(code) => format!(
            "the engine stopped{}: {}",
            code.map(|c| format!(" (exit code {c})"))
                .unwrap_or_default(),
            log_tail(paths, 3)
        ),
    })
}

/// Why the engine didn't come up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartError {
    /// It exited; the log says why (e.g. Stellar already running elsewhere).
    Exited(Option<i32>),
    TimedOut,
}

/// Wait until the engine we started (process `pid`) has published its panel.
///
/// `exited` reports whether it has stopped, and with what code; it is a
/// closure so callers can keep the `Child` behind a lock they only hold
/// briefly.
pub fn wait_ready(
    pid: u32,
    mut exited: impl FnMut() -> Option<Option<i32>>,
    paths: &Paths,
    timeout: Duration,
) -> Result<DaemonInfo, StartError> {
    let deadline = Instant::now() + timeout;
    loop {
        if let Some(code) = exited() {
            return Err(StartError::Exited(code));
        }
        if let Some(info) = read_daemon(paths).filter(|d| d.pid == pid && d.panel) {
            return Ok(info);
        }
        if Instant::now() > deadline {
            return Err(StartError::TimedOut);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_daemon(paths: &Paths, body: &str) {
        std::fs::create_dir_all(paths.state()).unwrap();
        std::fs::write(daemon_file(paths), body).unwrap();
    }

    #[test]
    fn reads_what_stellar_run_writes() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::new(dir.path());
        assert!(read_daemon(&paths).is_none());
        // The full file `stellar run` writes, extra fields included.
        write_daemon(
            &paths,
            r#"{"pid": 42, "version": "0.1.0", "api": "127.0.0.1:4321", "token": "abc123", "panel": true, "started_ms": 1}"#,
        );
        let d = read_daemon(&paths).unwrap();
        assert_eq!(d.pid, 42);
        assert_eq!(d.panel_url(None), "http://127.0.0.1:4321/#token=abc123");
        assert_eq!(
            d.panel_url(Some("css")),
            "http://127.0.0.1:4321/#token=abc123&view=css"
        );
        assert_eq!(d.origin(), "http://127.0.0.1:4321/");
    }

    #[test]
    fn reads_the_view_to_open_at() {
        let view = |args: &[&str]| wanted_view(args.iter().map(|a| (*a).to_owned()));
        assert_eq!(view(&["stellar-app"]), None);
        assert_eq!(view(&["stellar-app", "--view=css"]).as_deref(), Some("css"));
        assert_eq!(view(&["stellar-app", "--view=css&token=1"]), None);
        assert_eq!(view(&["stellar-app", "--view="]), None);
    }

    #[test]
    fn stale_or_garbled_files_are_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::new(dir.path());
        write_daemon(&paths, "{ not json");
        assert!(find_running(&paths).is_none());
        // Well-formed, but nothing listens there any more.
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        write_daemon(
            &paths,
            &format!(r#"{{"pid": 1, "api": "127.0.0.1:{port}", "token": "t", "panel": true}}"#),
        );
        assert!(find_running(&paths).is_none());
    }

    #[test]
    fn ping_needs_a_200() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let api = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            for reply in [
                "HTTP/1.1 401 Unauthorized\r\n\r\n",
                "HTTP/1.1 200 OK\r\n\r\n",
            ] {
                let (mut s, _) = listener.accept().unwrap();
                let mut buf = [0u8; 512];
                let _ = s.read(&mut buf);
                s.write_all(reply.as_bytes()).unwrap();
            }
        });
        let info = DaemonInfo {
            pid: 1,
            api,
            token: "t".into(),
            panel: true,
        };
        assert!(!ping(&info));
        assert!(ping(&info));
        server.join().unwrap();
    }

    #[test]
    fn quit_posts_with_the_token() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let api = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let mut buf = [0u8; 512];
            let n = s.read(&mut buf).unwrap();
            s.write_all(b"HTTP/1.1 200 OK\r\n\r\n").unwrap();
            String::from_utf8_lossy(&buf[..n]).into_owned()
        });
        let info = DaemonInfo {
            pid: 1,
            api,
            token: "secret".into(),
            panel: true,
        };
        assert!(quit(&info));
        let req = server.join().unwrap();
        assert!(req.starts_with("POST /api/quit HTTP/1.1\r\n"), "{req}");
        assert!(req.contains("X-Stellar-Token: secret\r\n"), "{req}");
        assert!(req.contains(&format!("Host: {api}\r\n")), "{req}");
    }

    #[test]
    fn wait_ready_matches_our_process_only() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::new(dir.path());
        // Another Stellar's file: not ours, so keep waiting (and time out).
        write_daemon(
            &paths,
            r#"{"pid": 7, "api": "127.0.0.1:1", "token": "t", "panel": true}"#,
        );
        let r = wait_ready(8, || None, &paths, Duration::from_millis(250));
        assert_eq!(r.unwrap_err(), StartError::TimedOut);
        // Ours, with the panel: ready.
        write_daemon(
            &paths,
            r#"{"pid": 8, "api": "127.0.0.1:1", "token": "t", "panel": true}"#,
        );
        assert_eq!(
            wait_ready(8, || None, &paths, Duration::from_secs(1))
                .unwrap()
                .pid,
            8
        );
        // It exited first: report that instead of waiting.
        std::fs::remove_file(daemon_file(&paths)).unwrap();
        let r = wait_ready(8, || Some(Some(1)), &paths, Duration::from_secs(5));
        assert_eq!(r.unwrap_err(), StartError::Exited(Some(1)));
    }

    #[test]
    fn log_tail_keeps_the_last_lines() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::new(dir.path());
        std::fs::create_dir_all(paths.state()).unwrap();
        std::fs::write(log_file(&paths), "one\n\ntwo\nthree\nfour\n").unwrap();
        assert_eq!(log_tail(&paths, 2), "three\nfour");
        assert_eq!(log_tail(&paths, 10), "one\ntwo\nthree\nfour");
    }
}
