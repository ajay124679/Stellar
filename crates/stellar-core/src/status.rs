//! Observable state, for the CLI, the GUI and tests.

use serde::Serialize;
use stellar_cdp::TargetId;

use crate::classify::PageKind;
use crate::locate::Endpoint;

/// The connection lifecycle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "kebab-case")]
pub enum Phase {
    Starting,
    /// Scanning processes / probing ports.
    Searching,
    Connecting,
    Connected,
    /// Waiting before the next attempt.
    Waiting {
        retry_in_ms: u64,
        code: String,
        reason: String,
    },
    /// Shut down cleanly; injections were removed.
    Stopped,
}

/// One attached (or attachable) page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PageStatus {
    pub target_id: TargetId,
    pub title: String,
    pub url: String,
    pub kind: PageKind,
    /// Whether Stellar holds a session on this page.
    pub attached: bool,
    /// Injection set ids currently applied.
    pub applied: Vec<String>,
    /// Most recent non-fatal error on this page, if any.
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Status {
    pub phase: Phase,
    pub endpoint: Option<Endpoint>,
    pub pages: Vec<PageStatus>,
    /// Successful connections since start (reconnects = connections − 1).
    pub connections: u32,
    /// Whether files Stellar serves (Millennium themes' stylesheets) reach
    /// Steam's windows: `None` until a window has been checked, `Some(true)`
    /// while every window checked loaded the probe stylesheet, `Some(false)`
    /// once one couldn't. Checked afresh on every connection.
    pub theme_files: Option<bool>,
}

impl Default for Status {
    fn default() -> Self {
        Self {
            phase: Phase::Starting,
            endpoint: None,
            pages: Vec::new(),
            connections: 0,
            theme_files: None,
        }
    }
}

impl Status {
    pub fn is_connected(&self) -> bool {
        self.phase == Phase::Connected
    }

    pub fn page(&self, id: &TargetId) -> Option<&PageStatus> {
        self.pages.iter().find(|p| &p.target_id == id)
    }

    /// Is `set_id` applied on at least one page?
    pub fn is_applied_anywhere(&self, set_id: &str) -> bool {
        self.pages
            .iter()
            .any(|p| p.applied.iter().any(|a| a == set_id))
    }
}

/// Page-level happenings, for the plugin runtime's lifecycle hooks.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "event", rename_all = "kebab-case")]
pub enum PageEvent {
    Attached {
        target_id: TargetId,
        kind: PageKind,
        title: String,
        url: String,
    },
    /// Title / URL / kind changed without a document load (Steam popups).
    InfoChanged {
        target_id: TargetId,
        kind: PageKind,
        title: String,
        url: String,
    },
    /// Main-frame navigation; `same_document` for history-API route changes.
    Navigated {
        target_id: TargetId,
        kind: PageKind,
        url: String,
        same_document: bool,
    },
    Loaded {
        target_id: TargetId,
    },
    Detached {
        target_id: TargetId,
    },
    /// A `Runtime.addBinding` function was called from page JS.
    Binding {
        target_id: TargetId,
        name: String,
        payload: String,
        context_id: i64,
    },
    /// The whole connection dropped; every page is gone.
    ConnectionLost,
}
