# Writing a Stellar theme

A theme is a folder containing a `stellar.toml` and some CSS. Stellar injects the CSS into
the Steam windows you target, and re-applies it live whenever you save.

```bash
stellar new theme aurora
```

```bash
stellar enable aurora
```

```bash
stellar run
```

`stellar new` creates `<home>/themes/aurora/`, where `<home>` is shown by `stellar status`.
Leave `stellar run` going, edit `theme.css`, save, and watch Steam update.

## Manifest

```toml
manifest = 1
id = "aurora"                  # a-z, 0-9, '-'; 2–48 chars
kind = "theme"
name = "Aurora"
version = "0.1.0"              # semver
authors = ["You"]
description = "One line about what it changes."

[compat]
stellar = ">=1.0, <2"                     # advisory: warns, never refuses, if Stellar differs
steam-profiles = ["steam-react-2023"]     # Steam UI generation you tested against

[[inject]]
targets = ["main-window", "friends-list"]
css = ["library.css"]

[[inject]]                                # blocks can target different windows
targets = ["big-picture"]
css = ["big-picture.css"]
```

**Targets:** `main-window`, `friends-list`, `big-picture`, `menu`, `notifications`,
`shared-context`, `other`, `title:<exact window title>`, `url:<substring>`, `*` (every
Steam window). `web` (store and community pages) must be named explicitly. Stellar warns,
because those pages carry your login session. `overlay` is refused: Stellar never touches
the in-game overlay.

Themes cannot ship JavaScript. For behaviour, write a plugin.

## Conventions

* **Scope everything to your theme.** While a theme is active, `<html>` carries
  `data-stellar-themes="<id> …"`:

  ```css
  html[data-stellar-themes~="aurora"] body { … }
  ```

  Disabling then takes effect instantly and completely, and two themes can't fight over
  unscoped rules.
* **Use the design tokens.** All `--stellar-*` variables from
  [`design/tokens.css`](../design/tokens.css) are on `:root` while a theme is active
  (`var(--stellar-ice)`, `var(--stellar-radius-md)`, …). They're custom properties only,
  so injecting them changes nothing visible.
* **Don't depend on Steam's generated class names.** Names like `_3xKZ1Lm` change with
  every Steam update. Prefer, in order: element and structural selectors, ARIA roles and
  attributes (`[role="tablist"]`), stable-looking partial matches (`[class*="Library"]`),
  and only then exact classes. When you must use fragile selectors, say so in
  `description`. Then `stellar list` and the panel can warn users when the Steam profile
  changes.
* **Cascade order.** Stellar keeps its `<style>` elements last in `<head>`, even when
  Steam loads stylesheets later. That means equal-specificity rules from your theme win.
  Reach for `!important` only to beat Steam's inline styles. Cascade layers (`@layer`)
  make your rules *lose* to Steam's unlayered CSS, so avoid them.
* **Full-window overlays** (colour grades, particles) go on a fixed, `pointer-events: none`
  pseudo-element with a z-index between `2147483640` and `2147483642`. Plugin UIs sit
  above that range, so your overlay never covers a plugin's panel. The examples use
  `html::before` (Noir), `html::after` (Nebula) and `body::before/::after` (Snowfall), so
  they can coexist. Those are the only three slots that don't depend on Steam's markup, so
  whole-window looks share them: Deep Space, Afterglow, Aurora and Synthwave
  reuse `html::after`, and Sakura reuses Snowfall's. Two themes on the same slot don't
  break anything, but only one of them shows, so say in your description which slot you
  use.
* **Readable class names are the middle ground.** Steam also carries plain-English class
  names such as `DialogButton`, `TitleBar`, `PlayButton` and `LibraryItemBox` alongside
  its generated ones. They've been stable for years and community themes rely on them,
  but they're still internal. Put anything that needs them in a separate section of your
  stylesheet, so that if one is renamed the theme loses that touch and keeps the rest.
  The looks in `examples/themes` are written this way.
* **Make it tunable.** Read strengths from custom properties with a default
  (`opacity: var(--nebula-tint, 0.5)`). A plugin like Theme Tuner can then adjust the
  theme live, and the theme stays pure CSS.
* **Respect reduced motion.** Wrap any transition or animation in
  `@media (prefers-reduced-motion: no-preference)`.

## Full themes

A theme that redesigns all of Steam (moving the sidebar, reshaping buttons, rebuilding
the title bar) sets `exclusive = true` in `stellar.toml`:

```toml
exclusive = true   # a full theme: one at a time
```

* **One at a time.** Turning a full theme on turns any other full theme off. A config
  edited by hand to enable several applies only the last.
* **Restart after switching.** Steam only lays itself out again on a fresh start, so the
  Stellar app offers a restart after a switch.
* **No scoping needed.** A full theme can leave its rules unscoped, because only one is
  active and switching it off removes every rule it added.
* **Split it across files.** Stellar bundles each stylesheet when it loads the theme:
  relative `@import "./parts/nav.css";` is inlined, and `url(...)` of an image or font
  in your package becomes a `data:` URL. Nothing outside your package is read. A
  reference to a missing file is reported in `stellar inspect`, and left alone.
