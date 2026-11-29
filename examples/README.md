# Example themes and plugins

None of these use Steam's generated class names (like `_3xKZ1`), which change with
Steam updates. Install one or all of them with `stellar add`:

```bash
for d in examples/themes/* examples/plugins/*; do stellar add "$d"; done
```

Then enable what you want:

```bash
stellar enable nebula
```

## Themes

| Theme | What it does | How |
|---|---|---|
| **Glacier** | Frosted scrollbars, icy selection, visible focus rings, ice accent | Element and pseudo-class selectors only |
| **Nebula** | A violet and blue deep-space colour grade over every window, with matching accents | A `soft-light` blend layer. Adjustable with Theme Tuner |
| **Noir** | Monochrome Steam, artwork included | A `saturation` blend layer. Adjustable with Theme Tuner |
| **Snowfall** | Two layers of drifting snow, click-through | Pure CSS, compositor-only `transform` animation that loops seamlessly. Still under reduced motion. Density adjustable with Theme Tuner |
| **Instant** | Removes UI transitions and animations so Steam feels snappier | Global duration override. Still fires `transitionend`. Also stills Snowfall, by design |
| **System Type** | Your OS interface font everywhere | Global `font-family`. Monospace text left alone |

They combine. Try Nebula + Snowfall + Glacier, or Noir + System Type.

### Looks

Whole-window styles, all version 0.3.0. Use one at a time, alongside any of the themes
above: Deep Space, Afterglow, Classic XP, Aurora and Synthwave each paint the same
full-window layer as Nebula (`html::after`), and Sakura uses the same layers as Snowfall,
so with two on, one wins.

| Look | What it does | How |
|---|---|---|
| **Deep Space** | Near-black space, a faint starfield, rounded modular panels and a violet-blue accent | A `screen`-blended starfield that shows only on dark areas, plus component styling. Star brightness adjustable with Theme Tuner. Inspired by [SpaceTheme](https://github.com/SpaceTheme/Steam) (MIT), original CSS |
| **Afterglow** | A calm warm dark: soft amber and rose light, rounded corners, one violet accent | A `screen`-blended warm glow, plus component styling. Adjustable. Inspired by [Aika](https://github.com/hatewxb/Aika); Aika has no licence, so no code was used |
| **Classic XP** | Steam as it looked on Windows XP in 2004: navy title bar, grey bevelled buttons, white lists and panels, navy selection, blue block progress bars, chequered scrollbars, Tahoma, dotted focus. Light by default; dark with Theme Tuner's *Classic XP style* switch | Light mode inverts every top-level element (`invert(1) hue-rotate(180deg)`) and turns pictures back, so it needs no class names; its palette is written pre-inverted. The title bar and progress bars are turned back too and painted in true colours. Dark mode has no filter. No Microsoft artwork |
| **Aurora** | Green and violet aurora light drifting across the top | A 2×-wide `screen` layer moved by a compositor-only `transform`. Still under reduced motion. Adjustable |
| **OLED** | True black surfaces, hairline borders, slightly dimmed artwork | Sets backgrounds directly (an overlay can't turn grey into black without dimming text). Artwork brightness adjustable |
| **Synthwave** | A neon sunset, a faint horizon grid along the bottom, cyan focus and neon buttons | A `screen` layer, where black is neutral, so the grid fades with a plain gradient. Adjustable |
| **Sakura** | Cherry blossom petals drifting down | Two compositor-only petal layers, like Snowfall. Still under reduced motion. Density adjustable |

**How they survive Steam updates.** Each look has two layers. The window layer (overlays,
accent, selection, focus, scrollbars) needs no Steam class names. The component layer
(rounded panels, buttons, title bar) uses Steam's *readable* class names: `DialogButton`,
`DialogButton.Primary`, `PlayButton`, `PlayBar`, `TitleBar`, `SuperNav`, `BottomBar`,
`LibraryItemBox`, `DesktopUI`, `DialogBody`, `ModalDialogPopup`, `ContextMenuPosition`,
`AppDetailsSectionContainer`, `DialogTextInputBase`. Those names have been stable for years
and are widely used by community themes, but they're still Steam internals. If Steam
renames one, that touch quietly stops applying and nothing breaks: the look degrades to its
window layer. Each manifest declares `steam-profiles = ["steam-react-2023"]`, so Stellar
warns when it sees a different Steam UI generation.

| Deep Space | Classic XP |
|---|---|
| ![Deep Space over a game page](../docs/media/theme-deep-space.webp) | ![Classic XP over a game page, in the light style](../docs/media/theme-classic-xp.webp) |
| **Afterglow** | **Sakura** |
| ![Afterglow over a game page](../docs/media/theme-afterglow.webp) | ![Sakura over a game page](../docs/media/theme-sakura.webp) |

| Nebula + Snowfall + Glacier | Noir |
|---|---|
| ![Nebula, Snowfall and Glacier over a library page](../docs/media/example-nebula-snowfall.webp) | ![Noir over a library page](../docs/media/example-noir.webp) |

*Shown on a stand-in library page, not real Steam.*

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
