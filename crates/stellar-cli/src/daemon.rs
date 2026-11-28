//! `state/daemon.json`: how other `stellar` invocations find a running
//! `stellar run`.

use std::net::SocketAddr;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use stellar_loader::Paths;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DaemonInfo {
    pub pid: u32,
    pub version: String,
    /// The local API (and panel, when enabled) address.
    pub api: SocketAddr,
    /// Per-run secret required by the API.
    pub token: String,
    pub panel: bool,
    pub started_ms: u64,
}

impl DaemonInfo {
    pub fn panel_url(&self) -> String {
        format!("http://{}/#token={}", self.api, self.token)
    }
}

fn file(paths: &Paths) -> std::path::PathBuf {
    paths.state().join("daemon.json")
}

pub fn write(paths: &Paths, info: &DaemonInfo) -> std::io::Result<()> {
    std::fs::create_dir_all(paths.state())?;
    let tmp = file(paths).with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(info).unwrap_or_default())?;
    restrict(&tmp);
    std::fs::rename(tmp, file(paths))
}

/// The token is a local secret; keep the file private to the user.
fn restrict(path: &std::path::Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    }
    #[cfg(not(unix))]
    let _ = path;
}

pub fn remove(paths: &Paths) {
    let _ = std::fs::remove_file(file(paths));
}

/// A daemon that is actually answering, or `None` (stale files are ignored).
pub async fn find(paths: &Paths) -> Option<DaemonInfo> {
    let text = std::fs::read_to_string(file(paths)).ok()?;
    let info: DaemonInfo = serde_json::from_str(&text).ok()?;
    let path = format!("/api/ping?token={}", info.token);
    stellar_core::cdp::http::get(info.api, &path, Duration::from_millis(800))
        .await
        .ok()?;
    Some(info)
}

/// GET a JSON document from the daemon's API.
pub async fn get(info: &DaemonInfo, path: &str) -> Option<serde_json::Value> {
    let sep = if path.contains('?') { '&' } else { '?' };
    let path = format!("{path}{sep}token={}", info.token);
    stellar_core::cdp::http::get_json(info.api, &path, Duration::from_secs(3))
        .await
        .ok()
}
