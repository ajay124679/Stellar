<picture>
  <source media="(prefers-reduced-motion: reduce)" srcset="docs/media/hero.webp">
  <img src="docs/media/hero-animated.webp" alt="Stellar: themes and plugins for Steam, injected live. An ASCII galaxy turns behind the wordmark.">
</picture>

<p align="center">
  <a href="https://github.com/ajay124679/Stellar/actions/workflows/ci.yml"><img src="https://github.com/ajay124679/Stellar/actions/workflows/ci.yml/badge.svg" alt="CI status"></a>
  <img src="https://img.shields.io/badge/rust-1.88%2B-0b1122?logo=rust&logoColor=cdeeff&labelColor=04060d" alt="Rust 1.88 or newer">
  <img src="https://img.shields.io/badge/platforms-Windows%20·%20macOS%20·%20Linux-0b1122?labelColor=04060d" alt="Windows, macOS and Linux">
  <a href="#license"><img src="https://img.shields.io/badge/license-MIT%20%2F%20Apache--2.0-0b1122?labelColor=04060d" alt="MIT or Apache-2.0"></a>
</p>

<p align="center">
  <a href="#install">Install</a> ·
  <a href="#whats-included">What's included</a> ·
  <a href="#make-a-theme-in-a-minute">Make a theme</a> ·
  <a href="docs/MAKE-AND-SHARE.md">Share yours</a> ·
  <a href="#write-a-plugin">Write a plugin</a> ·
  <a href="#how-it-works">How it works</a> ·
  <a href="#safety">Safety</a> ·
  <a href="#faq">FAQ</a>
</p>

**Stellar is a fast, lightweight Steam theme changer written in Rust, and it runs
Millennium themes.** It connects to Steam's built-in Chromium through the DevTools protocol
and injects CSS and JavaScript into every Steam window: the library, store, friends list,
Big Picture, menus and sign-in. Steam's own files are never changed, so a Steam update
can't break your install. Quit Stellar and Steam is exactly as it was.

* **Fast and light.** One small native program beside Steam, not inside it: no DLL in
  Steam's process, no Python or Node runtime. A theme's files are bundled into one
  stylesheet when it loads, so each window gets a single injection.
* **Millennium themes.** Drop a Millennium theme folder into your themes folder and it
  works: its CSS straight away, its scripts once you allow them. Stellar's own themes and
  plugins run alongside.
* **Always on.** Closing the window leaves Stellar running in the background, and it can
  start when you sign in, so Steam is themed from the moment it opens.
* **Live.** Save a theme file and every open Steam window updates in place.
* **Sandboxed.** Every plugin runs in its own isolated JavaScript world. Plugins can't see
  Steam's code, each other, or your cookies unless you explicitly grant it.

