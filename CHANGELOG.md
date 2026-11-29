# Changelog

Notable changes to Stellar. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and versions follow [Semantic Versioning](https://semver.org/).

## [0.1.0] (unreleased)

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
