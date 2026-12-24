//! Bringing up Stellar's own window from inside Steam.
//!
//! The desktop app shows the panel in a window and listens for events like
//! any panel page does, so an open window is simply told what to show and
//! brings itself forward. Without one, the app is started; without the app
//! (Linux, macOS, a bare `stellar`), the panel opens in the browser.

use std::path::PathBuf;
use std::sync::OnceLock;

use tokio::sync::broadcast;

pub struct Window {
    ask: broadcast::Sender<String>,
    url: OnceLock<String>,
}

impl std::fmt::Debug for Window {
    /// The URL carries the token: never in a log.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Window").finish_non_exhaustive()
    }
}

impl Default for Window {
    fn default() -> Self {
        Self {
            ask: broadcast::channel(8).0,
            url: OnceLock::new(),
        }
    }
}

impl Window {
    pub(super) fn served_at(&self, url: String) {
        let _ = self.url.set(url);
    }

    pub(super) fn connected(&self) -> broadcast::Receiver<String> {
        self.ask.subscribe()
    }

    /// Show Stellar's window at `view` (one of [`stellar_runtime::VIEWS`]).
    pub fn open(&self, view: &str) -> Result<(), String> {
        if !stellar_runtime::VIEWS.contains(&view) {
            return Err("there's no such page".into());
        }
        let url = self
            .url
            .get()
            .ok_or("Stellar is running without its window. Start it with `stellar run --panel`.")?;
        if self.ask.send(view.to_owned()).is_ok() {
            return Ok(());
        }
        match app() {
            Some(app) => std::process::Command::new(app)
                .arg(format!("--view={view}"))
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .map(drop)
                .map_err(|e| format!("Stellar's window didn't open: {e}")),
            None => crate::commands::open_url(&format!("{url}&view={view}"))
                .map_err(|e| format!("Your browser didn't open: {e}")),
        }
    }
}

/// The desktop app next to this program, where it has a window of its own.
fn app() -> Option<PathBuf> {
    if !cfg!(windows) {
        return None;
    }
    let app = std::env::current_exe()
        .ok()?
        .with_file_name("stellar-app.exe");
    app.is_file().then_some(app)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_open_window_is_asked_to_show_the_view() {
        let w = Window::default();
        assert!(w.open("css").unwrap_err().contains("--panel"));
        w.served_at("http://127.0.0.1:1/#token=secret".into());
        let mut asked = w.connected();
        w.open("css").unwrap();
        assert_eq!(asked.try_recv().unwrap(), "css");
        assert!(w.open("https://example.com").is_err());
        assert!(asked.try_recv().is_err());
        assert!(!format!("{w:?}").contains("secret"));
    }
}
