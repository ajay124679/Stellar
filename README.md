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
  <a href="#quick-css">Quick CSS</a> ·
  <a href="#make-a-theme-in-a-minute">Make a theme</a> ·
  <a href="docs/MAKE-AND-SHARE.md">Share yours</a> ·
  <a href="#write-a-plugin">Write a plugin</a> ·
  <a href="#how-it-works">How it works</a> ·
  <a href="#safety">Safety</a> ·
  <a href="#faq">FAQ</a>
</p>

**Stellar is a fast, lightweight Steam theme changer written in Rust, and it runs
Millennium themes.** It connects to Steam's built-in Chromium through the DevTools protocol
and applies themes and plugins to every Steam window: the library, store, friends list,
Big Picture, menus and sign-in. Steam's own files are never changed, so a Steam update
can't break your install. Quit Stellar and Steam is exactly as it was.

* **Millennium themes, no Millennium needed.** Any Millennium theme works. Stellar reads
  `skin.json` the way Millennium does (patches, default patches, root colours, Store and
  Community styles, options) and runs a theme's scripts once you allow them.
  [How to install Millennium themes](docs/MILLENNIUM-THEMES.md).
* **A Workshop built in.** Search every theme in Millennium's catalogue inside Stellar,
  with previews, install counts and a link to each theme's source code. **Install** downloads
  it from its author's GitHub; **Update** appears when the author publishes a new version.
* **Theme settings.** A theme's own options (layouts, colours, sizes) open in a
  **Settings** dialog and restyle Steam as you change them.
