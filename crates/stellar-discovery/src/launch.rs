//! How to start Steam with CEF debugging enabled, per OS.
//!
//! Stellar prefers the launch argument over Steam's marker file because the
//! argument leaves Steam's install directory untouched.

use std::path::{Path, PathBuf};

use crate::STEAM_DEBUG_LAUNCH_ARG;

/// A command the user (or `stellar launch`) can run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchPlan {
    pub program: PathBuf,
    pub args: Vec<String>,
}

impl LaunchPlan {
    /// Shell-ish rendering for display.
    pub fn display(&self) -> String {
        let prog = self.program.display().to_string();
        let prog = if prog.contains(' ') {
            format!("\"{prog}\"")
        } else {
            prog
        };
        std::iter::once(prog)
            .chain(self.args.iter().cloned())
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// Build the launch plan for the current OS. `steam_root` overrides the
/// default install location when known.
pub fn launch_plan(steam_root: Option<&Path>) -> LaunchPlan {
    let arg = STEAM_DEBUG_LAUNCH_ARG.to_owned();
    if cfg!(target_os = "windows") {
        let root = steam_root
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from(r"C:\Program Files (x86)\Steam"));
        LaunchPlan {
            program: root.join("steam.exe"),
            args: vec![arg],
        }
    } else if cfg!(target_os = "macos") {
        LaunchPlan {
            program: PathBuf::from("open"),
            args: vec!["-a".into(), "Steam".into(), "--args".into(), arg],
        }
    } else {
        LaunchPlan {
            program: PathBuf::from("steam"),
            args: vec![arg],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plan_contains_debug_arg() {
        let plan = launch_plan(None);
        assert!(plan.args.iter().any(|a| a == STEAM_DEBUG_LAUNCH_ARG));
        assert!(plan.display().contains(STEAM_DEBUG_LAUNCH_ARG));
    }
}
