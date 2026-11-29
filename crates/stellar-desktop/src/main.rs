//! `stellar-app`: Stellar as a desktop app.
//!
//! On Windows this is a native window (WebView2) showing the control panel,
//! with the Stellar engine running hidden behind it. Closing the window stops
//! the engine, which removes everything Stellar injected into Steam.
//!
//! Elsewhere it runs `stellar run --panel --open`, which shows the same panel
//! in the browser.

// No console window behind the app on Windows.
#![cfg_attr(windows, windows_subsystem = "windows")]

// Only the Windows window uses most of the engine module; elsewhere it is
// exercised by its tests.
#[cfg_attr(not(windows), allow(dead_code))]
mod engine;
#[cfg(windows)]
mod window;

fn main() {
    #[cfg(windows)]
    std::process::exit(window::run());

    #[cfg(not(windows))]
    std::process::exit(browser_fallback());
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
