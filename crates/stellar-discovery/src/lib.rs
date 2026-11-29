//! # stellar-discovery
//!
//! OS-level discovery of a running Steam client and the places its CEF
//! remote-debugging port might be found.
//!
//! This crate deliberately does **no networking**. It answers one question —
//! "where *might* Steam's DevTools endpoint be?" — and returns an ordered list
//! of [`PortCandidate`]s. Verifying that a candidate really is Steam (and not
//! some other local service that happens to listen on 8080) is the job of
//! `stellar-core`, which probes each candidate over the DevTools HTTP API.
//!
//! Keeping the two apart means process scanning is synchronous, cheap and
//! trivially unit-testable through the [`ProcessSource`] trait, while the
//! protocol layer never needs to know how processes are enumerated on each OS.
//!
//! Nothing here writes to disk. It only reports whether Steam's
//! `.cef-enable-remote-debugging` marker file is present. Creating it is an
//! explicit, opt-in user action that lives in the CLI (ADR-0007).

mod cmdline;
mod launch;
mod process;
mod scan;

pub use cmdline::{flag_value, has_flag};
pub use launch::{LaunchPlan, installed_steam_root, launch_plan, shutdown_plan};
pub use process::{ProcessInfo, ProcessSource, StaticProcesses, SystemProcesses};
pub use scan::{DiscoveryConfig, PortCandidate, PortSource, SteamSnapshot, scan};

/// The port Steam's CEF uses for remote debugging when enabled with
/// `-cef-enable-debugging`. Used only as a last-resort candidate.
pub const STEAM_DEFAULT_DEBUG_PORT: u16 = 8080;

/// Launch argument that asks the Steam client to expose CEF remote debugging.
pub const STEAM_DEBUG_LAUNCH_ARG: &str = "-cef-enable-debugging";

/// File name Steam checks in its install root to enable debugging. This crate
/// only checks for it; `stellar steam-ready on` creates it (empty, opt-in).
pub const STEAM_DEBUG_MARKER_FILE: &str = ".cef-enable-remote-debugging";
