//! `stellar-app`: Stellar as a desktop app.
//!
//! On Windows this is a native window (WebView2) showing the control panel,
//! with the Stellar engine running hidden behind it. Closing the window
//! leaves the engine running, so themes and plugins stay on; the panel's
//! "Quit Stellar" stops it, and it then removes everything it injected.
//!
//! `stellar-app --background` (what Windows runs at sign-in, when that's on)
//! only makes sure the engine is running, and opens no window.
//!
//! `--view=css` opens the window at one of the panel's pages; the button in
//! Steam uses it.
//!
//! Elsewhere it runs `stellar run --panel --open`, which shows the same panel
//! in the browser.

// No console window behind the app on Windows.
#![cfg_attr(windows, windows_subsystem = "windows")]

// Only the Windows window uses most of the engine module; elsewhere it is
// exercised by its tests.
#[cfg_attr(not(windows), allow(dead_code))]
mod engine;

use stellar_loader::Paths;
#[cfg(windows)]
mod window;

fn main() {
    if std::env::args().any(|a| a == "--background") {
        std::process::exit(background());
    }

    #[cfg(windows)]
    std::process::exit(window::run());

    #[cfg(not(windows))]
    std::process::exit(browser_fallback());
}

/// Make sure the engine is running, then exit. No window: this is what
/// starts Stellar when you sign in.
fn background() -> i32 {
    match engine::ensure_running(&engine::stellar_exe(), &Paths::from_env()) {
        Ok(_) => 0,
        Err(e) => {
            eprintln!("stellar-app: {e}");
            1
        }
    }
}

#[cfg(not(windows))]
fn browser_fallback() -> i32 {
    match std::process::Command::new(engine::stellar_exe())
        .args(["run", "--panel", "--open"])
        .status()
    {
        Ok(status) => status.code().unwrap_or(1),
        Err(e) => {
            eprintln!("could not start stellar: {e}");
            1
        }
    }
}
