//! Classifying Steam's CEF targets into page kinds.
//!
//! **Fragility warning.** Nothing here is a stable Valve API. Window titles
//! and loopback URLs have changed across Steam UI rewrites and some titles
//! are localised. Therefore:
//!
//! * rules are data ([`SteamProfile`]), not code, and can be overridden from
//!   a TOML file without recompiling;
//! * an unrecognised page becomes [`PageKind::Other`], never an error —
//!   content targeting a specific kind simply does not apply there;
//! * the safety-relevant kinds ([`PageKind::Overlay`], [`PageKind::Web`]) are
//!   matched by *broad* signals (user agent / non-loopback origin) so a title
//!   change can't accidentally make them injectable.

use serde::{Deserialize, Serialize};
use stellar_cdp::TargetInfo;

/// What a Steam page is, as far as Stellar can tell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, PartialOrd, Ord)]
#[serde(rename_all = "kebab-case")]
pub enum PageKind {
    /// Hidden context hosting Steam's shared JS (`SharedJSContext`).
    SharedContext,
    /// The main desktop client window (library, store tab, …).
    MainWindow,
    FriendsList,
    BigPicture,
    /// Big Picture / desktop menus and quick-access panels.
    Menu,
    Notifications,
    /// The in-game overlay. **Never injected**: it lives inside game
    /// processes, next to anti-cheat.
    Overlay,
    /// A remote web page (store, community, third-party). JS plugins never run
    /// here; themes must opt in explicitly.
    Web,
    /// A Steam loopback page Stellar does not recognise.
    Other,
}

impl PageKind {
    /// Pages Stellar must never touch, regardless of what any theme asks for.
    pub fn is_forbidden(self) -> bool {
        matches!(self, Self::Overlay)
    }

    pub const ALL: [PageKind; 9] = [
        Self::SharedContext,
        Self::MainWindow,
        Self::FriendsList,
        Self::BigPicture,
        Self::Menu,
        Self::Notifications,
        Self::Overlay,
        Self::Web,
        Self::Other,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::SharedContext => "shared-context",
            Self::MainWindow => "main-window",
            Self::FriendsList => "friends-list",
            Self::BigPicture => "big-picture",
            Self::Menu => "menu",
            Self::Notifications => "notifications",
            Self::Overlay => "overlay",
            Self::Web => "web",
            Self::Other => "other",
        }
    }
}

impl std::str::FromStr for PageKind {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        Self::ALL
            .into_iter()
            .find(|k| k.as_str() == s)
            .ok_or_else(|| format!("unknown page kind `{s}`"))
    }
}

impl std::fmt::Display for PageKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// How a rule matches a string.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Pattern {
    Equals(String),
    StartsWith(String),
    Contains(String),
}

impl Pattern {
    pub fn matches(&self, s: &str) -> bool {
        match self {
            Self::Equals(p) => s == p,
            Self::StartsWith(p) => s.starts_with(p.as_str()),
            Self::Contains(p) => s.contains(p.as_str()),
        }
    }
}

/// One classification rule; all present fields must match.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rule {
    pub kind: PageKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<Pattern>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<Pattern>,
}

/// Ordered classification rules for one Steam UI generation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SteamProfile {
    /// Human-readable label, shown in diagnostics (e.g. "steam-2025").
    pub name: String,
    /// Origins considered "Steam's own UI". Anything else is [`PageKind::Web`].
    pub loopback_origins: Vec<String>,
    pub rules: Vec<Rule>,
}

impl Default for SteamProfile {
    /// Rules for the current (2023+ React) Steam desktop client.
    fn default() -> Self {
        use Pattern::*;
        let r = |kind, title: Option<Pattern>, url: Option<Pattern>| Rule { kind, title, url };
        Self {
            name: "steam-react-2023".into(),
            loopback_origins: vec!["https://steamloopback.host".into(), "about:blank".into()],
            rules: vec![
                r(
                    PageKind::SharedContext,
                    Some(Equals("SharedJSContext".into())),
                    None,
                ),
                r(
                    PageKind::BigPicture,
                    Some(Equals("Steam Big Picture Mode".into())),
                    None,
                ),
                r(PageKind::BigPicture, Some(Equals("SP".into())), None),
                r(PageKind::Menu, Some(StartsWith("MainMenu".into())), None),
                r(PageKind::Menu, Some(StartsWith("QuickAccess".into())), None),
                r(
                    PageKind::Notifications,
                    Some(StartsWith("notificationtoasts".into())),
                    None,
                ),
                r(
                    PageKind::FriendsList,
                    Some(Equals("Friends List".into())),
                    None,
                ),
                r(
                    PageKind::FriendsList,
                    None,
                    Some(Contains("/friends".into())),
                ),
                r(PageKind::MainWindow, Some(Equals("Steam".into())), None),
                r(
                    PageKind::MainWindow,
                    None,
                    Some(Contains("/routes/library".into())),
                ),
            ],
        }
    }
}

