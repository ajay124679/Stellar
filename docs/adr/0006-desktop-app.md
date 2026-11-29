# ADR-0006: A desktop app for Windows, built on WebView2

* Status: **Accepted**
* Date: 2026-11-29
* Scope: `crates/stellar-desktop`, `installer/`
* Builds on: [ADR-0004](0004-control-surface.md)
* Amended by: [ADR-0007](0007-background-and-steam-ready.md): the engine now outlives the
  window, so the stdin lifeline below is no longer used by the app

## Question

The control panel opened in the user's browser, as a tab on `127.0.0.1`. People expect a
program they installed to open its own window. How do we give Stellar one, with exactly the
same UI, without forking the panel or adding a heavy runtime?

## Decision

A small native program, `stellar-app`, opens a window containing a **WebView2** view of
the same panel that `stellar run --panel` serves. It uses
[`tao`](https://crates.io/crates/tao) for the window and [`wry`](https://crates.io/crates/wry)
for the webview. These are the libraries underneath Tauri, used directly.

* **The engine is unchanged.** The app starts the ordinary `stellar run --panel` as a hidden
  child process, passing the hidden `--exit-on-stdin-close` flag. The app holds the other
  end of the child's stdin. When the window closes, or the app crashes or is killed, the
  engine sees end-of-file, removes everything it injected into Steam, and exits. Stellar
  can never keep running unseen.
* **The UI is the panel, byte for byte.** There is no second copy to keep in sync. The
  browser still works for anyone who prefers it, and on macOS and Linux, where
  `stellar-app` falls back to it.
* **No system frame.** The window is undecorated, keeping Windows' drop shadow and its
  resizable side and bottom edges. In the app, the panel's own top bar becomes the title
  bar. It's only shown when the app marks the page with `window.__stellarShell`. The bar
  sends `win:drag`, `win:minimize`, `win:maximize`, `win:close` and `win:resize:*` over
  WebView2's message channel. `win:drag` hands the drag to Windows, so snapping works.
  The app pushes maximized and focus state back, which swaps the restore icon and dims an
  inactive bar. The loading and error screens draw the same bar, so the window can always
  be moved and closed.
* **The window stays on the panel.** Navigation is limited to the panel's own origin.
  Every other link opens in the user's browser. DevTools are off in release builds.
* **Restarting Steam moved into the UI.** A windowed app has no console to ask "restart
  Steam?", so the panel offers **Start Steam** or **Restart Steam with debugging**, with a
  confirmation, through `POST /api/steam/start`. `stellar launch` and the panel share one
  implementation (`stellar-cli/src/steam.rs`).
* **Nothing extra to install.** The WebView2 runtime ships with Windows 10 and 11. With the
  MSVC toolchain the WebView2 loader is linked into the `.exe` statically, and the release
  workflow checks that both programs need only DLLs Windows already has. If WebView2 is
  missing anyway, the app opens the panel in the browser instead of failing.

## Alternatives considered

| Option | Why not |
|---|---|
| **Tauri** | It's the same webview, plus a CLI, a config format, a bundler and a JS bridge we don't need. `wry` and `tao` give the window alone. |
| **Edge `--app=` window** | No new dependencies, but it's still Edge. The taskbar groups it with Edge, it inherits browser behaviour, and it depends on Edge's command-line flags. |
| **Electron** | It ships a whole Chromium (over 100 MB) to show one page. |
| **A native UI toolkit** (egui, Slint and others) | That's a second UI to build and keep identical to the panel, which is exactly what we're avoiding. |

## Consequences

* There are two Windows programs: `stellar-app.exe`, the window (Start menu, desktop), and
  `stellar.exe`, the engine and the terminal command. Both are installed together.
* The release workflow opens the real window on a Windows runner (`--smoke-test`), waits
  for the panel to finish booting inside it, closes it, and checks that the engine stopped
  and cleaned up.
* macOS could use the same code: `wry` uses WKWebView there. It isn't enabled yet, because
  nobody has tested it.
