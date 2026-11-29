//! "Start Stellar when I sign in" (Windows): a `Stellar` value under
//! `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, the per-user list
//! Windows starts at sign-in (and Task Manager's Startup tab shows).
//!
//! It runs `stellar-app.exe --background`, which starts the engine with no
//! window, so themes and plugins are on as soon as Steam opens.
//!
//! Uses `reg.exe`, like the rest of Stellar's registry reads, so there is no
//! extra dependency. Elsewhere this reports "not supported".

use std::path::PathBuf;

const KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE: &str = "Stellar";

/// `stellar-app.exe` next to this program, if installed that way.
fn app_exe() -> Option<PathBuf> {
    let p = std::env::current_exe()
        .ok()?
        .parent()?
        .join("stellar-app.exe");
    p.is_file().then_some(p)
}

fn reg(args: &[&str]) -> std::io::Result<std::process::Output> {
    let mut cmd = std::process::Command::new("reg");
    cmd.args(args)
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd.output()
}

/// Whether Stellar starts at sign-in. `None` where that isn't supported
/// (not Windows, or no `stellar-app.exe` beside this program).
pub fn enabled() -> Option<bool> {
    if !cfg!(windows) {
        return None;
    }
    app_exe()?;
    Some(
        reg(&["query", KEY, "/v", VALUE])
            .map(|o| o.status.success())
            .unwrap_or(false),
    )
}

pub fn set(on: bool) -> Result<bool, String> {
    if !cfg!(windows) {
        return Err("starting at sign-in is only available on Windows".into());
    }
    let out = if on {
        let app = app_exe().ok_or("stellar-app.exe isn't installed next to stellar.exe")?;
        let command = format!("\"{}\" --background", app.display());
        reg(&[
            "add", KEY, "/v", VALUE, "/t", "REG_SZ", "/d", &command, "/f",
        ])
    } else {
        if enabled() != Some(true) {
            return Ok(false);
        }
        reg(&["delete", KEY, "/v", VALUE, "/f"])
    }
    .map_err(|e| format!("couldn't run reg.exe: {e}"))?;
    if out.status.success() {
        Ok(on)
    } else {
        Err(format!(
            "Windows refused to {} the startup entry",
            if on { "add" } else { "remove" }
        ))
    }
}
