//! Starting Steam with debugging on, shared by `stellar launch` and the
//! panel's "Start Steam" button.
//!
//! Closing Steam uses Steam's own documented `-shutdown` option (or asking
//! the app to quit on macOS): the same clean exit as its tray menu. Nothing
//! here touches Steam's files.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use serde::Serialize;
use stellar_core::discovery::{self, DiscoveryConfig, LaunchPlan, SteamSnapshot, SystemProcesses};

/// What Steam is doing right now, from Stellar's point of view.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum SteamState {
    NotRunning,
    /// Running and started with the debugging flag.
    Debugging,
    /// Running without the flag, so it must be restarted for Stellar.
    NeedsRestart,
}

impl SteamState {
    fn of(snap: &SteamSnapshot) -> Self {
        match (snap.is_running(), snap.debugging_requested) {
            (false, _) => Self::NotRunning,
            (true, true) => Self::Debugging,
            (true, false) => Self::NeedsRestart,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Outcome {
    AlreadyDebugging,
    Started { command: String },
    Restarted { command: String },
}

pub async fn snapshot() -> Result<SteamSnapshot, String> {
    tokio::task::spawn_blocking(|| discovery::scan(&SystemProcesses, &DiscoveryConfig::default()))
        .await
        .map_err(|e| e.to_string())
}

pub async fn state() -> Result<SteamState, String> {
    Ok(SteamState::of(&snapshot().await?))
}

fn steam_root(snap: &SteamSnapshot) -> Option<PathBuf> {
    snap.steam_root
        .clone()
        .or_else(discovery::installed_steam_root)
}

/// The command `start` would run, for `stellar launch --dry-run`.
pub async fn launch_plan() -> Result<LaunchPlan, String> {
    let snap = snapshot().await?;
    Ok(discovery::launch_plan(steam_root(&snap).as_deref()))
}

fn spawn_detached(plan: &LaunchPlan) -> Result<(), String> {
    let mut cmd = std::process::Command::new(&plan.program);
    cmd.args(&plan.args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        // Don't flash a console window when started from the desktop app.
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd.spawn()
        .map(drop)
        .map_err(|e| format!("could not start `{}`: {e}", plan.display()))
}

/// Make sure Steam is running with debugging on.
///
/// If it is running without debugging, it is closed cleanly and reopened,
/// but only when `restart` is true: callers ask the user first.
pub async fn start(restart: bool) -> Result<Outcome, String> {
    let snap = snapshot().await?;
    let root = steam_root(&snap);
    let plan = discovery::launch_plan(root.as_deref());
    match SteamState::of(&snap) {
        SteamState::Debugging => return Ok(Outcome::AlreadyDebugging),
        SteamState::NotRunning => {
            spawn_detached(&plan)?;
            return Ok(Outcome::Started {
                command: plan.display(),
            });
        }
        SteamState::NeedsRestart if !restart => {
            return Err(
                "Steam is already running without debugging, so it would ignore the flag. \
                 Quit Steam fully, or run `stellar launch --restart` to have Stellar close it cleanly first"
                    .into(),
            );
        }
        SteamState::NeedsRestart => {}
    }
    relaunch(root.as_deref(), &plan).await
}

/// Close Steam cleanly and open it again with debugging, whatever state it
/// is in: switching full themes is cleanest on a fresh Steam window. The
/// panel asks the user first.
pub async fn restart() -> Result<Outcome, String> {
    let snap = snapshot().await?;
    let root = steam_root(&snap);
    let plan = discovery::launch_plan(root.as_deref());
    if !snap.is_running() {
        spawn_detached(&plan)?;
        return Ok(Outcome::Started {
            command: plan.display(),
        });
    }
    relaunch(root.as_deref(), &plan).await
}

async fn relaunch(
    root: Option<&std::path::Path>,
    plan: &discovery::LaunchPlan,
) -> Result<Outcome, String> {
    spawn_detached(&discovery::shutdown_plan(root))?;
    let deadline = Instant::now() + Duration::from_secs(45);
    while snapshot().await?.is_running() {
        if Instant::now() > deadline {
            return Err(
                "Steam didn't close within 45 seconds. Quit it from its tray icon, then try again"
                    .into(),
            );
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    // Steam's updater can hold files for a moment after the last process exits.
    tokio::time::sleep(Duration::from_secs(2)).await;
    spawn_detached(plan)?;
    Ok(Outcome::Restarted {
        command: plan.display(),
    })
}
