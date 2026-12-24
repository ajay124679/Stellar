# Stellar architecture

Stellar is a Steam client customisation framework written in Rust. It injects themes (CSS)
and plugins (JS) into the Steam desktop UI **at runtime** over Chromium's DevTools
Protocol. It never modifies Steam's files and never acts as you on Valve's servers (the one
request it makes there for plugins is a Community profile's public XML, without cookies).

> **State of this document.** It describes what is built and tested. Stellar runs on Steam
> for Windows: the main window, library, game pages and Community profiles, with
> Millennium themes and the example plugins. Anything not yet confirmed on a live Steam
> client is marked **(unverified on Steam)**. The test
> suite drives a real Chromium that stands in for Steam's CEF. Valve's actual page
> structure can only be confirmed on a machine with Steam installed (see
> [Testing](#7-testing-strategy)).

---

## 1. Starting point

The repository was empty when work began: a git branch, no commits and no existing
architecture to keep. Every structure here is new. The design is informed by
Millennium's stack (TypeScript frontend, Python backend, FFI bridge, Decky-style loader),
used only as a feasibility baseline. No code, schema or file layout was taken from it.

## 2. Crate and module structure

```
stellar/
├─ crates/
│  ├─ stellar-discovery   OS layer: find Steam processes and debug-port candidates (sync, no network)
│  ├─ stellar-cdp         Protocol layer: minimal typed CDP client, flattened sessions (no Steam knowledge)
│  ├─ stellar-core        Policy layer: locate + verify, classify pages, supervise, reconcile injections
│  ├─ stellar-manifest    Stage 2: TOML manifest schema + validation (pure, no I/O beyond reading)
│  ├─ stellar-loader      Stage 2: scan plugins/ + themes/, watch for changes, compile to InjectionSets
│  ├─ stellar-runtime     Stage 3: JS SDK, permission model, host bridge, the Host
│  ├─ stellar-cli         Stage 4: the `stellar` binary (clap), local API, embedded panel
│  └─ stellar-testkit     dev-only: a real headless Chromium standing in for Steam's CEF
├─ panel/                 Control panel frontend (vanilla ES modules + GSAP + Lenis), served by `stellar panel`
├─ tools/galaxy/          Python (NumPy + Pygame) galaxy generator and reference renderer
├─ tools/ui-check/        Playwright end-to-end check of the control panel
├─ design/                Design tokens + visual identity
├─ examples/              Example themes and plugins
└─ docs/                  This file + ADRs
```

Dependencies only point downward:

```
 stellar-cli ──▶ stellar-runtime ──▶ stellar-loader ──▶ stellar-manifest
      │                │                  │
      └────────────────┴──────────────────┴──▶ stellar-core ──▶ stellar-cdp
                                                     └─────────▶ stellar-discovery
```

* `stellar-cdp` knows nothing about Steam, plugins or themes.
* `stellar-core` knows Steam *pages* but nothing about manifests or plugins. Its whole
  public contract is `InjectionSet` in, and `Status` / `PageEvent` out.
* The loader and the runtime produce `InjectionSet`s. They never hold a CDP session.
* The panel is a separate frontend that talks to the CLI's local HTTP API. Nothing in the
  core depends on it.

## 3. Process discovery

`stellar-discovery` scans the process table through a `ProcessSource` trait
(`sysinfo` in production, static lists in tests) and returns a `SteamSnapshot`:

| Signal | How it's read | Used for |
|---|---|---|
| Steam client process (`steam`, `steam.exe`, `steam_osx`) | exe stem | "Is Steam running?" |
| CEF helpers (`steamwebhelper`, `Steam Helper*`) | exe stem / argv[0] | Port candidates |
| `--remote-debugging-port=N` on a helper | tolerant flag parser | Strongest port evidence |
| `<user-data-dir>/DevToolsActivePort` | read-only file read | Port when Chromium picked it itself |
| `-cef-enable-debugging` on the client | flag parser | Diagnostics ("debugging requested") |
| `.cef-enable-remote-debugging` in Steam's root | `exists()` | Counts as debugging on. Created only by the opt-in *Steam starts ready* ([ADR-0007](adr/0007-background-and-steam-ready.md)) |
| Fallback 8080 | constant | Last resort, only if Steam is running |

Details that matter:

* **Collapsed argv.** On Linux, Chromium helpers rewrite their process title, so
  `/proc/<pid>/cmdline` is often one space-joined string. The parser works on the joined
  command line, keeps values with spaces (`--user-data-dir=C:\Users\A B\…`), and rejects
  look-alike flags (`--remote-debugging-portal`).
* **`DevToolsActivePort` is only written when the port is dynamic** (`=0`). We verified
  this against Chromium 158, which is why the command-line flag is checked first.
* Discovery is **synchronous and side-effect free**. `stellar-core` runs it on
  `spawn_blocking`.

**Enabling debugging.** Either Steam is launched with `-cef-enable-debugging`
(`stellar launch` does this), or the user turns on *Steam starts ready*
(`stellar steam-ready on`), which adds an empty marker file to Steam's install root that
Steam checks for itself. That file is the only thing Stellar ever writes in Steam's folder,
it is opt-in, and turning the option off deletes it ([ADR-0007](adr/0007-background-and-steam-ready.md)).
Discovery itself only reads.

## 4. CDP connection architecture

See [ADR-0001](adr/0001-cdp-client.md) for the build-vs-buy decision and [ADR-0002](adr/0002-discovery-and-enabling-debugging.md) for discovery.

```
locate() ──▶ verified Endpoint ──▶ Connection (one WebSocket to the *browser* target)
                                     │
            Target.setDiscoverTargets│   targetCreated / InfoChanged / Destroyed
                                     ▼
                              Supervisor main loop ──spawn──▶ PageWorker (one per page)
                                     │                          │ attachToTarget{flatten}
               InjectionSets (desired state)                    │ Page.enable
               from loader / runtime / CLI ────Reconcile───────▶│ addScriptToEvaluateOnNewDocument
                                                                │ Runtime.evaluate (current doc)
```

**Locate and verify.** Each candidate's `/json/version` is probed. A candidate is accepted
only if it **proves it is Steam**: its user agent contains `Valve Steam`, or one of its
targets is served from `https://steamloopback.host`. The browser WebSocket URL must be
**loopback**. A random service on 8080 is refused (`not-steam`), and so is a debugger
URL pointing off-box (`remote-redirect`).

**One socket, flattened sessions.** Stellar connects to the browser endpoint and attaches
to each page with `Target.attachToTarget { flatten: true }`. Every page becomes a
`Session` multiplexed on that socket, and window lifecycle events arrive without polling.

**Supervisor state machine.**

```
Starting → Searching → Connecting → Connected
              ▲  │ locate/connect fails      │ socket lost (Steam quit/restarted)
              │  ▼                           ▼
              └── Waiting{code, reason, retry_in} ◀── exponential backoff with jitter
                                                       (250ms → 10s, reset after a good connection)
```

Every `Waiting` carries a machine code (`steam-not-running`, `debugging-disabled`,
`not-steam`, `unreachable`, `connect-failed`, `connection-lost`) that the CLI and GUI map
to a concrete instruction for the user.

**Page workers.** Each page has its own task that owns its session and its record of
applied content. Operations on a page are serialised. Pages run in parallel, and a hung
window can't stall the supervisor.

**Desired-state reconciliation.** Callers publish layers of `InjectionSet`s
(`set_layer("themes", …)`). The supervisor unions the layers and sends them to every page
worker, which compares them against what is applied (keyed by set id and content
revision). It adds what's missing, removes what's stale, and replaces what changed.
Re-sending the same state does nothing. This one mechanism handles first connect,
reconnect after a Steam restart, new windows, hot reload, theme switching and unloading.

**How CSS is injected.** For each stylesheet:
1. `Page.addScriptToEvaluateOnNewDocument` registers a bootstrap in an isolated world
   named `stellar`. It runs at document start in every future document, so styles exist
   before first paint after a reload.
2. `Runtime.evaluate` runs the same bootstrap in that world for the *current* document.

The bootstrap creates one `<style data-stellar="set/key">`, works before `<head>` exists,
updates text in place on hot reload (so there is no flash), and keeps itself last in
`<head>` so Steam stylesheets loaded later can't silently out-rank it. It also puts itself
back if Steam's UI code replaces the head's children. All bookkeeping lives in the isolated
world, so **nothing is added to Steam's JS globals**. The e2e test asserts
`typeof window.__stellarStyles === "undefined"` in the main world.

**Resilience details found while testing.**
* Headless Chromium does not reliably emit `targetInfoChanged` when `document.title`
  changes, and a page that finished loading before we attached never sends a load event.
  To cover both, workers re-read `Target.getTargetInfo` after attaching and after every
  load or navigation. The supervisor also runs a 5s `Target.getTargets` resync as a safety
  net, which catches missed titles and lagged events alike.
* When the connection drops, every in-flight command fails *immediately* instead of
  waiting for its timeout, and event streams end. Reconnect logic never waits on a dead
  socket.

## 5. Page classification and fragility strategy

Steam's window titles and loopback URLs are **not a stable API**. They changed with the
2023 React rewrite, and some are localised (`Friends List`). So:

* **Rules are data.** `SteamProfile` is a serde-able, ordered rule list (title/URL
  patterns → `PageKind`). The default profile targets the current client and can be
  overridden from TOML without recompiling. The main window, library, game pages and
  Community profiles are confirmed on Steam for Windows; the friends list and Big Picture
  rules are **(unverified on Steam)**.
* **Unknown pages degrade to `other`.** Content aimed at `main-window` simply doesn't apply
  to an unrecognised page. Nothing errors and nothing hard-fails.
* **Safety classes use broad signals.** The in-game **overlay** is detected by user agent
  or URL and is **never attached to**. The overlay runs inside game processes next to
  anti-cheat. Any non-loopback origin (store, community) is **`web`**. JS plugins never run
  there, and themes must target it explicitly.
* **Class names.** Steam's CSS class names are hashed and change between builds. Themes
  should prefer stable hooks (element structure, `[class*="partial"]`, ARIA roles) and
  declare the Steam builds they were tested against. The manifest's `[compat]` section
  (Stage 2) gives the loader a version check that **warns rather than refuses**.
  Millennium themes use readable names (`.BottomBar`) and older hashes; Stellar adds those
  next to Steam's hashes in its windows, from the tables in Steam's own bundles or, on
  builds without them (the December 2026 Rolldown client), from a shipped map
  (`crates/stellar-loader/data/steam-classes.txt`, regenerated with
  `tools/steam-classes/build.py`). A class missing from both just stays stock.

## 6. Security model (summary)

| Risk | Mitigation |
|---|---|
| The CEF debug port is unauthenticated: any local process can drive Steam's UI | Inherent to enabling debugging. Documented in the README. Stellar adds no new listener on Steam's behalf, and its own panel binds 127.0.0.1 with a random per-run token |
| Injecting into the wrong process | Identity check plus a loopback-only WebSocket URL |
| Leaking into Steam's JS context | Styles and plugins run in isolated worlds by default (Stage 3) |
| Plugins reading auth tokens or cookies | Declared permissions, a static scan for sensitive APIs, world-level guards, and an explicit user acknowledgement for anything sensitive (Stage 3) |
| Valve-server or anti-cheat territory | Overlay never attached. A plugin's only network access is `stellar.net.get`: HTTPS GET to public hosts, never Valve's or Steam's but for a Community profile's public XML (read-only, `Accept` header only), with no cookies, every redirect checked again. Store and Community pages get plugins only with the sensitive `web` permission and only on the pages a plugin names; there, in-page requests and cookie access stay blocked |
| A Workshop theme | The catalogue (steambrew.app, or Millennium's list on GitHub) only names themes; a theme downloads from the GitHub repository the catalogue names for it, at the commit it lists. The archive is unpacked by the system's own tool into a staging folder, checked to stay inside it, then moved into `themes/`; a copy it replaces goes to `backups/`. Nothing runs on install, and a theme's scripts still wait for **Allow scripts** |
| A Workshop plugin | Only commits that were read are listed, and that commit is what installs. Files are fetched one by one from GitHub, with limits on paths, size and count; no archive is unpacked. Installing grants nothing, an update that wants a new permission is switched off, and another repository can't take over an installed plugin's id ([ADR-0010](adr/0010-plugin-workshop.md)) |
| The button in Steam's title bar | Isolated world, closed shadow roots, a randomly named binding, trusted events only. It can flip switches and settings, never grant permissions or install ([ADR-0009](adr/0009-quick-css-and-steam-button.md)) |
| Workshop previews | Fetched by the engine, not the panel (whose CSP allows only its own origin): only addresses the catalogue names, HTTPS only, hosts resolving to private or local addresses refused, at most 16 MB, served only when the first bytes are an image format |
| Removing a package | Moves its folder to `backups/`; never deletes. Only folders directly in Stellar's `themes/` or `plugins/` are moved |

## 7. Testing strategy

| Layer | How | What it proves |
|---|---|---|
| Discovery | Unit tests with `StaticProcesses` and temp dirs, plus one real-process-table test | Flag parsing, candidate ordering, Linux/Windows/macOS naming, marker detection without writes |
| CDP transport | In-process mock WebSocket server | Correlation under concurrency, typed protocol errors, events with session ids, timeouts, fail-fast on peer close, clean shutdown |
| HTTP probe | Mock TCP servers | Content-Length without close, chunked, non-2xx, garbage, refused, silent |
| Loader end to end | Real Chromium plus real files and watcher | Edits on disk apply live in the same document, theme switching fires exactly one `false` and one `true` event, broken manifests degrade cleanly, and unload leaves the page pristine |
| Runtime end to end | Real Chromium plus real plugins | Lifecycle hooks, SPA navigation to a game page, host storage persisted, every guard (mutation-tested), Steam's main-world globals invisible, hot update unloads the old instance, the sensitive-permission block and grant flow |
| CLI | The real binary against temp homes | Package management, scaffolding, `add`, the grant confirmation, status without Steam |
| Panel | Playwright (`tools/ui-check/panel-check.mjs`) | Every route, toggles round-trip through the daemon, grant modal guard, 390px layout, reduced motion, zero console errors |
| Core end to end | **Real headless Chromium** with a Steam user agent and Steam-titled fixture pages | CSS injected and **visibly rendered** (computed style and screenshot pixel), targeting respected, no main-world leakage, reload survival, hot update in place, head-wipe recovery, cascade ordering, clean unload, new windows, retargeting on navigation, late debug port, Steam restart with reconnect, non-Steam refusal, real process-table discovery |

Screenshots from the PoC are written to `artifacts/screenshots/`.

**On a real Steam machine** (manual, documented in the README):

```bash
steam -cef-enable-debugging
```

```bash
stellar status
```

```bash
stellar inject-css --target main-window 'body { outline: 2px solid #9fd8ff; }'
```

```bash
stellar targets
```

If a window shows up as `other`, add a rule for it to `<home>/steam-profile.toml`.

## 8. Limitations and risks

* **Steam's DOM is a moving target.** See section 5. Themes will break on major Steam UI
  updates. Stellar degrades, but it can't prevent that.
* **Debug port exposure.** Running Steam with debugging enabled lets *any* local process
  control the Steam UI. That's a property of CEF, not of Stellar, and users should know it.
* **Isolated worlds aren't a security sandbox.** They separate JS globals but share the
  DOM. A malicious plugin with DOM write access can still do harm inside Steam's window.
  Stage 3's permission model is defence in depth plus informed consent, not containment.
* **Partly verified on real Steam.** The main window, library and game pages, and
  Community profiles in Steam's browser work on Steam for Windows. The friends list, Big
  Picture and the shared-context popup behaviour still need confirming on a live client.
  Those parts are data-driven so they can be corrected without code changes.
* **`runImmediately`** (Chromium ≥ 120) isn't relied on. The explicit current-document
  evaluation covers older CEF builds too.
