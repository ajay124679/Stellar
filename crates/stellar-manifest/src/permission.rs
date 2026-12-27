//! Declared capabilities.
//!
//! Permissions are declarations the user can inspect before enabling a
//! package. Stage 3's runtime turns them into guards inside the plugin's
//! isolated world; see `docs/adr/0003-plugin-runtime.md` for exactly what is
//! enforced and what is only disclosed.

use std::fmt;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, PartialOrd, Ord)]
#[serde(rename_all = "kebab-case")]
pub enum Permission {
    /// Read the page's DOM (query elements, read text).
    DomRead,
    /// Modify the page's DOM (add, change, remove elements).
    DomWrite,
    /// Persist small amounts of data through Stellar's host storage.
    Storage,
    /// Read which games are installed or were played, their playtime and
    /// achievements, and how much disk space they use, from Steam's own
    /// files. Read-only.
    Library,
    /// Make network requests (`fetch`, XHR, WebSocket) from the page.
    Network,
    /// Read `document.cookie` on Steam pages. **Sensitive.**
    Cookies,
    /// Run in Steam's own JavaScript world instead of an isolated one,
    /// with access to Steam's internal client APIs. **Sensitive.**
    MainWorld,
    /// Run on the Steam Store and Community web pages the plugin's `url:`
    /// targets name, where the user is signed in. In-page network requests
    /// and cookies stay blocked there whatever else is granted. **Sensitive.**
    Web,
}

/// How much a permission should worry the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Risk {
    Normal,
    /// Allowed when declared, but highlighted in listings.
    Elevated,
    /// Requires an explicit, per-package grant by the user.
    Sensitive,
}

impl Permission {
    pub const ALL: [Permission; 8] = [
        Self::DomRead,
        Self::DomWrite,
        Self::Storage,
        Self::Library,
        Self::Network,
        Self::Cookies,
        Self::MainWorld,
        Self::Web,
    ];

    pub fn risk(self) -> Risk {
        match self {
            Self::DomRead | Self::DomWrite | Self::Storage | Self::Library => Risk::Normal,
            Self::Network => Risk::Elevated,
            Self::Cookies | Self::MainWorld | Self::Web => Risk::Sensitive,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::DomRead => "dom-read",
            Self::DomWrite => "dom-write",
            Self::Storage => "storage",
            Self::Library => "library",
            Self::Network => "network",
            Self::Cookies => "cookies",
            Self::MainWorld => "main-world",
            Self::Web => "web",
        }
    }

    /// One-line explanation for listings and consent prompts.
    pub fn describe(self) -> &'static str {
        match self {
            Self::DomRead => "read what Steam windows display",
            Self::DomWrite => "change what Steam windows display",
            Self::Storage => "save its own settings through Stellar",
            Self::Library => {
                "see your games: when you bought and played them, for how long, your achievements, and the disk space they use (read-only, from Steam on this PC)"
            }
            Self::Network => "send and receive data over the internet from inside Steam",
            Self::Cookies => "read cookies of Steam pages, which can include session credentials",
            Self::MainWorld => {
                "run inside Steam's own JavaScript, with access to internal client APIs and account data"
            }
            Self::Web => {
                "run on the Steam Store and Community pages it names, where you're signed in (it can read and change those pages, but never send requests from them)"
            }
        }
    }
}

impl fmt::Display for Permission {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl std::str::FromStr for Permission {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        Self::ALL
            .into_iter()
            .find(|p| p.as_str() == s)
            .ok_or_else(|| format!("unknown permission `{s}`"))
    }
}
