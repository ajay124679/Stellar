//! How to start Steam with CEF debugging enabled, per OS.
//!
//! `stellar launch` uses the launch argument, which leaves Steam's folder
//! untouched. The marker file is the user's opt-in alternative (ADR-0007).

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

/// How to ask a running Steam to quit cleanly, the way its own menu does.
///
/// Windows and Linux use Steam's documented `-shutdown` option; macOS asks
/// the app to quit.
pub fn shutdown_plan(steam_root: Option<&Path>) -> LaunchPlan {
    if cfg!(target_os = "macos") {
        LaunchPlan {
            program: PathBuf::from("osascript"),
            args: vec!["-e".into(), "quit app \"Steam\"".into()],
        }
    } else {
        let launch = launch_plan(steam_root);
        LaunchPlan {
            program: launch.program,
            args: vec!["-shutdown".into()],
        }
    }
}

/// Where Steam is installed, from the places Steam itself records it.
///
/// Used when Steam isn't running, so there is no process to read the path
/// from. Only Windows has a reliable record (the registry); elsewhere this
/// returns `None` and the launch plan falls back to `steam` on `PATH`.
/// Read-only: it runs `reg query`, which never changes the registry.
pub fn installed_steam_root() -> Option<PathBuf> {
    if !cfg!(target_os = "windows") {
        return None;
    }
    const KEYS: [(&str, &str); 3] = [
        (r"HKCU\Software\Valve\Steam", "SteamPath"),
        (r"HKLM\SOFTWARE\WOW6432Node\Valve\Steam", "InstallPath"),
        (r"HKLM\SOFTWARE\Valve\Steam", "InstallPath"),
    ];
    KEYS.iter().find_map(|(key, value)| {
        let out = std::process::Command::new("reg")
            .args(["query", key, "/v", value])
            .stdin(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .output()
            .ok()?;
        let path = parse_reg_value(&String::from_utf8_lossy(&out.stdout), value)?;
        path.join("steam.exe").is_file().then_some(path)
    })
}

/// Pull a string value out of `reg query` output, which looks like:
///
/// ```text
/// HKEY_CURRENT_USER\Software\Valve\Steam
///     SteamPath    REG_SZ    c:/program files (x86)/steam
/// ```
fn parse_reg_value(output: &str, value: &str) -> Option<PathBuf> {
    output.lines().find_map(|line| {
        let rest = line.trim_start().strip_prefix(value)?;
        let rest = rest.trim_start();
        let rest = rest
            .strip_prefix("REG_SZ")
            .or_else(|| rest.strip_prefix("REG_EXPAND_SZ"))?;
        let path = rest.trim();
        (!path.is_empty()).then(|| PathBuf::from(path))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shutdown_never_carries_the_debug_flag() {
        let plan = shutdown_plan(None);
        assert!(!plan.args.iter().any(|a| a == STEAM_DEBUG_LAUNCH_ARG));
    }

    #[test]
    fn reads_steam_path_from_reg_output() {
        let out = "\r\nHKEY_CURRENT_USER\\Software\\Valve\\Steam\r\n    SteamPath    REG_SZ    d:/games/my steam\r\n\r\n";
        assert_eq!(
            parse_reg_value(out, "SteamPath"),
            Some(PathBuf::from("d:/games/my steam"))
        );
        assert_eq!(parse_reg_value(out, "InstallPath"), None);
        assert_eq!(
            parse_reg_value(
                "ERROR: The system was unable to find the specified registry key or value.",
                "SteamPath"
            ),
            None
        );
        // A value whose name merely starts with ours must not match.
        assert_eq!(
            parse_reg_value("    SteamPathOld    REG_SZ    x", "SteamPath"),
            None
        );
    }

    #[test]
    fn plan_contains_debug_arg() {
        let plan = launch_plan(None);
        assert!(plan.args.iter().any(|a| a == STEAM_DEBUG_LAUNCH_ARG));
        assert!(plan.display().contains(STEAM_DEBUG_LAUNCH_ARG));
    }
}
