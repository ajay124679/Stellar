# Example themes and plugins

All of these avoid Steam's generated class names, so Steam UI updates shouldn't break
them. Install one or all of them with `stellar add`:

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
| **Theme Tuner** | `Alt+T` | Live sliders for Nebula's tint, Noir's strength and Snowfall's density. Only shows controls for active themes | dom-write, storage |
| **Session Clock** | — | Time and session length in the library corner. Click to switch 12/24h | dom-write, storage |

| | |
|---|---|
| ![Command Palette open over Nebula, searching for "col"](../docs/media/example-command-palette.webp) | ![Field Notes holding a note, with the Theme Tuner open at bottom left](../docs/media/example-notes-tuner.webp) |

None of them need sensitive permissions, use the network, or read cookies.

## Screen layout

Theme overlays sit at z-index `2147483640`–`2147483642` (Snowfall, Noir, Nebula). Plugin
UI sits above them, so snow and tints never cover a panel. Each plugin keeps to its own
zone:

```
 ┌──────────────── palette (top centre) ────────────────┐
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
