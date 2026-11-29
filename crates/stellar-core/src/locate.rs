//! Turning discovery candidates into a verified DevTools endpoint.
//!
//! Discovery (OS) says *where Steam might be listening*; this module asks each
//! candidate `/json/version` and only accepts one that proves it is the Steam
//! client. A random local service on port 8080 must never receive our
//! injections — and must never be able to redirect us elsewhere.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use serde::Serialize;
use stellar_cdp::{VersionInfo, http};
use stellar_discovery::{
    DiscoveryConfig, PortCandidate, PortSource, ProcessSource, SteamSnapshot, SystemProcesses,
};

/// How a candidate proves it is the client we want.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IdentityPolicy {
    /// The real Steam client: UA contains `Valve Steam`, or a target is served
    /// from `steamloopback.host`.
    Steam,
    /// Development / tests: the UA must contain this string.
    UserAgentContains(String),
    /// Accept any Chromium DevTools endpoint. Only for explicit `--endpoint` use.
    Any,
}

/// Where to look.
#[derive(Debug, Clone)]
pub enum Source {
    /// Scan processes, then probe their candidates (the normal mode).
    Discover(DiscoveryConfig),
    /// Probe exactly these addresses (`--endpoint`, tests).
    Direct(Vec<SocketAddr>),
}

#[derive(Clone)]
pub struct LocatorConfig {
    pub source: Source,
    pub identity: IdentityPolicy,
    pub host: IpAddr,
    pub probe_timeout: Duration,
    /// Allow WebSocket URLs that point off-box. Off by default; there is no
    /// legitimate reason for Steam's debugger URL to leave loopback.
    pub allow_remote: bool,
    pub processes: Arc<dyn ProcessSource>,
}

impl std::fmt::Debug for LocatorConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LocatorConfig")
            .field("source", &self.source)
            .field("identity", &self.identity)
            .field("host", &self.host)
            .field("probe_timeout", &self.probe_timeout)
            .field("allow_remote", &self.allow_remote)
            .finish_non_exhaustive()
    }
}

impl Default for LocatorConfig {
    fn default() -> Self {
        Self {
            source: Source::Discover(DiscoveryConfig::default()),
            identity: IdentityPolicy::Steam,
            host: IpAddr::V4(Ipv4Addr::LOCALHOST),
            probe_timeout: Duration::from_millis(1500),
            allow_remote: false,
            processes: Arc::new(SystemProcesses),
        }
    }
}

impl LocatorConfig {
    /// Convenience for tests and `--endpoint`.
    pub fn direct(addr: SocketAddr, identity: IdentityPolicy) -> Self {
        Self {
            source: Source::Direct(vec![addr]),
            identity,
            ..Self::default()
        }
    }
}

/// A verified endpoint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Endpoint {
    pub addr: SocketAddr,
    pub browser: String,
    pub user_agent: String,
    pub protocol_version: String,
    pub ws_url: String,
    pub source: String,
}

/// Why no endpoint was found. Each variant maps to a concrete user action.
#[derive(Debug, Clone, thiserror::Error, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum LocateError {
    #[error("Steam is not running")]
    SteamNotRunning,
    #[error(
        "Steam is running but CEF remote debugging is not enabled (start Steam with -cef-enable-debugging)"
    )]
    DebuggingNotEnabled,
    #[error("{addr} answered, but it is not the Steam client ({browser})")]
    NotSteam { addr: String, browser: String },
    #[error("{addr} returned a debugger URL off this machine ({ws_url}); refusing to connect")]
    RemoteRedirect { addr: String, ws_url: String },
    #[error("no DevTools endpoint answered; tried {}", tried.join(", "))]
    Unreachable { tried: Vec<String> },
}

impl LocateError {
    /// Short machine-friendly reason for status displays.
    pub fn code(&self) -> &'static str {
        match self {
            Self::SteamNotRunning => "steam-not-running",
            Self::DebuggingNotEnabled => "debugging-disabled",
            Self::NotSteam { .. } => "not-steam",
            Self::RemoteRedirect { .. } => "remote-redirect",
            Self::Unreachable { .. } => "unreachable",
        }
    }
}

