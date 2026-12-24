//! Turning a process table into Steam port candidates.

use std::path::{Path, PathBuf};

use crate::cmdline::{flag_value, has_flag};
use crate::process::{ProcessInfo, ProcessSource};
use crate::{STEAM_DEBUG_LAUNCH_ARG, STEAM_DEBUG_MARKER_FILE, STEAM_DEFAULT_DEBUG_PORT};

/// Tunables for discovery. The defaults describe the real Steam client; tests
/// and development setups (e.g. a stand-in Chromium) override them.
#[derive(Debug, Clone)]
pub struct DiscoveryConfig {
    /// Executable stems of the main Steam client process.
    pub client_names: Vec<String>,
    /// Executable stems (or stem prefixes ending in `*`) of the CEF host process.
    pub helper_names: Vec<String>,
    /// Ports to try when nothing more specific is known. Ordered.
    pub fallback_ports: Vec<u16>,
    /// Extra ports supplied by the user (`--port`), tried first.
    pub explicit_ports: Vec<u16>,
}

impl Default for DiscoveryConfig {
    fn default() -> Self {
        Self {
            client_names: vec!["steam".into(), "steam_osx".into()],
            helper_names: vec!["steamwebhelper".into(), "steam helper*".into()],
            fallback_ports: vec![STEAM_DEFAULT_DEBUG_PORT],
            explicit_ports: Vec::new(),
        }
    }
}

impl DiscoveryConfig {
    fn is_client(&self, p: &ProcessInfo) -> bool {
        matches_any(&self.client_names, &p.stem())
    }
    fn is_helper(&self, p: &ProcessInfo) -> bool {
        matches_any(&self.helper_names, &p.stem())
    }
}

fn matches_any(patterns: &[String], stem: &str) -> bool {
    patterns.iter().any(|pat| {
        let pat = pat.to_ascii_lowercase();
        match pat.strip_suffix('*') {
            Some(prefix) => stem.starts_with(prefix),
            None => stem == pat,
        }
    })
}

/// Where a port candidate came from, strongest evidence first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PortSource {
    /// Supplied explicitly by the user.
    Explicit,
    /// `--remote-debugging-port=N` on a CEF helper's command line.
    CommandLine { pid: u32 },
    /// Chromium's `DevToolsActivePort` file in the helper's user-data-dir.
    DevToolsActivePort { path: PathBuf },
    /// A well-known default; only meaningful if Steam is running with debugging.
    Fallback,
}

/// A port worth probing, with provenance for diagnostics.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PortCandidate {
    pub port: u16,
    pub source: PortSource,
}

/// Everything discovery learned from one pass over the process table.
#[derive(Debug, Clone, Default)]
pub struct SteamSnapshot {
    /// The main Steam client process, if found.
    pub client: Option<ProcessInfo>,
    /// CEF helper processes (browser, renderers, GPU…).
    pub helpers: Vec<ProcessInfo>,
    /// The client was launched with `-cef-enable-debugging`, or a helper
    /// carries `--remote-debugging-port`.
    pub debugging_requested: bool,
    /// Best guess at Steam's install root (read-only use).
    pub steam_root: Option<PathBuf>,
    /// Whether Steam's debug marker file exists in `steam_root`. `None` when
    /// the root is unknown. Reported for diagnostics only.
    pub marker_file_present: Option<bool>,
    /// Ports to probe, strongest evidence first, de-duplicated.
    pub candidates: Vec<PortCandidate>,
}

impl SteamSnapshot {
    /// Steam appears to be running (client or helpers present).
    pub fn is_running(&self) -> bool {
        self.client.is_some() || !self.helpers.is_empty()
    }
}

/// Scan the process table once.
pub fn scan(source: &dyn ProcessSource, cfg: &DiscoveryConfig) -> SteamSnapshot {
    let names: Vec<String> = cfg
        .client_names
        .iter()
        .chain(&cfg.helper_names)
        .cloned()
        .collect();
    let procs = source.candidates(&names);
    let client = procs.iter().find(|p| cfg.is_client(p)).cloned();
    let mut helpers: Vec<ProcessInfo> =
        procs.iter().filter(|p| cfg.is_helper(p)).cloned().collect();
    // The browser process (no `--type=`) carries the interesting flags; put it first.
    helpers.sort_by_key(|p| (flag_value(&p.cmd, "type").is_some(), p.pid));

    let mut candidates = Vec::new();
    let mut push = |port: u16, source: PortSource| {
        if port != 0 && !candidates.iter().any(|c: &PortCandidate| c.port == port) {
            candidates.push(PortCandidate { port, source });
        }
    };

    for &port in &cfg.explicit_ports {
        push(port, PortSource::Explicit);
    }

    let mut helper_flag = false;
    for h in &helpers {
        if let Some(port) = flag_value(&h.cmd, "remote-debugging-port").and_then(|v| v.parse().ok())
        {
            helper_flag = true;
            push(port, PortSource::CommandLine { pid: h.pid });
        }
    }
    for h in &helpers {
        if let Some(dir) = flag_value(&h.cmd, "user-data-dir") {
            let path = Path::new(&dir).join("DevToolsActivePort");
            if let Some(port) = read_devtools_active_port(&path) {
                push(port, PortSource::DevToolsActivePort { path });
            }
        }
    }

    let client_flag = client
        .as_ref()
        .is_some_and(|c| has_flag(&c.cmd, STEAM_DEBUG_LAUNCH_ARG));
    let steam_root = client.as_ref().and_then(guess_steam_root);
    let marker_file_present = steam_root
        .as_ref()
        .map(|r| r.join(STEAM_DEBUG_MARKER_FILE).exists());

    let running = client.is_some() || !helpers.is_empty();
    if running {
        for &port in &cfg.fallback_ports {
            push(port, PortSource::Fallback);
        }
    }

    SteamSnapshot {
        client,
        helpers,
        debugging_requested: client_flag || helper_flag,
        steam_root,
        marker_file_present,
        candidates,
    }
}