* **Quick CSS.** Type a rule in Stellar and watch Steam change, on top of any theme.
  [The guide](#quick-css) has rules to copy.
* **A button inside Steam.** It sits in Steam's title bar and opens a small panel with your
  themes, their settings and your plugins, so you rarely need to leave Steam.
* **Fast and light.** One small native program beside Steam, not inside it: no DLL in
  Steam's process, no Python or Node runtime. Theme files are served once and cached, not
  copied into every window.
* **Always on.** Closing the window leaves Stellar running in the background, and it can
  start when you sign in. It notices Steam within about a second, so windows are themed as
  they open.
* **Plugins that ask first.** Thirteen come with Stellar (Command Palette, Library Tools, Playtime
  Stats, ProtonDB and more), and the Workshop lists reviewed ones by other people. Each runs
  in its own isolated JavaScript world, and can't use the internet, your cookies or Steam's
  own code unless you allow it.

> [!NOTE]
> Stellar is an independent project built from scratch in Rust. It reads
> [Millennium](https://github.com/SteamClientHomebrew/Millennium)'s theme format
> (`skin.json`) but shares none of its code. Millennium *plugins*, which need Millennium's
> native backend, aren't supported.

## See it

All three are real Steam with the [Aika](https://github.com/hatewxb/Aika) theme on.

<table>
  <tr>
    <td><img src="docs/media/example-faceit-stats.webp" alt="A Steam Community profile in the Aika theme, with the FACEIT Stats card in the right column: created April 13, 2004, no restrictions, 3,644 CS hours, then the FACEIT player flashed_ at level 6 with 60 matches, 1,304 Elo and a 1.26 K/D"></td>
  </tr>
  <tr><td align="center"><sub><b>FACEIT Stats</b> on a Community profile, in Aika</sub></td></tr>
  <tr>
    <td><img src="docs/media/example-install-size.webp" alt="Counter-Strike 2's library page in the Aika theme, with Install Size showing 86.6 GB and its breakdown: game 66.9 GB, DLC 2.0 GB, Workshop 17.8 GB, shader cache 101 KB"></td>
  </tr>
  <tr><td align="center"><sub><b>Install Size</b> on Counter-Strike 2's page in Aika: 86.6 GB, with Workshop content Steam leaves out</sub></td></tr>
  <tr>
    <td><img src="docs/media/example-command-palette.webp" alt="The Command Palette open over a blurred Steam library in the Aika theme, listing the buttons, tabs and links on Counter-Strike 2's page"></td>
  </tr>
  <tr><td align="center"><sub><b>Command Palette</b> over the library in Aika: <kbd>Ctrl</kbd>+<kbd>K</kbd>, type, Enter</sub></td></tr>
</table>

<sub>More themes: [SpaceTheme](https://github.com/SpaceTheme/Steam), or any theme on
[steambrew.app](https://steambrew.app/themes), from Stellar's Workshop.</sub>

## Install

### Windows: the installer

Download **Stellar-Setup-*version*.exe** from the [latest release](https://github.com/ajay124679/Stellar/releases/latest)
and run it. You don't need Rust or anything else, and it installs just for you without
admin rights. Then open **Stellar** from the Start menu. It runs in its own window, with a
custom title bar that matches the panel. The installer downloads Aika from its author's
GitHub and switches it on (SpaceTheme, if you're offline), with the Command Palette and
the Session Clock.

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

**2. Add a theme and the plugins**, and turn some on:

```bash
for d in examples/themes/* examples/plugins/*; do stellar add "$d"; done
```

```bash
stellar get aika
```

```bash
stellar enable aika command-palette field-notes
```

**3. Run Stellar.** `--panel --open` also opens the control panel in your browser:

```bash
stellar run --panel --open
```

Press <kbd>Ctrl</kbd>+<kbd>C</kbd> (or run `stellar stop`) to stop, and everything Stellar injected is removed.
If something doesn't connect, `stellar doctor` checks each step and says which one failed.

## What's included

**Themes: Millennium's.** Stellar's themes are Millennium themes, and it supports their
features: patches by window title or class, Millennium's default patches, root colours,
Store and Community styles, options at their defaults, and scripts once you allow them.
Only one theme is on at a time; switching offers to restart Steam.

| Theme | Where it comes from |
|---|---|
| **SpaceTheme** | [SpaceTheme/Steam](https://github.com/SpaceTheme/Steam) by SpaceEnergy (MIT). Comes with Stellar, unchanged |
| **Aika** | [hatewxb/Aika](https://github.com/hatewxb/Aika). Aika isn't licensed for redistribution, so Stellar never ships it: **Library → Get Aika** (or `stellar get aika`) downloads the author's latest release from GitHub onto your computer. The installer does this for you |

**More themes: the Workshop.** Every theme in Millennium's catalogue is a search away in
the panel's **Workshop** (or `stellar workshop <search>`): previews, descriptions, tags,
install counts and a link to the source code. **Install to Stellar** downloads a theme from
its author's GitHub repository (never from anywhere else) into your themes folder, and
**Update** shows on the theme, in the Library and on the Workshop icon when the author
publishes a new version. A theme from anywhere else works too: drag its folder into
**Library → Open themes folder**. Step by step:
**[How to install Millennium themes](docs/MILLENNIUM-THEMES.md)**.

**Theme settings.** Most Millennium themes come with options of their own (where the top
bar sits, colours, sizes). **Library → Settings** on a theme lists them, grouped as the
theme groups them, and Steam restyles as you change them. Your choices are saved in
`config.toml` and survive theme updates.

Millennium *plugins* aren't supported: they need Millennium's native backend.

**The button in Steam.** Stellar's icon in Steam's title bar opens a panel beside the page:
switch themes and plugins on and off, change a theme's settings and turn Quick CSS on or
off. **Open Stellar** brings up the full window. Don't want it? Switch it off in **System →
Show Stellar in Steam's title bar** (or `steam-button = false` in `config.toml`).

**More plugins: also in the Workshop.** **Workshop → Plugins** (or `stellar plugins
<search>`) lists plugins that were read before they were listed, each pinned to the exact
version that was reviewed. Before you install one that needs the internet or a sensitive
permission, Stellar shows what it asks for, and sensitive permissions stay blocked until you
allow them in **Trust**. If an update asks for something new, the plugin is switched off until
you switch it on again. **Add from GitHub…** installs any other plugin from its repository.
Those are marked *not reviewed*, so only add ones whose author you trust. Made one?
[Get it listed](docs/MAKE-AND-SHARE.md#6-get-it-listed).

<img src="docs/media/panel-plugins.webp" alt="The Workshop's Plugins tab: cards for ProtonDB, HowLongToBeat, Library Tools, Playtime Stats, Install Size and Command Palette, with their versions, the permissions worth knowing about, and Install buttons">

**Plugins that come with Stellar**

| Plugin | Shortcut | What it does |
|---|---|---|
| **Command Palette** | <kbd>Ctrl</kbd>/<kbd>⌘</kbd>+<kbd>K</kbd> | Fuzzy-search every button, tab and link in the window, then press Enter. Remembers your picks |
| **Field Notes** | <kbd>Alt</kbd>+<kbd>N</kbd> | A notes panel that saves as you type, with separate notes for each game |
| **FACEIT Stats** | none | On every Steam Community profile you open: when the account was made, its VAC, trade and limited-account restrictions, when they started CS2, their CS2 hours, and their FACEIT nickname, level, Elo, matches, K/D, headshots, ADR and win rate. No API key needed: releases include one. Allow its `web` permission in the Library first. Inspired by [millennium-faceit-stats](https://github.com/alowave/millennium-faceit-stats) |
| **Install Size** | none | On a game's page: how much space it really takes (game, DLC, Workshop, shader cache) and which drive, in a pill on the game's banner. Inspired by [Size on Disk](https://github.com/k0d13/steam-size-on-disk) |
| **Library Tools** | none | Hide games from your list and shelves, mark games with six colour tags you can rename, and roll the dice for what to play (installed, never played, or by tag). Only what this PC shows: Steam's own collections and your account aren't touched |
| **Playtime Stats** | none | Hours per day, week and month, and what you played most, in a pill on the library. Steam keeps only totals, so the history starts the day you turn it on. Stays on your PC |
| **ProtonDB** | none | On a game's page: how well it runs on Linux and Steam Deck, from [ProtonDB](https://www.protondb.com) |
| **Achievement Progress** | none | How far you are through a game's achievements, on its page, with your latest and the easiest left to get (hidden ones stay secret). On the library, the games you're closest to finishing. Read from what Steam already keeps on your PC: it can't unlock anything and sends nothing |
| **Refund Countdown** | none | On a game's page: how long you can still refund it, by [Steam's 14-day, 2-hour rule](https://store.steampowered.com/steam_refunds/): "9 days to refund, 1 h 12 m of play left". On the library, every game you could still refund, soonest first. It only counts: it never asks for a refund, and Steam decides each one |
| **Price History** | none | On a game's Store page: the lowest price it has ever had and when, and which shop is cheapest now. US prices from [CheapShark](https://www.cheapshark.com), which follows Steam and other official shops. Allow its `web` permission in the Library first |
| **HowLongToBeat** | none | On a game's page: how long the main story, extras and 100% take, from [HowLongToBeat](https://howlongtobeat.com). Games are matched through [Wikidata](https://www.wikidata.org/wiki/Property:P2816), so ones it doesn't list show nothing |
| **Break Reminder** | none | A gentle nudge after 30, 45, 60 or 90 minutes. Resets after a real break |
| **Session Clock** | none | The time, and how long Steam has been open. Click to switch 12/24h |

<img src="docs/media/example-price-history.webp" alt="Price History above the buy box on Cyberpunk 2077's Store page in the Aika theme: lowest ever $17.99 on 17 June 2026, best price now $17.99 at Steam and GOG, marked Lowest price ever, right now">
<p align="center"><sub><b>Price History</b> on a Store page, in Aika. Rendered on a copy of the real page, not in the Steam client</sub></p>

<img src="docs/media/example-refund-countdown.webp" alt="Refund Countdown in the Aika theme. On a game's page: 9 days and 1 hour 12 minutes of play left, with a button to Steam Support. On the library: four games still refundable, the first with 33 hours left, in amber">
<p align="center"><sub><b>Refund Countdown</b> on a game's page and on the library, in Aika. Rendered with made-up games, not in the Steam client</sub></p>

## Quick CSS

Quick CSS is for small changes of your own: hide a shelf, swap the font, round the covers.
It sits on top of whichever theme is on, so you can adjust a theme without editing its files,
and your changes survive the theme's updates.

<img src="docs/media/panel-quick-css.webp" alt="Stellar's Quick CSS editor with three rules: hide What's New, round the game covers, and fade the bottom bar until you point at it. Below it: Saved, and buttons to start with a ready-made rule">

### Start here

1. Open Stellar and choose **Quick CSS** (the `{ }` icon), or click Stellar's button in
   Steam's title bar and choose **Write some in Stellar**.
2. Pick what you're styling. **Steam** is Steam's own windows: the library, friends,
   settings and menus. **Store & Community** is Steam's websites. They're separate, so a rule
   in one never touches the other.
3. Click a rule next to **Start with**, or paste one from [below](#rules-to-copy).

There's no Save button. Steam changes as you type, and everything is saved as you go. Put the
two windows side by side to see it happen.

### Rules to copy

Each was tried on Steam's December 2026 styles, with Aika, SpaceTheme and no theme. These go
under **Steam**:

```css
/* Hide the news shelf at the top of the library */
.LibraryHomeWhatsNew { display: none !important; }

/* Rounder game covers */
.LibraryItemBox { border-radius: 12px; }

/* Any font installed on your PC */
body, button, input { font-family: "Segoe UI", sans-serif !important; }

/* Resize the names in the games list */
.GameListEntryName { font-size: 15px !important; }

/* A background of your own on the library's home page */
.LibraryHome { background: linear-gradient(#0d1b2a, #1b263b) !important; }

/* Fade the bottom bar until you point at it */
.BottomBar { opacity: 0.35; transition: opacity 0.2s; }
.BottomBar:hover { opacity: 1; }
```

This one goes under **Store & Community**:

```css
/* Hide the links at the bottom of Store pages */
#footer { display: none !important; }
```

### Recolour a whole theme with one line

Most themes keep their colours in variables. Change one and everything that uses it follows.
Aika's accent colour, for example:

```css
html { --aika-accent: #ffb35c !important; }
```

To find another theme's variables, open its folder (**Library → Open themes folder**) and
search its `.css` files for `:root`. Lines that start with `--` are the ones you can change.
Check **Library → Settings** on the theme first: it may already offer what you want.

### Find the name of anything in Steam

Steam's real class names are scrambled (`LSS0qxTFA50-`) and change when Steam updates.
Stellar translates readable names into them for you. Some useful ones:

| Name | What it is |
|---|---|
| `.SuperNav` | The bar with Store, Library and Community |
| `.LibraryHome` | The library's home page |
| `.LibraryHomeWhatsNew` | The news shelf on it |
| `.LibraryItemBox` | A game's cover |
| `.GameList`, `.GameListEntryName` | The games list, and a name in it |
| `.PlayButton` | The Play button on a game's page |
| `.BottomBar` | The bar along the bottom: downloads and friends |

For anything else, look at Steam with your browser's own tools. While Stellar is connected,
open `http://localhost:8080` in Chrome or Edge (the number at the top right of Stellar's
window, if yours differs), choose the page called **Steam**, and use the
inspector's arrow (top left) to point at something. Its `class` is what you style. A
scrambled name works too; it just stops matching after a Steam update, so prefer a readable
one when there is one. Themes are full of them: search a theme's CSS for the part
you're after.

### If a rule does nothing

* **Look under the editor.** It names the line of a missing bracket or a misspelt property.
  Click it to jump there.
* **Add `!important`** before the semicolon. Yours already comes last, but a theme's rule can
  still be more specific.
* **Check the tab.** Store pages need **Store & Community**, even inside Steam's window.
* **Did Steam just update?** A name can move or disappear. The rule then does nothing, and
  nothing else breaks.

### Undo, back up, share

**Use Quick CSS** switches all of it off and on again and keeps your text; so does the switch
in the panel inside Steam. If a rule hides something you need, that's the way back: Stellar's
own window is never affected by it.

Your rules live in two plain text files in your [Stellar folder](#make-a-theme-in-a-minute),
`quick.css` and `quick-web.css`. Edit them in VS Code or any other editor and Steam follows each
save. Copy them to back them up or move them to another PC.

> [!TIP]
> Only paste CSS you can read or whose author you trust. It can't run code, but it can hide
> or disguise parts of Steam and load images from other people's servers.

To share your rules with others, put them in a theme: they work there unchanged.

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
| `library` | normal | `stellar.steam`: your games, their sizes, playtime, achievements and purchase dates, read-only from Steam on this PC |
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
| `stellar workshop [search]` · `--install <owner/repo>` | Search Millennium's theme catalogue, and install or update a theme from its author's GitHub |
| `stellar plugins [search]` · `--look` · `--install <id>` | Search the plugin Workshop, see what a plugin asks for, and install or update it. `<owner/repo>` works for any plugin on GitHub |
| `stellar options <theme> [name value]` · `--reset` | A Millennium theme's settings: list them, change one, or put them back |
| `stellar remove <ids…>` | Take packages out of the library. Nothing is deleted: each folder moves to `backups/` |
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
[the desktop app](docs/adr/0006-desktop-app.md),
[running in the background](docs/adr/0007-background-and-steam-ready.md),
[the theme Workshop](docs/adr/0008-workshop.md),
[Quick CSS and the button in Steam](docs/adr/0009-quick-css-and-steam-button.md) and
[the plugin Workshop](docs/adr/0010-plugin-workshop.md).

## Safety

Stellar sticks to the look and feel of the Steam client, and these limits are built in:

* **No Steam files changed.** It never modifies anything in Steam's folder. The one thing
  it can add there is the empty `.cef-enable-remote-debugging` file, and only if you turn
  on **Steam starts ready**; turning that off, or uninstalling, deletes it.
* **No Valve systems.** It never touches the store, market, trading or matchmaking, or
  anything near anti-cheat, and acts as you on none of Valve's servers. **It never
  attaches to the in-game overlay.** Plugins run on Steam's websites only when their
  manifest names them and you grant them the `web` permission (FACEIT Stats asks for it,
  for Community profiles), because those pages carry your login; even then they can't
  send requests from those pages. The one plugin request Valve's servers ever see is a
  profile's public XML (FACEIT Stats reads the player's account age, restrictions, CS2
  hours and achievement dates there), made by Stellar without cookies, so Steam answers
  as it would anyone signed out.
* **No credentials.** Stellar never reads your login, tokens or cookies, and a plugin can
  only reach cookies if you grant it the `cookies` permission yourself.
* **Local, except where it says so.** It connects only to a debug endpoint on your own
  machine that proves it is Steam. The panel's API binds to `127.0.0.1` behind a per-run
  token, with protection against DNS rebinding and cross-site requests. Three things reach
  the internet: plugins you gave the `network` permission; the **Workshop**, which reads its
  lists and downloads what you install from GitHub and steambrew.app; and the **update
  check**, which asks GitHub for Stellar's latest release when the app starts, at most every
  six hours, and sends nothing else. Turn the update check off in **System → Updates**, or with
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
| SpaceTheme and the thirteen plugins | ✅ End-to-end tests, with ProtonDB, Wikidata, HowLongToBeat and CheapShark played by stand-ins. ProtonDB, Wikidata and CheapShark were also checked live, and Price History on copies of real Store pages; HowLongToBeat's own pages weren't. Price History, Achievement Progress and Refund Countdown are confirmed on Steam for Windows; Library Tools, Playtime Stats, ProtonDB and HowLongToBeat aren't yet |
| CLI and local API | ✅ Integration tests against the real binary |
| Quick CSS, the button in Steam | ✅ End-to-end tests, and tried on Steam's own stylesheet with Aika, SpaceTheme and no theme. The button is confirmed on Steam for Windows; Quick CSS isn't yet |
| Plugin Workshop | ✅ Tests, plus installs from the real GitHub |
| Control panel | ✅ Playwright: routes, toggles, permission flow, phone layout, reduced motion |
| **A live Steam client** | ✅ **Running on Steam for Windows** (the screenshots above): the main window and its top bar, the library, game pages and Community profiles in Steam's own browser, with a Millennium theme (Aika), the Command Palette, Install Size, FACEIT Stats, Achievement Progress, Refund Countdown and, on Store pages, Price History |
| Friends list, Big Picture, the sign-in and loading windows | ⚠️ Not yet confirmed on a live client. Their window titles and routes are configurable, so a Steam update that renames them is fixed in settings, not code |

If something doesn't show in your Steam, `stellar targets` lists the windows Stellar can
see and the panel's **Activity** tab says what each plugin did. Please include both in an
issue.

## FAQ

**Can this get me banned?** Stellar only changes the Steam client's own interface. It
never touches games or the in-game overlay, and never acts as you on Valve's servers
(the only request it makes there is a profile's public XML for FACEIT Stats, signed out),
which is the same
territory as other long-standing Steam UI mods. Valve doesn't publish rules on client
modding, though, so no one can promise anything. Use your own judgement.

**Can it replace Millennium?** For themes, yes: Stellar loads Millennium theme folders,
including their scripts once you allow them; see
[How to install Millennium themes](docs/MILLENNIUM-THEMES.md). Millennium plugins with
native backends aren't supported.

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