/// Run discovery once (blocking process scan off the async runtime).
pub async fn snapshot(cfg: &LocatorConfig) -> Option<SteamSnapshot> {
    let Source::Discover(dcfg) = &cfg.source else {
        return None;
    };
    let dcfg = dcfg.clone();
    let procs = Arc::clone(&cfg.processes);
    tokio::task::spawn_blocking(move || stellar_discovery::scan(procs.as_ref(), &dcfg))
        .await
        .ok()
}

/// Find and verify an endpoint.
pub async fn locate(cfg: &LocatorConfig) -> Result<Endpoint, LocateError> {
    let candidates: Vec<(SocketAddr, String)> = match &cfg.source {
        Source::Direct(addrs) => addrs.iter().map(|a| (*a, "explicit".to_owned())).collect(),
        Source::Discover(_) => {
            let snap = snapshot(cfg).await.ok_or(LocateError::SteamNotRunning)?;
            if !snap.is_running() {
                return Err(LocateError::SteamNotRunning);
            }
            snap.candidates
                .iter()
                .map(|c: &PortCandidate| (SocketAddr::new(cfg.host, c.port), describe(&c.source)))
                .collect()
        }
    };

    let mut tried = Vec::new();
    let mut not_steam = None;
    let mut any_answered = false;
    for (addr, source) in candidates {
        match http::version(addr, cfg.probe_timeout).await {
            Ok(version) => {
                any_answered = true;
                match verify(cfg, addr, version, &source).await {
                    Ok(ep) => return Ok(ep),
                    Err(e @ LocateError::RemoteRedirect { .. }) => return Err(e),
                    Err(e) => not_steam = Some(e),
                }
            }
            Err(e) => tried.push(format!("{addr} ({source}: {e})")),
        }
    }
    if let Some(e) = not_steam {
        return Err(e);
    }
    match &cfg.source {
        // Steam is up, nothing answers: the classic "forgot the launch flag" case.
        Source::Discover(_) if !any_answered => Err(LocateError::DebuggingNotEnabled),
        _ => Err(LocateError::Unreachable { tried }),
    }
}

async fn verify(
    cfg: &LocatorConfig,
    addr: SocketAddr,
    v: VersionInfo,
    source: &str,
) -> Result<Endpoint, LocateError> {
    let ok = match &cfg.identity {
        IdentityPolicy::Any => true,
        IdentityPolicy::UserAgentContains(s) => v.user_agent.contains(s.as_str()),
        IdentityPolicy::Steam => {
            v.user_agent.contains("Valve Steam")
                || http::list(addr, cfg.probe_timeout).await.is_ok_and(|ts| {
                    ts.iter()
                        .any(|t| t.url.starts_with("https://steamloopback.host"))
                })
        }
    };
    if !ok {
        return Err(LocateError::NotSteam {
            addr: addr.to_string(),
            browser: v.browser,
        });
    }

    let ws_url = v
        .web_socket_debugger_url
        .clone()
        .unwrap_or_else(|| format!("ws://{addr}/devtools/browser"));
    if !cfg.allow_remote && !is_loopback_ws(&ws_url) {
        return Err(LocateError::RemoteRedirect {
            addr: addr.to_string(),
            ws_url,
        });
    }
    Ok(Endpoint {
        addr,
        browser: v.browser,
        user_agent: v.user_agent,
        protocol_version: v.protocol_version,
        ws_url,
        source: source.to_owned(),
    })
}

/// One Steam page as Stellar classifies it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PageInfo {
    pub kind: crate::PageKind,
    pub title: String,
    pub url: String,
}

/// Every target the endpoint reports, as Stellar sees it, including the ones
/// it never works with (service workers, the overlay, …). For diagnostics.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TargetRow {
    /// The debug protocol's type: `page`, `webview`, `iframe`, `worker`, …
    pub cdp_type: String,
    pub kind: crate::PageKind,
    pub title: String,
    pub url: String,
    /// Whether Stellar works with it at all.
    pub reachable: bool,
}