* **Expect upkeep.** Redesigning Steam's layout means targeting its generated class names.
  Say so in your description, and update the theme after Steam updates.

### Building on another theme

A full theme can build on another theme instead of copying it:

```toml
exclusive = true
extends = "stellar"   # load Stellar's base first, then mine
```

Stellar injects the base theme's stylesheets (with their own targets) before yours, so
your rules win ties. That's how Stellar's own looks share one base. Each look's own
stylesheet mostly sets the base's palette variables:

```css
html[data-stellar-themes~="frost"] {
  --sl-bg: #060a12;              /* the window */
  --sl-panel: #0b1220;           /* the game list, bars */
  --sl-surface: #0f1828;         /* inputs, cards */
  --sl-accent: #9fd8ff;          /* the selection, the current tab, primary buttons */
  --sl-play: linear-gradient(180deg, #8fd0ff, #3f8fd0);   /* the Play button */
  --sl-radius: 10px;
}
```

It's one level deep: the base can't itself extend another theme. If the base isn't
installed, `stellar inspect` says so and only your own CSS applies.

### Millennium themes

Stellar reads a Millennium theme folder as it is. If a folder in `themes/` has a
`skin.json` and no `stellar.toml`, Stellar builds the manifest in memory:

* **Patches apply the way Millennium applies them.** Each Steam window checks every
  patch: a pattern matching the window's title as a regular expression, or found within
  one of the classes on its `<html>` or `<body>` (`.ModalDialogPopup`), gets that patch's
  files; `^Steam$` also covers the games list window, and Store and Community pages match
  by address. Windows are checked again as Steam fills them in. A theme with
  `"UseDefaultPatches": true` gets Millennium's default patches too (`libraryroot.custom.css`
  for the main window, menus and dialogs, `friends.custom.css`, `bigpicture.custom.css`),
  except where it has its own patch for the same pattern. The in-game overlay is left out.
* **Readable class names on builds that only ship hashes.** Current Steam builds give the
  client's elements only hashed class names (`_3Z7VQ1IMk4E3HsHvrkLNgo`); Millennium themes
  are written against the readable ones (`.BottomBar`). Stellar reads the hash-to-name
  tables from Steam's own `steamui/*.js` (read only, never run) and adds the names the
  theme uses next to the hashes in Steam's windows while it's on, so its rules and its
  class-matched patches apply. If Steam changes the bundles' format, nothing is added.
* **If Steam's windows can't load them by URL**, Stellar notices (each window loads a
  tiny test stylesheet first) and puts the theme's CSS into the windows inline instead,
  as it does for other themes. It's heavier, and the theme's scripts can't run that way,
  so the activity log says so.
* **Files load by URL, as under Millennium.** Stellar answers
  `https://millennium.host/v1/themes/<folder>/…` (the address Millennium serves themes
  from) for the themes you have on, straight from their folder, over the debug connection;
  nothing listens on the network. Windows link stylesheets, fonts and images from there,
  so each file loads once and is cached, instead of being copied into every window, and
  `@import`s and relative URLs work unchanged. A theme's own name works as `<folder>` too.
  Store and Community pages still get the theme's `Steam-WebKit` CSS inline.
* **Options stay at their defaults.** Slider options become CSS variables in a generated
  `millennium-options.css`.
* **Colours and web pages come along.** `RootColors` and `Steam-WebKit` (the Store and
  Community pages) are included.
* **Scripts run once you allow them.** A theme's scripts run inside Steam's own JavaScript,
  so the theme declares `main-world` and they wait for **Allow scripts** in the Library or
  Trust (or `stellar grant <id> main-world`). Until then its CSS works on its own. They load
  as ES modules: relative imports and top-level `await` work, every `.js` file in the folder
  is available to import, and each entry runs once per window. Stellar's own themes stay
  CSS-only.

Nothing is written into the folder, so you can keep updating it from its author.
`stellar add <folder>` installs one the same way. Check the theme's licence before
sharing a copy of it: using a theme you downloaded is fine, but re-publishing one needs
its author's permission.

### Porting a Millennium theme

Many Millennium themes are mostly CSS, organised the way Stellar now bundles it.
[`tools/ports/spacetheme.py`](../tools/ports/spacetheme.py) is a worked example. It maps
the theme's `skin.json` patches (which window gets which CSS) onto Stellar targets, sets
options to their defaults, writes slider options as CSS variables, and trims the icon
font. Check the licence before porting: SpaceTheme is MIT, but a theme without a licence
can't be copied. JavaScript that changes Steam's React components needs a plugin with
the sensitive `main-world` permission.

## Transitions between themes

Stellar dispatches a `stellar:themechange` event on `document` with
`{ theme, active }` whenever a theme is applied or removed. The loader ships no animation
code. A plugin, or the page itself, can listen and animate:

```js
document.addEventListener('stellar:themechange', (e) => {
  // e.detail.theme, e.detail.active
});
```

## See also

* [`examples/themes/glacier`](../examples/themes/glacier): a selector-independent example.
* `stellar inspect <id>` shows how Stellar reads your manifest.
