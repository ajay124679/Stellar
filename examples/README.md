# Example themes and plugins

Install one or all of them with `stellar add`:

```bash
for d in examples/themes/* examples/plugins/*; do stellar add "$d"; done
```

Then turn one on:

```bash
stellar enable nebula
```

## Themes

### Full themes

Every theme is a **full theme**: it redesigns all of Steam (layout, buttons and controls),
so only one is on at a time. Turning one on turns the others off, and the Stellar app
offers to restart Steam after a switch, since Steam only lays itself out again on a fresh
start.

They share one layout, [SpaceTheme](https://github.com/SpaceTheme/Steam) by SpaceEnergy
(MIT), ported by [`tools/ports/spacetheme.py`](../tools/ports/spacetheme.py) with every
option at its default and its icon font cut to the 106 glyphs it uses. Each other theme
says `extends = "spacetheme"`, so Stellar loads SpaceTheme's layout first and the theme's
own layer on top. The layer recolours the whole layout through SpaceTheme's palette
variables (`--st-background`, `--st-color-1…6`, `--st-accent-1`, …) and adds the theme's
effects. Keep SpaceTheme installed; without it a theme falls back to its own layer, and
`stellar inspect` says so.

| Theme | What it does | Its own layer |
|---|---|---|
| **SpaceTheme** | A dark, modular redesign with a reshaped sidebar, title bar, library home, game pages, buttons and friends list | The layout itself. Its JavaScript extras (grouped collections in the sidebar, the loading screen) aren't ported: they rewrite Steam's React components, which would need a sensitive `main-world` plugin |
| **Classic XP** | The glossy late-2000s Windows look: glass title bar and menu, glossy pill tabs with the current one glowing blue, round glass back and forward buttons, a glass bottom bar with an *Add a Game* pill, Vista-style buttons, a green Play button, white fields, Aero scrollbars and a light content area. Light by default; dark with Theme Tuner's *Classic XP style* switch | Light mode inverts every top-level element (`invert(1) hue-rotate(180deg)`) and turns pictures back; SpaceTheme's palette is written pre-inverted. The glass chrome, buttons and fields are turned back too and painted in true colours. No Microsoft or Valve artwork |
| **Afterglow** | A calm, warm dark with one violet accent, a violet pill Play button, rounder corners and soft amber light | Palette, Play button and a `screen`-blended warm glow. Inspired by [Aika](https://github.com/hatewxb/Aika); Aika has no licence, so none of its code is used |
| **Glacier** | Deep navy panels, ice-blue accents, frosted scrollbars, visible focus rings | Palette, scrollbars, selection and focus |
| **Nebula** | Violet and blue panels under a deep-space colour grade | Palette and a `soft-light` blend layer. Tint adjustable with Theme Tuner |
| **Deep Space** | Near-black with a faint starfield and a violet-blue accent | Palette and a `screen`-blended starfield that shows only on dark areas. Star brightness adjustable |
| **Noir** | Monochrome, artwork included | Grey palette and a `saturation` blend layer. Strength adjustable |
| **OLED** | True black, hairline borders, slightly dimmed artwork | Black palette and backgrounds set directly. Artwork brightness adjustable |
| **Aurora** | Dark teal with green and violet aurora light across the top | Palette and a 2×-wide `screen` layer moved by a compositor-only `transform`. Glow adjustable |
| **Synthwave** | Deep purple, a neon sunset, a faint horizon grid, cyan focus, a hot-pink Play button | Palette and a `screen` layer, where black is neutral, so the grid fades with a plain gradient. Glow adjustable |
| **Snowfall** | Icy navy with two layers of drifting snow | Palette and two compositor-only snow layers that loop seamlessly. Density adjustable |
| **Sakura** | Dusky rose with cherry blossom petals drifting down | Palette and two compositor-only petal layers. Density adjustable |

The animated effects are pure CSS, click-through, and still when you prefer reduced motion.

**When Steam updates.** SpaceTheme's layout reaches Steam's controls through its internal,
generated class names, which change with Steam updates; when SpaceTheme publishes a fix,
re-run the port script. Each theme's own layer uses only readable names and palette
variables. Every manifest declares `steam-profiles = ["steam-react-2023"]`, so Stellar
warns when it sees a different Steam UI generation.

| Classic XP | Classic XP, dark |
|---|---|
| ![Classic XP over a game page](../docs/media/theme-classic-xp.webp) | ![Classic XP's dark style](../docs/media/theme-classic-xp-dark.webp) |

| Deep Space | Sakura |
|---|---|
| ![Deep Space's colours and stars](../docs/media/theme-deep-space.webp) | ![Sakura's colours and petals](../docs/media/theme-sakura.webp) |

*These show each theme's colours and effects on a stand-in page. In Steam, each also brings
SpaceTheme's layout, which needs Steam's real interface to show; see
[SpaceTheme's own previews](https://github.com/SpaceTheme/Steam).*

### Add-ons

These aren't looks, so they stack on any full theme:

| Add-on | What it does | How |
|---|---|---|
| **Instant** | Removes UI transitions and animations so Steam feels snappier | Global duration override. Still fires `transitionend`. Also stills animated themes, by design |
| **System Type** | Your OS interface font everywhere | Global `font-family`. Monospace text left alone |

## Plugins

| Plugin | Shortcut | What it does | Permissions |
|---|---|---|---|
| **Command Palette** | `Ctrl+K` / `⌘K` | Fuzzy-search every button, tab and link in the current window and activate it from the keyboard. Remembers recent picks | dom-read, dom-write, storage |
| **Field Notes** | `Alt+N` | A notes panel. Each game page gets its own notes, and everything else shares a general page. Saved as you type | dom-write, storage |
| **Break Reminder** | — | A gentle nudge every 30, 45, 60 or 90 minutes in Steam (click to cycle). Counts across window reloads and resets after a real break | dom-write, storage |
| **Theme Tuner** | `Alt+T` | Live sliders for every adjustable theme: Nebula's tint, Noir's strength, snow and petal density, stars, glows, the XP tint and OLED artwork brightness. Only shows controls for active themes | dom-write, storage |
| **FACEIT Stats** | — | On a Steam Community profile, a card with the player's FACEIT CS2 level, Elo, matches, win rate, K/D, headshot rate and last five results. Add your own free key from [developers.faceit.com](https://developers.faceit.com/) in the card once. Reads the SteamID from the page and makes no requests to Steam; runs only on profile pages, never in the overlay. Inspired by [millennium-faceit-stats](https://github.com/alowave/millennium-faceit-stats) | dom-read, dom-write, storage, network |
| **Install Size** | — | On a game's page, a chip with the space the game really takes: Steam's own figure plus Workshop content and shader cache, with a breakdown (game, DLC, Workshop, shader cache) and the drive. Click to open the install folder. Hidden for games that aren't installed. Inspired by [Size on Disk](https://github.com/k0d13/steam-size-on-disk) | dom-write, library |
| **Session Clock** | — | Time and session length in the library corner. Click to switch 12/24h | dom-write, storage |

| | |
|---|---|
| ![Command Palette open over Nebula, searching for "col"](../docs/media/example-command-palette.webp) | ![Field Notes holding a note, with the Theme Tuner open at bottom left](../docs/media/example-notes-tuner.webp) |

![Install Size on a game page, with its breakdown open](../docs/media/example-install-size.webp)

![FACEIT Stats on a Steam Community profile](../docs/media/example-faceit-stats.webp)

None of them need sensitive permissions or read cookies. Only FACEIT Stats uses the
network, and only FACEIT's official API (`open.faceit.com`), through `stellar.net.get`. Install Size's
`library` permission is read-only: it reads Steam's own files on your disk
(`libraryfolders.vdf`, the game's `appmanifest`, Workshop manifests and the shader cache
folder), never talks to Steam or Valve's servers, and never sees a full path.

## Screen layout

Theme overlays sit at z-index `2147483640`–`2147483642` (Snowfall and Sakura, Noir,
Nebula and the other colour layers). Plugin
UI sits above them, so snow and tints never cover a panel. Each plugin keeps to its own
zone:

```
 ┌──────────────── palette (top centre) ────────────────┐
 │                                     [install size]   │
 │                                          ┌──────────┐│
 │                                          │  notes   ││
 │                                          │ (right)  ││
 │                                          └──────────┘│
 │ tuner (bottom left)   reminder (bottom centre)  clock│
 └──────────────────────────────────────────────────────┘
```

## Caveats

* Shortcuts are captured before Steam sees them. If Steam ever uses `Ctrl+K`, `Alt+N` or
  `Alt+T` for something you need, disable the plugin or change the key in its JS.
* Field Notes and the game-page features rely on Stellar's route table for Steam's
  library URLs, which hasn't been verified on a live client yet. Without it, notes stay on
  the general page.
* All of these are tested together in `crates/stellar-runtime/tests/e2e_examples.rs`,
  against a Chromium standing in for Steam, not against Steam itself.

## Make your own

Copy any of these as a starting point. [Make your own theme or plugin, and share it](../docs/MAKE-AND-SHARE.md)
covers the whole process, from the first line of CSS to publishing on GitHub. Community
packages are listed in [COMMUNITY.md](../COMMUNITY.md).