/// List every target of a verified endpoint, without attaching to any.
pub async fn list_targets(
    endpoint: &Endpoint,
    profile: &crate::SteamProfile,
    opts: stellar_cdp::ConnectionOptions,
) -> Result<Vec<TargetRow>, stellar_cdp::CdpError> {
    let conn = stellar_cdp::Connection::connect(&endpoint.ws_url, opts).await?;
    let targets = conn
        .call(&stellar_cdp::commands::target::GetTargets {})
        .await;
    conn.close();
    let mut rows: Vec<TargetRow> = targets?
        .target_infos
        .into_iter()
        .map(|t| {
            let kind = profile.classify(&t, &endpoint.user_agent);
            TargetRow {
                reachable: crate::classify::injectable(&t, kind),
                cdp_type: t.kind,
                kind,
                title: t.title,
                url: t.url,
            }
        })
        .collect();
    rows.sort_by(|a, b| (!a.reachable, a.kind, &a.title).cmp(&(!b.reachable, b.kind, &b.title)));
    Ok(rows)
}

/// List the pages of a verified endpoint without attaching to any of them.
/// A short-lived, read-only connection; used by `stellar targets` and
/// diagnostics, so callers never hold a CDP session themselves.
pub async fn list_pages(
    endpoint: &Endpoint,
    profile: &crate::SteamProfile,
    opts: stellar_cdp::ConnectionOptions,
) -> Result<Vec<PageInfo>, stellar_cdp::CdpError> {
    let conn = stellar_cdp::Connection::connect(&endpoint.ws_url, opts).await?;
    let targets = conn
        .call(&stellar_cdp::commands::target::GetTargets {})
        .await;
    conn.close();
    let mut pages: Vec<PageInfo> = targets?
        .target_infos
        .into_iter()
        .filter_map(|t| {
            let kind = profile.classify(&t, &endpoint.user_agent);
            crate::classify::injectable(&t, kind).then_some(PageInfo {
                kind,
                title: t.title,
                url: t.url,
            })
        })
        .collect();
    pages.sort_by(|a, b| (a.kind, &a.title).cmp(&(b.kind, &b.title)));
    Ok(pages)
}

fn describe(s: &PortSource) -> String {
    match s {
        PortSource::Explicit => "explicit".into(),
        PortSource::CommandLine { pid } => format!("cmdline of pid {pid}"),
        PortSource::DevToolsActivePort { path } => format!("{}", path.display()),
        PortSource::Fallback => "default port".into(),
    }
}

/// `ws://127.0.0.1:…`, `ws://localhost:…`, `ws://[::1]:…` only.
fn is_loopback_ws(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("ws://") else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = if let Some(v6) = authority.strip_prefix('[') {
        v6.split(']').next().unwrap_or_default()
    } else {
        authority.rsplit_once(':').map_or(authority, |(h, _)| h)
    };
    host.eq_ignore_ascii_case("localhost")
        || host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loopback_ws_detection() {
        assert!(is_loopback_ws("ws://127.0.0.1:8080/devtools/browser/x"));
        assert!(is_loopback_ws("ws://localhost:8080/devtools/browser/x"));
        assert!(is_loopback_ws("ws://[::1]:8080/x"));
        assert!(is_loopback_ws("ws://127.4.5.6:1/x"));
        assert!(!is_loopback_ws("ws://192.168.1.2:8080/x"));
        assert!(!is_loopback_ws("ws://localhost.evil.example:8080/x"));
        assert!(!is_loopback_ws("wss://127.0.0.1/x"));
        assert!(!is_loopback_ws("ws://127.0.0.1@evil.example/x"));
    }

    #[tokio::test]
    async fn not_running_is_reported() {
        let cfg = LocatorConfig {
            processes: Arc::new(stellar_discovery::StaticProcesses(vec![])),
            ..LocatorConfig::default()
        };
        assert!(matches!(
            locate(&cfg).await,
            Err(LocateError::SteamNotRunning)
        ));
    }

    #[tokio::test]
    async fn running_without_debugging_is_reported() {
        use stellar_discovery::ProcessInfo;
        // A port nobody listens on, so the fallback probe fails.
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        drop(l);
        let cfg = LocatorConfig {
            source: Source::Discover(DiscoveryConfig {
                fallback_ports: vec![port],
                ..Default::default()
            }),
            processes: Arc::new(stellar_discovery::StaticProcesses(vec![ProcessInfo {
                pid: 1,
                name: "steam".into(),
                cmd: vec!["steam".into()],
                exe: None,
            }])),
            ..LocatorConfig::default()
        };
        assert!(matches!(
            locate(&cfg).await,
            Err(LocateError::DebuggingNotEnabled)
        ));
    }
}