/// Chromium writes `<port>\n<browser-target-path>` to this file when it
/// *chose* the port itself (`--remote-debugging-port=0`); with a fixed port
/// the file is not written (verified against Chromium 158), which is why the
/// command-line flag is checked first. Only the first line matters to us.
fn read_devtools_active_port(path: &Path) -> Option<u16> {
    let text = std::fs::read_to_string(path).ok()?;
    text.lines().next()?.trim().parse().ok()
}

/// Steam's root is the directory containing the client binary, except on
/// Linux where the binary lives in `ubuntu12_32/`.
fn guess_steam_root(client: &ProcessInfo) -> Option<PathBuf> {
    let exe = client.exe.as_ref()?;
    let dir = exe.parent()?;
    let is_runtime_dir = dir
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.starts_with("ubuntu12_"));
    Some(if is_runtime_dir {
        dir.parent()?.to_path_buf()
    } else {
        dir.to_path_buf()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::process::StaticProcesses;

    fn proc_(pid: u32, exe: &str, cmd: &str) -> ProcessInfo {
        ProcessInfo {
            pid,
            name: Path::new(exe)
                .file_name()
                .unwrap()
                .to_string_lossy()
                .into_owned(),
            cmd: vec![cmd.to_owned()],
            exe: Some(PathBuf::from(exe)),
        }
    }

    #[test]
    fn not_running_yields_no_candidates() {
        let snap = scan(
            &StaticProcesses(vec![proc_(1, "/usr/bin/bash", "bash")]),
            &DiscoveryConfig::default(),
        );
        assert!(!snap.is_running());
        assert!(snap.candidates.is_empty());
        assert!(!snap.debugging_requested);
    }

    #[test]
    fn linux_steam_with_debug_flag() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("Steam");
        let bin = root.join("ubuntu12_32");
        std::fs::create_dir_all(&bin).unwrap();
        let procs = StaticProcesses(vec![
            proc_(
                10,
                bin.join("steam").to_str().unwrap(),
                "steam -cef-enable-debugging",
            ),
            proc_(
                12,
                "/s/ubuntu12_64/steamwebhelper",
                "steamwebhelper --type=renderer --lang=en",
            ),
            proc_(
                11,
                "/s/ubuntu12_64/steamwebhelper",
                "steamwebhelper --remote-debugging-port=8080 --lang=en",
            ),
        ]);
        let snap = scan(&procs, &DiscoveryConfig::default());
        assert!(snap.is_running());
        assert!(snap.debugging_requested);
        assert_eq!(snap.helpers[0].pid, 11, "browser process sorted first");
        assert_eq!(snap.steam_root.as_deref(), Some(root.as_path()));
        assert_eq!(snap.marker_file_present, Some(false));
        assert_eq!(
            snap.candidates,
            vec![PortCandidate {
                port: 8080,
                source: PortSource::CommandLine { pid: 11 }
            }]
        );
    }

    #[test]
    fn devtools_active_port_and_ordering() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(
            tmp.path().join("DevToolsActivePort"),
            "41234\n/devtools/browser/abc\n",
        )
        .unwrap();
        let cmd = format!(
            "steamwebhelper --user-data-dir={} --remote-debugging-port=0",
            tmp.path().display()
        );
        let procs = StaticProcesses(vec![proc_(
            5,
            "C:/Steam/bin/cef/cef.win7x64/steamwebhelper.exe",
            &cmd,
        )]);
        let cfg = DiscoveryConfig {
            explicit_ports: vec![9000],
            ..Default::default()
        };
        let snap = scan(&procs, &cfg);
        let ports: Vec<u16> = snap.candidates.iter().map(|c| c.port).collect();
        assert_eq!(
            ports,
            vec![9000, 41234, 8080],
            "explicit, then active-port file, then fallback; port 0 ignored"
        );
        assert!(matches!(
            snap.candidates[1].source,
            PortSource::DevToolsActivePort { .. }
        ));
    }

    #[test]
    fn marker_file_is_detected_not_created() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join(crate::STEAM_DEBUG_MARKER_FILE), "").unwrap();
        let exe = tmp.path().join("steam.exe");
        let procs = StaticProcesses(vec![proc_(1, exe.to_str().unwrap(), "steam.exe")]);
        let snap = scan(&procs, &DiscoveryConfig::default());
        assert_eq!(snap.marker_file_present, Some(true));
        assert!(
            !snap.debugging_requested,
            "marker presence is reported separately from launch flags"
        );
    }

    #[test]
    fn macos_helper_prefix_match_and_custom_names() {
        let procs = StaticProcesses(vec![proc_(
            3,
            "/Applications/Steam.app/Contents/Frameworks/Steam Helper.app/Contents/MacOS/Steam Helper",
            "Steam Helper --remote-debugging-port=8080",
        )]);
        assert_eq!(scan(&procs, &DiscoveryConfig::default()).helpers.len(), 1);

        let cfg = DiscoveryConfig {
            helper_names: vec!["chrome".into()],
            client_names: vec![],
            ..Default::default()
        };
        let procs = StaticProcesses(vec![proc_(
            4,
            "/opt/chrome/chrome",
            "chrome --remote-debugging-port=9333",
        )]);
        assert_eq!(scan(&procs, &cfg).candidates[0].port, 9333);
    }
}
