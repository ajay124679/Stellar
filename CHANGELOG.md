# Changelog

Notable changes to Stellar. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and versions follow [Semantic Versioning](https://semver.org/).

## [0.2.0]

### Added

- **Stellar is a desktop app on Windows.** `stellar-app.exe` shows the control panel in its
  own frameless window instead of a browser tab. There is no system title bar: Stellar's own
  top bar is the title bar, with minimize, maximize/restore and close buttons drawn to match
  the panel. Dragging the bar moves the window, Windows snapping still works, a double-click
  maximizes, and every edge resizes. The
  engine runs hidden behind it, and closing the window stops Stellar and puts Steam back as
  it was. Links to other sites open in your browser. If WebView2 is missing, the app falls
  back to the browser.
- The panel offers **Start Steam** or **Restart Steam with debugging** while Stellar is
  waiting for Steam. Restarting asks first, and it closes Steam with Steam's own
  `-shutdown`.
- `stellar run --exit-on-stdin-close` (hidden): stop cleanly when standard input closes.
  The app uses it so Stellar never outlives its window.

- [Make your own theme or plugin, and share it](docs/MAKE-AND-SHARE.md): a from-scratch
  guide to making and publishing themes and plugins on GitHub. Also added
  [COMMUNITY.md](COMMUNITY.md) and a "Share a theme or plugin" issue form.
- A package downloaded from GitHub and unpacked with Windows' **Extract All**
  (`frost-main\frost-main\`) now loads. Stellar looks exactly one folder deeper, and no
  further.

### Changed

- `stellar add` skips a cloned package's `.git` history.
- `stellar new plugin` places its example label above theme overlays (z-index
  `2147483643`), following the plugin UI convention.
- The installer's Start menu and desktop shortcuts open the app, and the release smoke-tests
  the real window on Windows.
- `stellar new` writes the running Stellar's version into `compat.stellar`, and the examples
  now declare `^0.2`.

## [0.1.0] (2026-11-29)

The first version.

### Added

- Steam discovery and a minimal, typed DevTools client.
- A connection supervisor that verifies it is talking to Steam, classifies its windows, and
  keeps each one in line with the desired set of injections, across navigation, new
  windows and Steam restarts.
- `stellar.toml` manifests, a theme loader and hot reload.
- A sandboxed JavaScript plugin runtime: isolated worlds, an SDK with lifecycle hooks,
  host-backed storage, and a permission model where sensitive access stays blocked until
  granted.
- The `stellar` CLI, its daemon and local API, and the optional control panel with the
  ASCII galaxy.
- A Windows installer (`Stellar-Setup-<version>.exe`) built by the release workflow: a
  per-user install with no admin rights or Rust needed, Start menu shortcuts, an optional PATH
  entry, the examples with a starter look, and a clean uninstaller.
- `stellar launch --restart` closes an already-open Steam cleanly (after asking) and reopens
  it with debugging. On Windows, `stellar launch` finds Steam through the registry when it
  isn't running.
- Eleven examples: the themes Glacier, Nebula, Noir, Snowfall, Instant and System Type, and
  the plugins Command Palette, Field Notes, Break Reminder, Theme Tuner and Session Clock.
