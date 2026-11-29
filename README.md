# Stellar

**Runtime theming and plugins for the Steam client, written in Rust.** Stellar talks to
Steam's embedded Chromium over the DevTools protocol and injects your CSS and JavaScript
live. It never modifies a single Steam file, so Steam updates can't break your install.
Close Stellar and Steam is exactly as it was.

![The Stellar control panel: connection status, open Steam windows, and the ASCII galaxy](docs/media/panel-overview.webp)

> An independent project. It follows the same idea as [Millennium](https://github.com/SteamClientHomebrew/Millennium)
> (customising Steam's CEF UI at runtime), but its code, architecture and formats are its own.

## What it does

* **Themes.** Plain CSS, scoped to the Steam windows you choose (library, friends list,
  Big Picture, menus…). Save the file and Steam updates instantly. No restart.
* **Plugins.** JavaScript with lifecycle hooks (`onLibraryLoad`, `onGamePageLoad`,
  `onNavigate`, `onUnload`) and host-backed storage. Each plugin runs **in its own isolated
  JavaScript world**, invisible to Steam's code and to other plugins.
* **A permission model you can read.** Plugins declare what they touch. Anything that can
  reach cookies or Steam's internals stays **blocked until you grant it**.
  `stellar inspect` shows which APIs the code really uses.
* **Robust connection.** Finds Steam, waits for it, verifies it is really Steam, follows
  its windows as they open, close and navigate, and survives Steam restarts.
* **A CLI and an optional control panel.** Everything works from the terminal. The panel
  (`stellar run --panel`) adds a live dashboard in the "snow over deep space" visual
  identity, including an animated ASCII galaxy.

### What it deliberately doesn't do

* Write to Steam's install directory (not even the debug marker file).
* Touch Valve's servers, the store, market, trading, achievements, matchmaking, or
  anything anti-cheat-adjacent. **The in-game overlay is never attached to.**
* Read or expose credentials, auth tokens or cookies on Stellar's behalf.

## Quick start

```bash
cargo install --path crates/stellar-cli
```

Quit Steam completely, then start it with debugging enabled:

```bash
stellar launch
```

`stellar launch` runs `steam -cef-enable-debugging`. Next, install the example theme and
plugin, enable them, and start Stellar:

```bash
for d in examples/themes/* examples/plugins/*; do stellar add "$d"; done
```

```bash
stellar enable nebula snowfall command-palette field-notes theme-tuner
```

```bash
stellar run --panel --open
```

Ctrl-C removes everything Stellar injected. To see what's going on at any point:

```bash
stellar doctor
```

| Command | |
|---|---|
| `stellar status` | Connection, open Steam windows, installed packages |
| `stellar targets` | Every Steam page and how Stellar classifies it |
| `stellar list` / `inspect <id>` | Packages, states, permissions, code review |
| `stellar enable` / `disable <id>` | Persisted in `config.toml`. A running Stellar applies it live |
| `stellar grant` / `revoke <id> <perm>` | Sensitive permissions. Grant requires a typed confirmation |
| `stellar run [--panel]` | The daemon: inject, hot-reload, clean unload on exit |
| `stellar inject-css '<css>'` | The proof of concept: one rule, live, until Ctrl-C |
| `stellar add <dir>` | Validate a package folder and install it |
| `stellar new theme\|plugin <id>` | Scaffold a package |
| `stellar launch` / `doctor` | Start Steam with debugging / diagnose every step |

**Included examples** ([catalogue](examples/README.md)):

* **Themes:** Glacier, Nebula (a deep-space colour grade), Noir (monochrome), Snowfall
  (pure-CSS snow), Instant (no UI animation), System Type (your OS font).
* **Plugins:** Command Palette (`Ctrl+K` to search and activate anything), Field Notes
  (`Alt+N`, per-game notes), Break Reminder, Theme Tuner (`Alt+T`, live sliders for the
  themes), Session Clock.

Writing your own: **[themes](docs/THEMES.md)** · **[plugins](docs/PLUGINS.md)**.

## How it works

```
 stellar-discovery   find Steam's processes and debug-port candidates (OS only, no network)
 stellar-cdp         minimal typed Chrome DevTools Protocol client, one socket, flattened sessions
 stellar-core        verify it's Steam, supervise the connection, classify windows,
                     reconcile every page against the desired set of injections
 stellar-manifest    the stellar.toml format
 stellar-loader      scan themes/ and plugins/, watch for changes, compile themes
 stellar-runtime     plugin SDK, isolated worlds, permission guards, host storage, the Host
 stellar-cli         the `stellar` binary, local API and the embedded control panel
```

Callers never manage pages or reloads. They declare *what* should be injected, and the
core keeps every Steam window in sync with that declaration. This one mechanism covers
first connect, reconnects, new windows, hot reload, theme switching and unloading.

* [Architecture](docs/ARCHITECTURE.md): discovery, the connection model, the fragility
  strategy, security, testing
* [ADR-0001](docs/adr/0001-cdp-client.md): a minimal CDP client rather than chromiumoxide
  or headless_chrome (measured: 53 vs 151 vs 113 crates)
* [ADR-0003](docs/adr/0003-plugin-runtime.md): sandboxed JS plugins with capabilities
  provided by Rust (the central decision)
* [ADR-0004](docs/adr/0004-control-surface.md): CLI first, with an opt-in local panel
* [ADR-0005](docs/adr/0005-ascii-galaxy.md): the galaxy is authored in Python and
  rendered in the browser

### Steam updates

Steam's window titles, routes and CSS class names aren't stable APIs. Stellar treats
them as **data**. The page-classification rules can be overridden with
`<home>/steam-profile.toml` with no rebuild. Unrecognised windows degrade to `other`
instead of failing, and packages declare the Steam UI profile they were tested on, so
users get a warning when it changes.

## Status

| | |
|---|---|
| Connection core, injection, reload/restart handling | ✅ Tested end to end against a real Chromium standing in for Steam's CEF |
| Manifests, loader, hot reload, theme switching | ✅ Tested end to end |
| Plugin runtime, SDK, permissions, grants | ✅ Tested end to end (guards are mutation-tested) |
| CLI, daemon, local API | ✅ Integration-tested with the real binary |
| Control panel | ✅ Playwright: routes, toggles, grant flow, phone layout, reduced motion, console |
| **On a live Steam client** | ⚠️ Not yet verified. The CEF mechanics are identical to Chromium's, but Steam's exact window titles and routes need confirming on a real install; they are configurable for exactly this reason |

## Development

```bash
cargo test --workspace
```

The end-to-end tests launch headless Chromium. They look for Playwright's browser,
`chromium`, or `google-chrome`, or you can set `STELLAR_TEST_CHROME`. Screenshots land in
`artifacts/`. To run the control panel checks (Node with Playwright required):

```bash
cargo build -p stellar-cli && node tools/ui-check/panel-check.mjs
```

The galaxy tool (Python ≥ 3.10, NumPy, Pygame) opens a live preview, or exports the
model for the panel with `--export panel/data/galaxy.sgal`:

```bash
python tools/galaxy/galaxy.py
```

The visual identity, including palette roles, type, motion and rules, is in
[`design/DESIGN.md`](design/DESIGN.md), and the tokens are in
[`design/tokens.css`](design/tokens.css).

<p align="center"><img src="docs/media/galaxy-pygame.webp" width="640" alt="The ASCII galaxy rendered by the Python reference renderer"></p>

## Security notes

Enabling Steam's debug port lets **any local program** control Steam's UI. That is a
property of CEF, not of Stellar, so only enable it on a machine you trust. Stellar
connects only to loopback endpoints that prove they are Steam. Its own API binds to
`127.0.0.1` behind a per-run token, with DNS-rebinding and cross-origin protections. See
[Architecture § Security](docs/ARCHITECTURE.md#6-security-model-summary).

## License

Dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
Vendored panel assets keep their own licences ([GSAP](https://gsap.com/standard-license),
Lenis (MIT), and Geist (OFL)). See [`panel/vendor/NOTICE.md`](panel/vendor/NOTICE.md).
The galaxy's technique was inspired by
[edwardjones7/ascii-art](https://github.com/edwardjones7/ascii-art). The galaxy itself is
original.