impl SteamProfile {
    /// Classify a target. `user_agent` is the browser's UA from `/json/version`.
    pub fn classify(&self, target: &TargetInfo, user_agent: &str) -> PageKind {
        if user_agent.contains("GameOverlay") || target.url.contains("gameoverlay") {
            return PageKind::Overlay;
        }
        let local = target.url.is_empty()
            || self
                .loopback_origins
                .iter()
                .any(|o| has_origin(&target.url, o));
        if !local {
            return PageKind::Web;
        }
        self.rules
            .iter()
            .find(|r| {
                r.title.as_ref().is_none_or(|p| p.matches(&target.title))
                    && r.url.as_ref().is_none_or(|p| p.matches(&target.url))
            })
            .map_or(PageKind::Other, |r| r.kind)
    }
}

/// `url` belongs to `origin` — exact prefix followed by a URL delimiter, so
/// `https://steamloopback.host.evil.example` does not pass for Steam.
fn has_origin(url: &str, origin: &str) -> bool {
    url.strip_prefix(origin)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(['/', '?', '#']))
}

/// Whether a target is a page Stellar may work with: every Steam window,
/// whether Steam reports it as a `page` or a `webview` (its built-in store
/// and community browser do, and some of its own windows can). Never the
/// overlay. Remote web pages are still reached only by packages that name
/// them (see the supervisor), and service workers and the like never are.
pub fn injectable(target: &TargetInfo, kind: PageKind) -> bool {
    (target.is_page() || target.kind == "webview") && !kind.is_forbidden()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(title: &str, url: &str) -> TargetInfo {
        TargetInfo {
            target_id: "x".into(),
            kind: "page".into(),
            title: title.into(),
            url: url.into(),
            attached: false,
            opener_id: None,
            browser_context_id: None,
            web_socket_debugger_url: None,
        }
    }

    const UA: &str = "Mozilla/5.0 Chrome/126 Valve Steam Client";

    #[test]
    fn known_steam_windows() {
        let p = SteamProfile::default();
        assert_eq!(
            p.classify(
                &t("SharedJSContext", "https://steamloopback.host/index.html"),
                UA
            ),
            PageKind::SharedContext
        );
        assert_eq!(
            p.classify(&t("Steam", "about:blank?browserviewpopup=1"), UA),
            PageKind::MainWindow
        );
        assert_eq!(
            p.classify(&t("Friends List", "about:blank"), UA),
            PageKind::FriendsList
        );
        assert_eq!(
            p.classify(
                &t(
                    "Steam Big Picture Mode",
                    "https://steamloopback.host/routes/"
                ),
                UA
            ),
            PageKind::BigPicture
        );
        assert_eq!(
            p.classify(&t("QuickAccess_uid2", "about:blank"), UA),
            PageKind::Menu
        );
    }

    #[test]
    fn remote_pages_are_web() {
        let p = SteamProfile::default();
        assert_eq!(
            p.classify(&t("Steam", "https://store.steampowered.com/"), UA),
            PageKind::Web
        );
        assert_eq!(
            p.classify(&t("x", "https://steamloopback.host.evil.example/"), UA),
            PageKind::Web
        );
    }

    #[test]
    fn overlay_wins_over_everything_and_is_forbidden() {
        let p = SteamProfile::default();
        let k = p.classify(
            &t("Steam", "https://steamloopback.host/index.html"),
            "Valve Steam GameOverlay",
        );
        assert_eq!(k, PageKind::Overlay);
        assert!(k.is_forbidden());
    }

    #[test]
    fn unknown_loopback_page_degrades_to_other() {
        assert_eq!(
            SteamProfile::default()
                .classify(&t("Something New", "https://steamloopback.host/new"), UA),
            PageKind::Other
        );
    }

    #[test]
    fn profile_round_trips_through_serde() {
        let p = SteamProfile::default();
        let json = serde_json::to_string(&p).unwrap();
        assert_eq!(serde_json::from_str::<SteamProfile>(&json).unwrap(), p);
    }

    #[test]
    fn every_steam_window_counts_but_the_overlay() {
        let mut community = t(
            "Ada",
            "https://steamcommunity.com/profiles/76561198000000001/",
        );
        community.kind = "webview".into();
        assert!(injectable(&community, PageKind::Web));
        // Steam's own windows count whichever way Steam reports them.
        let mut ui = t("", "https://steamloopback.host/index.html");
        ui.kind = "webview".into();
        assert!(injectable(&ui, PageKind::Other));
        // The overlay never does.
        let mut overlay = t("", "https://steamloopback.host/gameoverlay");
        overlay.kind = "webview".into();
        assert!(!injectable(&overlay, PageKind::Overlay));
        assert!(!injectable(
            &t("x", "https://steamloopback.host/gameoverlay"),
            PageKind::Overlay
        ));
        let mut worker = t("", "https://steamcommunity.com/");
        worker.kind = "service_worker".into();
        assert!(!injectable(&worker, PageKind::Web));
        assert!(injectable(
            &t("Steam", "https://steamloopback.host/index.html"),
            PageKind::MainWindow
        ));
    }
}
