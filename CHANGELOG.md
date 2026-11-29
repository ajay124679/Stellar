# Changelog

Notable changes to Stellar. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and versions follow [Semantic Versioning](https://semver.org/).

## [0.3.0]

### Added

- **A custom title bar for the desktop app.** The window has no system frame. Stellar's own
  top bar is the title bar, with minimize, maximize/restore and close buttons drawn to
  match the panel: 10px line icons with an ice glow on hover, and rose for close. Drag the
  bar to move the window (Windows snapping still works) and double-click it to maximize.
  Every edge resizes, and an inactive window's bar dims. The loading and error screens
  carry the same bar.
- [Make your own theme or plugin, and share it](docs/MAKE-AND-SHARE.md): a from-scratch
  guide to making and publishing themes and plugins on GitHub. Also added
  [COMMUNITY.md](COMMUNITY.md) and a "Share a theme or plugin" issue form.
- A package downloaded from GitHub and unpacked with Windows' **Extract All**
  (`frost-main\frost-main\`) now loads. Stellar looks exactly one folder deeper, and no
  further.

### Changed

- `compat.stellar` in the examples and in `stellar new` is now `>=0.2, <1` style ("this
  version or newer, before the next major version") instead of `^0.x`. Under semver,
  `^0.2` excludes 0.3, so every release made the examples warn.
- `stellar add` skips a cloned package's `.git` history.
- `stellar new plugin` places its example label above theme overlays (z-index
  `2147483643`), following the plugin UI convention.

## [0.2.0] (2026-11-29)

### Added

- **Stellar is a desktop app on Windows.** `stellar-app.exe` shows the control panel in its
  own window, with the Stellar icon, instead of a browser tab. The engine runs hidden
  behind it, and closing the window stops Stellar and puts Steam back as it was. Links to
  other sites open in your browser. If WebView2 is missing, the app falls back to the
  browser.
- The panel offers **Start Steam** or **Restart Steam with debugging** while Stellar is
  waiting for Steam. Restarting asks first, and it closes Steam with Steam's own
  `-shutdown`.
- `stellar run --exit-on-stdin-close` (hidden): stop cleanly when standard input closes.
  The app uses it so Stellar never outlives its window.

### Changed

- The installer's Start menu and desktop shortcuts open the app, and the release smoke-tests
  the real window on Windows.
- `stellar new` writes the running Stellar's version into `compat.stellar`.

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
