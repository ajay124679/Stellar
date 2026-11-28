//! Debounced file watching for hot reload.

use std::time::Duration;

use notify::{Event, EventKind, RecursiveMode, Watcher as _};
use tokio::sync::mpsc;

use crate::paths::Paths;

/// Keeps the OS watcher alive; drop it to stop watching.
pub struct Watcher {
    _inner: notify::RecommendedWatcher,
    rx: mpsc::UnboundedReceiver<()>,
    debounce: Duration,
}

impl std::fmt::Debug for Watcher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Watcher")
            .field("debounce", &self.debounce)
            .finish_non_exhaustive()
    }
}

impl Watcher {
    /// Resolves after a burst of changes has settled (editors often write a
    /// file in several steps: truncate, write, rename, chmod). Returns `None`
    /// if the watcher died.
    pub async fn changed(&mut self) -> Option<()> {
        self.rx.recv().await?;
        loop {
            match tokio::time::timeout(self.debounce, self.rx.recv()).await {
                Ok(Some(())) => continue,
                Ok(None) => return None,
                Err(_) => return Some(()),
            }
        }
    }
}

/// Watch `themes/`, `plugins/` and `config.toml` under `paths.home`.
/// The `state/` directory (written by Stellar itself) is ignored.
pub fn watch(paths: &Paths, debounce: Duration) -> notify::Result<Watcher> {
    paths.ensure().map_err(notify::Error::io)?;
    let (tx, rx) = mpsc::unbounded_channel();
    let filter = paths.clone();
    let mut inner = notify::recommended_watcher(move |res: notify::Result<Event>| match res {
        Ok(ev) => {
            if matches!(ev.kind, EventKind::Access(_)) {
                return;
            }
            let relevant = ev.paths.iter().any(|p| {
                !filter.is_state_path(p) && !p.extension().is_some_and(|e| e == "tmp" || e == "swp")
            });
            if relevant {
                let _ = tx.send(());
            }
        }
        Err(e) => tracing::warn!(%e, "file watcher error"),
    })?;
    // Watch the home directory non-recursively (config.toml, and creation of
    // the package roots), and the package roots recursively.
    inner.watch(&paths.home, RecursiveMode::NonRecursive)?;
    inner.watch(&paths.themes(), RecursiveMode::Recursive)?;
    inner.watch(&paths.plugins(), RecursiveMode::Recursive)?;
    Ok(Watcher {
        _inner: inner,
        rx,
        debounce,
    })
}