> [!NOTE]
> Stellar is an independent project built from scratch in Rust. It reads
> [Millennium](https://github.com/SteamClientHomebrew/Millennium)'s theme format
> (`skin.json`) but shares none of its code. Millennium *plugins*, which need Millennium's
> native backend, aren't supported.

## See it

<table>
  <tr>
    <td width="50%"><img src="docs/media/example-plain.webp" alt="A Steam-like library page with no theme"></td>
    <td width="50%"><img src="docs/media/example-nebula-snowfall.webp" alt="The same page with the Nebula, Snowfall and Glacier themes: a deep violet-blue grade with drifting snow"></td>
  </tr>
  <tr>
    <td align="center"><sub>Before</sub></td>
    <td align="center"><sub><b>Nebula + Snowfall + Glacier</b> and the Session Clock</sub></td>
  </tr>
  <tr>
    <td><img src="docs/media/example-command-palette.webp" alt="The Command Palette open over a blurred library, matching 'col' to Collections"></td>
    <td><img src="docs/media/example-notes-tuner.webp" alt="The Field Notes panel holding a note, and the Theme Tuner with sliders for Nebula tint and snow density"></td>
  </tr>
  <tr>
    <td align="center"><sub><b>Command Palette</b>: <kbd>Ctrl</kbd>+<kbd>K</kbd>, type, Enter</sub></td>
    <td align="center"><sub><b>Field Notes</b> and the <b>Theme Tuner</b></sub></td>
  </tr>
</table>

<details>
<summary><b>The looks:</b> Deep Space, OLED, Aurora, Synthwave, Sakura, Install Size and FACEIT Stats</summary>
<br>
<sub>These show each theme's colours and effects on a test page.</sub>
<br>
<table>
  <tr>
    <td><img src="docs/media/theme-deep-space.webp" alt="Deep Space: near-black with faint stars, rounded outlined panels and violet gradient buttons"></td>
    <td><img src="docs/media/theme-oled.webp" alt="OLED: true black surfaces with hairline borders and a white Play button"></td>
  </tr>
  <tr><td align="center"><sub><b>Deep Space</b></sub></td><td align="center"><sub><b>OLED</b></sub></td></tr>
  <tr>
    <td><img src="docs/media/theme-aurora.webp" alt="Aurora: green and violet light along the top of the window"></td>
    <td><img src="docs/media/theme-synthwave.webp" alt="Synthwave: a magenta glow, pink-to-orange Play button and a faint grid along the bottom"></td>
  </tr>
  <tr><td align="center"><sub><b>Aurora</b></sub></td><td align="center"><sub><b>Synthwave</b></sub></td></tr>
  <tr>
    <td><img src="docs/media/theme-sakura.webp" alt="Sakura: pink petals drifting over the library"></td>
    <td><img src="docs/media/example-install-size.webp" alt="Install Size: a 53.1 GB chip on a game banner, with a breakdown of game, DLC, Workshop and shader cache"></td>
  </tr>
  <tr><td align="center"><sub><b>Sakura</b></sub></td><td align="center"><sub><b>Install Size</b> on Deep Space</sub></td></tr>
  <tr>
    <td colspan="2"><img src="docs/media/example-faceit-stats.webp" alt="FACEIT Stats on a Steam Community profile: level 8, 2,145 Elo, 1,204 matches, 54% win rate, 1.21 K/D, 48% headshots and recent results"></td>
  </tr>
  <tr><td align="center" colspan="2"><sub><b>FACEIT Stats</b> on a Community profile</sub></td></tr>
</table>
</details>

<sub>Screenshots are of a Steam-like test page in Chromium, the same engine Steam's UI
runs on. See <a href="#status">Status</a>.</sub>

## Install

### Windows: the installer

Download **Stellar-Setup-*version*.exe** from the [latest release](https://github.com/ajay124679/Stellar/releases/latest)
and run it. You don't need Rust or anything else, and it installs just for you without
admin rights. Then open **Stellar** from the Start menu. It runs in its own window, with a
custom title bar that matches the panel, and a starter look already switched on.

**It keeps running in the background.** Closing the window leaves your themes on; open
Stellar from the Start menu to come back. **Quit Stellar** in **System → Background**
(or `stellar stop`) stops it and puts Steam back exactly as it was. Two installer options,
both on unless you untick them and both changeable later in **System → Background**:

* **Start Stellar when you sign in.** Starts it with no window, so Steam is themed as
  soon as it opens. It shows up in Task Manager's *Startup apps*.
* **Steam starts ready for Stellar.** Steam only lets Stellar in when its debugging is on,
  which normally takes the `-cef-enable-debugging` launch flag, so Stellar would have to
  restart Steam for you. With this on, Stellar adds an empty `.cef-enable-remote-debugging`
  file to Steam's folder. Steam checks for that file itself and turns debugging on however
  it's opened: its own autostart, a shortcut, or a game. None of Steam's own files change,
  and turning the option off (or uninstalling) deletes the file. Restart Steam once after
  turning it on.

With the option off, the window offers a button to start or restart Steam with debugging
whenever it's needed.

The installer isn't code-signed yet, so Windows SmartScreen may warn you. Choose
**More info → Run anyway**, or check the file against the release's `SHA256SUMS.txt`.
To remove Stellar, use **Settings → Apps**. Your themes are kept unless you choose
otherwise.

### Any OS: build from source

You need [Rust](https://rustup.rs) 1.88 or newer, and Steam.

```bash
git clone https://github.com/ajay124679/Stellar.git
```

```bash
cd Stellar && cargo install --path crates/stellar-cli
```

**1. Start Steam with debugging on.** Quit Steam completely first (from the tray icon,
not just the window). Then run:

```bash
stellar launch
```

That starts Steam with the `-cef-enable-debugging` launch flag. If Steam is already open,
`stellar launch --restart` closes it cleanly and reopens it (it asks first). Or run
`stellar steam-ready on` once, and Steam turns debugging on by itself however it starts
(see [above](#windows-the-installer); `off` undoes it). You can also add the flag yourself:

| OS | Command |
|---|---|
| Windows | `"C:\Program Files (x86)\Steam\steam.exe" -cef-enable-debugging` |
| macOS | `open -a Steam --args -cef-enable-debugging` |
| Linux | `steam -cef-enable-debugging` |

**2. Add the examples** and turn some on:

```bash
for d in examples/themes/* examples/plugins/*; do stellar add "$d"; done
```

```bash
stellar enable nebula snowfall command-palette field-notes theme-tuner
```

**3. Run Stellar.** `--panel --open` also opens the control panel in your browser:

```bash
stellar run --panel --open
```

Press <kbd>Ctrl</kbd>+<kbd>C</kbd> (or run `stellar stop`) to stop, and everything Stellar injected is removed.
If something doesn't connect, `stellar doctor` checks each step and says which one failed.

## What's included

Twenty-one examples, all tested end to end. Only FACEIT Stats uses the network, and none reads
cookies. Details are in the [catalogue](examples/README.md).

**Full themes.** Every look restyles all of Steam (colours, surfaces, corners, the selected
game, the Play button, menus and dialogs) on one shared base, **Stellar**, without
rearranging it: game names, buttons and lists stay where Steam puts them. Each look has its
own palette and atmosphere on top. Only one is on at a time: turning one on turns the others
off, and the app offers to restart Steam. They style Steam's readable class names only, so a
Steam update can at worst leave a part unstyled.

| Theme | What it does |
|---|---|
| **Stellar** | The base and starter look: calm graphite surfaces, a soft blue accent, rounded panels and a clear selection in your game list |
| **Afterglow** | A calm, warm dark with one violet accent, a violet pill Play button, rounder corners and soft amber light. Inspired by [Aika](https://github.com/hatewxb/Aika) (no Aika code) |
| **Glacier** | Deep navy panels, ice-blue accents, frosted scrollbars and visible focus rings |
| **Nebula** | Violet and blue panels with a soft deep-space colour grade over every window |
| **Deep Space** | Near-black with a faint starfield and a violet-blue accent |
| **Noir** | Fully monochrome, game art included |
| **OLED** | True black everywhere, hairline borders and slightly dimmed artwork |
| **Aurora** | Dark teal with slow green and violet aurora light across the top |
| **Synthwave** | Deep purple with a neon sunset glow, a faint horizon grid and a hot-pink Play button |
| **Snowfall** | Icy navy with two layers of drifting snow |
| **Sakura** | Dusky rose with cherry blossom petals drifting down |
| **SpaceTheme** | [SpaceTheme](https://github.com/SpaceTheme/Steam) by SpaceEnergy (MIT), ported as it is: a full layout redesign. It targets the Steam build it was made for, so on newer builds parts can misbehave until it's updated |

The animated effects (snow, petals, aurora) are pure CSS, click-through, and still when you
prefer reduced motion.

**Millennium themes work too.** Click **Open themes folder** in the Library and drag a
Millennium theme folder (one with a `skin.json`) in. It appears in the Library as a full theme, such as
[Aika](https://github.com/hatewxb/Aika) or another theme from Steambrew. Its CSS runs at
once. Its scripts run after you click **Allow scripts**, because they run inside Steam's own
JavaScript. Millennium *plugins* aren't supported: they need native backends and
Millennium's own APIs. See [Writing a theme](docs/THEMES.md#millennium-themes).

**Every theme reaches all of Steam**: every window, the login window, and the Store and
Community pages. There's also a startup screen in the main window while Steam loads.

**Add-ons** work on top of any full theme:

| Add-on | What it does |
|---|---|
| **Instant** | Turns off Steam's UI animations so it feels snappier |
| **System Type** | Uses your operating system's font everywhere |

**Plugins**

| Plugin | Shortcut | What it does |
|---|---|---|
| **Command Palette** | <kbd>Ctrl</kbd>/<kbd>⌘</kbd>+<kbd>K</kbd> | Fuzzy-search every button, tab and link in the window, then press Enter. Remembers your picks |
| **Field Notes** | <kbd>Alt</kbd>+<kbd>N</kbd> | A notes panel that saves as you type, with separate notes for each game |
| **FACEIT Stats** | none | On a Steam Community profile: the player's FACEIT CS2 level, Elo, win rate, K/D, headshots and recent results. Uses your own free FACEIT API key. Allow its `web` permission in the Library first. Inspired by [millennium-faceit-stats](https://github.com/alowave/millennium-faceit-stats) |
| **Install Size** | none | On a game's page: how much space it really takes (game, DLC, Workshop, shader cache) and which drive, in a pill on the game's banner. Inspired by [Size on Disk](https://github.com/k0d13/steam-size-on-disk) |
| **Theme Tuner** | <kbd>Alt</kbd>+<kbd>T</kbd> | Live sliders for every adjustable theme: tints, glows, stars, petals and snow |
| **Break Reminder** | none | A gentle nudge after 30, 45, 60 or 90 minutes. Resets after a real break |
| **Session Clock** | none | The time, and how long Steam has been open. Click to switch 12/24h |

## Make a theme in a minute

```bash
stellar new theme frost
```

That creates `frost/stellar.toml` and `frost/theme.css` in your Stellar folder:

| OS | Stellar folder |
|---|---|
| Windows | `%APPDATA%\Stellar` |
| macOS | `~/Library/Application Support/Stellar` |
| Linux | `~/.config/stellar` (or `$XDG_CONFIG_HOME/stellar`) |

Set `STELLAR_HOME` to use a different folder. Enable the theme, keep `stellar run`
running, and edit the CSS. Each save shows up in Steam immediately:

```bash
stellar enable frost
```

```css
/* frost/theme.css */
html[data-stellar-themes~="frost"] body {
  background: linear-gradient(180deg, #070b17, #0b1122);
}
::selection { background: rgb(159 216 255 / 0.3); }
```

`stellar.toml` decides which windows the CSS goes into (`main-window`, `friends-list`,
`big-picture` and so on). The [theme guide](docs/THEMES.md) covers targeting, design
tokens, layering effects, and writing CSS that survives Steam updates.

> **New to this?** [Make your own theme or plugin, and share it](docs/MAKE-AND-SHARE.md)
> walks you through it from scratch, all the way to publishing it on GitHub. Themes and
> plugins made by other people are listed in [COMMUNITY.md](COMMUNITY.md).

## Write a plugin

```bash
stellar new plugin hello
```

Plugins are plain JavaScript with a small SDK:

```js
stellar.onGamePageLoad(async ({ appId }) => {
  const visits = ((await stellar.storage.get(`visits:${appId}`)) || 0) + 1;
  await stellar.storage.set(`visits:${appId}`, visits);
  stellar.log.info(`game ${appId}, visit #${visits}`);
});

stellar.onUnload(() => { /* remove anything you added */ });
```

Hooks: `onLibraryLoad`, `onGamePageLoad`, `onNavigate`, `onUnload`. `storage` keeps up to
1 MiB of JSON per plugin, and `log` goes to the terminal and the panel. A plugin declares
what it needs in its manifest. Everything is enforced at runtime:

| Permission | Risk | Gives |
|---|---|---|
| `dom-read`, `dom-write` | normal | Read and change Steam's page |
| `storage` | normal | `stellar.storage` |
| `library` | normal | `stellar.steam`: installed games' sizes, read-only from Steam's library files |
| `network` | elevated | `fetch` and friends (blocked otherwise), and `stellar.net.get` |
| `cookies` | **sensitive** | `document.cookie`. **Blocked until you run `stellar grant`** |
| `main-world` | **sensitive** | Run alongside Steam's own JavaScript. **Blocked until granted** |
| `web` | **sensitive** | Run on the Steam Store/Community pages it names, where you're signed in; never sends requests from them. **Blocked until granted** |

`stellar inspect <id>` lists the APIs the code actually uses, alongside what it declares.
The full reference is the [plugin guide](docs/PLUGINS.md).

## The control panel

<table>
  <tr>
    <td width="72%"><img src="docs/media/panel-overview.webp" alt="The control panel overview: connection status, open Steam windows and a blocked plugin, with the ASCII galaxy"></td>
    <td width="28%"><img src="docs/media/panel-phone.webp" alt="The control panel at phone width"></td>
  </tr>
</table>

On Windows the panel is the Stellar app's window. Anywhere else, or if you prefer a
browser tab, `stellar run --panel` serves the same dashboard on `127.0.0.1`. It shows each Steam window
Stellar is attached to and what's applied there, and lets you turn packages on and off,
review permission requests and watch the live log. Its background is an ASCII galaxy,
modelled in Python and rendered on a canvas, plus snow. The panel is optional; the CLI
does everything:

| Command | |
|---|---|
| `stellar status` | Connection, Steam windows and installed packages |
| `stellar list` · `inspect <id>` | Packages, permissions and a review of their code |
| `stellar enable` · `disable <ids…>` | Saved to `config.toml` and applied live |
| `stellar grant` · `revoke <id> <perm>` | Sensitive permissions. Granting asks you to confirm |
| `stellar run [--panel]` | Inject, hot-reload, and clean up on exit |
| `stellar stop` | Stop a Stellar running in the background; it cleans Steam up first |
| `stellar steam-ready [on\|off]` · `startup [on\|off]` | Steam starting with debugging by itself; Stellar starting at sign-in (Windows) |
| `stellar add <dir>` · `new theme\|plugin <id>` | Install or create a package (a Millennium theme folder works too) |
| `stellar targets` | Every Steam page and how Stellar classifies it |
| `stellar inject-css '<css>'` | Quick experiments: one rule, live, until Ctrl-C |
| `stellar launch [--restart]` · `doctor` | Start (or restart) Steam with debugging, or diagnose the connection |

## How it works

```mermaid
flowchart LR
  subgraph you[" Your files "]
    T[themes/*.css]
    P[plugins/*.js]
  end
  subgraph stellar[" stellar run "]
    L["loader<br/>watch · validate · compile"]
    R["runtime<br/>permissions · storage · SDK"]
    C["core<br/>desired state → every window"]
  end
  subgraph steam[" Steam client (CEF) "]
    W["Library<br/>Friends list<br/>Big Picture<br/>Menus"]
  end
  T --> L --> C
  P --> R --> C
  C == "DevTools protocol<br/>127.0.0.1 only" ==> W
```

You never manage pages or reloads. The loader and runtime declare *what* should be
injected, and the core keeps every Steam window in line with that declaration. The same
mechanism covers first connect, new windows, navigation, hot reload, Steam restarts and
clean unloading.

| Crate | Job |
|---|---|
| `stellar-discovery` | Find Steam's process and debug port (OS only, no network) |
| `stellar-cdp` | A minimal, typed DevTools client: one socket, flattened sessions |
| `stellar-core` | Verify it's really Steam, classify windows, reconcile injections |
| `stellar-manifest` | The `stellar.toml` format and permissions |
| `stellar-loader` | Scan, watch and compile themes |
| `stellar-runtime` | Plugin sandbox, SDK, guards and storage |
| `stellar-cli` | The `stellar` binary, local API and embedded panel |
| `stellar-desktop` | `stellar-app`: the panel in its own window (WebView2 on Windows) |

Read more: [architecture](docs/ARCHITECTURE.md) and the decision records:
[a minimal CDP client](docs/adr/0001-cdp-client.md) (53 crates, against 151 for
chromiumoxide), [sandboxed JS plugins](docs/adr/0003-plugin-runtime.md),
[CLI first](docs/adr/0004-control-surface.md),
[the galaxy](docs/adr/0005-ascii-galaxy.md),
[the desktop app](docs/adr/0006-desktop-app.md) and
[running in the background](docs/adr/0007-background-and-steam-ready.md).

## Safety

Stellar sticks to the look and feel of the Steam client, and these limits are built in:

* **No Steam files changed.** It never modifies anything in Steam's folder. The one thing
  it can add there is the empty `.cef-enable-remote-debugging` file, and only if you turn
  on **Steam starts ready**; turning that off, or uninstalling, deletes it.
* **No Valve systems.** It never touches Valve's servers, the store, market, trading,
  achievements or matchmaking, or anything near anti-cheat. **It never attaches to the
  in-game overlay.** Plugins run on Steam's websites only when their manifest names them
  and you grant them the `web` permission (FACEIT Stats asks for it, for Community
  profiles), because those pages carry your login; even then they can't send requests
  from those pages, and no plugin request ever reaches Valve's servers.
* **No credentials.** Stellar never reads your login, tokens or cookies, and a plugin can
  only reach cookies if you grant it the `cookies` permission yourself.
* **Local, except where it says so.** It connects only to a debug endpoint on your own
  machine that proves it is Steam. The panel's API binds to `127.0.0.1` behind a per-run
  token, with protection against DNS rebinding and cross-site requests. Two things reach
  the internet: plugins you gave the `network` permission, and the **update check**, which
  asks GitHub for Stellar's latest release when the app starts, at most every six hours,
  and sends nothing else. Turn it off in **System → Updates**, or with
  `check-updates = false` in `config.toml`.

> [!WARNING]
> While Steam's debug port is open, **any program on your computer** can control Steam's
> UI through it. That is how Chromium's debug port works, not something Stellar adds.
> Only use it on a machine you trust, and close Steam normally when you're done. With
> **Steam starts ready** on, the port is open whenever Steam runs, not only while Stellar
> does: turn it off if other people's programs run on your PC.

To report a vulnerability, see [SECURITY.md](SECURITY.md).

### When Steam updates

Steam's window titles, routes and class names aren't a stable API, so Stellar treats them
as data, not code. You can override how windows are recognised in
`<stellar folder>/steam-profile.toml` without rebuilding. Windows it doesn't recognise
become `other` rather than causing errors. Packages record which Steam UI they were tested
against, so you get a warning when that changes.

## Status

| | |
|---|---|
| Connection, injection, reloads and restarts | ✅ End-to-end tests against real Chromium |
| Manifests, hot reload, theme switching | ✅ End-to-end tests |
| Plugin sandbox, SDK, permissions | ✅ End-to-end tests; the guards are mutation-tested |
| All 21 examples (14 themes, 7 plugins) | ✅ End-to-end test |
| CLI and local API | ✅ Integration tests against the real binary |
| Control panel | ✅ Playwright: routes, toggles, permission flow, phone layout, reduced motion |
| **A live Steam client** | ⚠️ **Not verified yet.** Steam's UI is Chromium, so the mechanics are the same, but Steam's exact window titles and routes still need confirming on a real install. That is why they're configurable |

If you try it on a real Steam client, a report of what `stellar targets` prints would
help a lot.

## FAQ

**Can this get me banned?** Stellar only changes the Steam client's own interface. It
never touches games, the in-game overlay, or Valve's servers, and that is the same
territory as other long-standing Steam UI mods. Valve doesn't publish rules on client
modding, though, so no one can promise anything. Use your own judgement.

**Can it replace Millennium?** For themes, yes: Stellar loads Millennium theme folders,
including their scripts once you allow them. Millennium plugins with native backends
aren't supported.

**Does it work alongside Millennium?** Both use the same debug port, so they can connect
at the same time. That combination hasn't been tested, and two sets of themes on the
same window may clash.

**How do I remove it?** Quit Stellar (**System → Quit Stellar**, or `stellar stop`).
Turn off **Steam starts ready** if you'd turned it on (`stellar steam-ready off`); the
uninstaller does that for you. Then there is nothing in Steam to restore. To remove Stellar itself, uninstall it from
**Settings → Apps** on Windows, or run `cargo uninstall stellar-cli` and delete your
Stellar folder.

**Why does it say I don't need Rust?** Rust is only used to *build* Stellar. The release is
an ordinary compiled program, and plugins are plain JavaScript, so running Stellar needs
nothing extra.

**Why Rust?** One small binary with no runtime to install, and a type-checked DevTools
client. Plugins are still plain JavaScript.

## Development

```bash
cargo test --workspace
```

The end-to-end tests launch headless Chromium. They find Playwright's browser,
`chromium` or `google-chrome`, or you can point `STELLAR_TEST_CHROME` at a browser.
Without one, they skip themselves. More checks:

```bash
cargo build -p stellar-cli && node tools/ui-check/panel-check.mjs
```

```bash
python tools/galaxy/galaxy.py
```

```bash
node tools/readme-media/render.mjs
```

The first command runs the control panel checks (needs Node and Playwright). The second
opens the galaxy preview (needs Python 3.10+, NumPy and Pygame); add
`--export panel/data/galaxy.sgal` to export the model. The third regenerates this page's
banner (needs ffmpeg). The visual identity is documented in
[design/DESIGN.md](design/DESIGN.md), and contribution guidelines are in
[CONTRIBUTING.md](CONTRIBUTING.md).

## License

Dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
Vendored panel assets keep their own licences: [GSAP](https://gsap.com/standard-license),
Lenis (MIT) and Geist (OFL). See [panel/vendor/NOTICE.md](panel/vendor/NOTICE.md).
The galaxy's ASCII technique was inspired by
[edwardjones7/ascii-art](https://github.com/edwardjones7/ascii-art); the galaxy itself is
original.

Stellar isn't affiliated with or endorsed by Valve. Steam is a trademark of Valve
Corporation.
