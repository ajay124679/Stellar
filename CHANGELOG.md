# Changelog

Notable changes to Stellar. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and versions follow [Semantic Versioning](https://semver.org/).

## [1.7.0]

### Added

- **Refund Countdown**: how long you can still refund a game, on its library page, by Steam's
  14-day, 2-hour rule: "9 days to refund, 1 h 12 m of play left". It turns amber when little is
  left, starts the 14 days at release for games bought early, and goes away once a refund no
  longer fits the rule. On the library, every game you could still refund, soonest first. It
  only counts, and links to Steam Support: it never asks for a refund, and Steam decides each
  one.
- For plugin authors: `stellar.steam.purchase()`, `stellar.steam.recentPurchases()` and
  `stellar.steam.showSupport()`. See [docs/PLUGINS.md](docs/PLUGINS.md).

### Changed

- **The `library` permission now covers when you bought a game**, for plugins that use it.
  Still read-only and never sent anywhere by Stellar, with no price, payment or account name.
  Its description in the panel says so.

## [1.6.0]

### Added

- **Price History**: on a game's Store page, the lowest price it has ever had, when that was,
  and which shop is cheapest right now, above the buy box and in your theme's style. US prices
  from [CheapShark](https://www.cheapshark.com). Only the game's number is sent. It runs on
  Store pages, so allow its `web` permission in the Library first.
- **Achievement Progress**: how far you are through a game's achievements, on its page, with
  your latest and the easiest left. On the library, the games you're closest to finishing. It
  reads what Steam keeps on this PC, can't unlock anything, and sends nothing.
- For plugin authors: `stellar.steam.achievements()` and `stellar.steam.achievementProgress()`.
  See [docs/PLUGINS.md](docs/PLUGINS.md).

### Changed

- **The `library` permission now covers achievements** as well as sizes and playtime: which you
  have, and when you got them. Still read-only, from files on this PC, with no account name or
  SteamID. Its description in the panel says so.
- Requests Stellar makes for plugins say they come from `Stellar/<version>`, as public APIs ask,
  instead of from curl. They still say nothing about you.

### Fixed

- Themes sometimes loaded only in part when Stellar connected to a Steam that was already open,
  and stayed that way until Steam restarted. An open menu could ask for the theme's files before
  the window it belongs to was ready, and that put every window on a simpler fallback. All
  windows are now made ready first, and one that still can't load the files is tried again.
- Steam's buttons could stop working with a theme whose scripts are allowed. Aika's scripts hold
  back each page change to fade between pages, and one page change that failed left Steam's page
  covered and clicks going nowhere, even after quitting Stellar. A theme's scripts can no longer
  get between a click and the page it opens. Aika's fade between pages is off as a result.
  Restart Steam once after updating.

## [1.5.0]

### Added

- **Quick CSS**: write CSS in Stellar and Steam changes as you type, on top of any theme. One
  file for Steam's windows and one for the Store and Community, ready-made rules to start
  from, and mistakes pointed out by line. Steam's readable class names (`.BottomBar`) work in
  it. The [guide](README.md#quick-css) is in the README.
- **A Stellar button in Steam's title bar.** It opens a panel beside the page to switch themes
  and plugins, change a theme's settings and turn Quick CSS on or off. It takes the theme's
  colours. Switch it off in **System**, or with `steam-button = false`.
- **A plugin Workshop** (**Workshop → Plugins**, `stellar plugins`): reviewed plugins, each
  pinned to the version that was read, with their permissions shown before you install.
  **Add from GitHub…** installs any other plugin and marks it as not reviewed. Updates that ask
  for a new permission are switched off until you've seen it.

### Changed

- **Faster start.** Stellar notices Steam within about a second of it opening, where it could
  take several, so windows are themed as they appear.

### Fixed

- After Stellar crashed or was ended in Task Manager, plugins stayed dead in an open Steam
  until it restarted, even with Stellar running again. They now start afresh.
- `stellar add --force` (which the installer uses) no longer replaces a plugin you installed
  from somebody else, or a newer copy.

## [1.4.0]

### Added

- **ProtonDB**: how well a game runs on Linux and Steam Deck, as a pill on its page.
- **HowLongToBeat**: how long a game takes, as a pill on its page. Games are matched through
  Wikidata, and only the game's number is sent.
- **Library Tools**: hide games from the list, grids and shelves, mark games with colour tags
  you name yourself, and let a dice roll pick what to play. Only what this PC shows changes.
- **Playtime Stats**: hours over the past 7 days, 12 weeks and 12 months with the most-played
  games, counted from the day it's turned on and kept on this PC.
- For plugin authors: `stellar.ui.pill` and `stellar.ui.openLink`, `stellar.steam.games()` and
  `stellar.steam.showGame()`. See [docs/PLUGINS.md](docs/PLUGINS.md).

### Changed

- **Install Size** uses the shared pill: it takes the theme's colours and lines up with the
  other pills on the banner. It needs Stellar 1.4.
- **The `library` permission now covers playtime**: which games you have, and how long and when
  you played them, as well as their sizes. Still read-only, from files on this PC, with no
  account name or SteamID. Its description in the panel says so.

### Fixed

- `onLibraryLoad` fired on the Store, Community and Downloads too. It now means the library.

## [1.3.6]

### Fixed

- **Themes on an updated Steam whose folder still holds old files.** Steam can leave its
  old UI bundles next to the new ones after an update. Stellar read the class tables in
  those old files and skipped its own map, so the new client got no readable names and
  parts of a theme (such as Aika's top-bar icons) stayed off. Stellar now always uses its
  map together with whatever tables it finds.

## [1.3.5]

### Fixed

- **More of a theme reaches Steam's December 2026 client.** The class map now covers about
  10,300 of Steam's 10,700 classes (up from 9,600), and 891 of the 903 Steam class names
  Aika uses, including the Downloads page, the library's hover effects, Play button
  container and buttons. Matching now sees past more of the ways Steam's new build writes
  the same CSS: merged shorthands (`background`), `:after` for `::after`, reordered
  selectors and modules bundled twice.
- **No wrong names on plain classes.** Steam class names that were never hashed (such as
  `ModalOverlayBackground`) were sometimes mistaken for old hashes and mapped onto an
  unrelated element. Only the hashes listed in Steam's own old tables are mapped now.

## [1.3.4]

### Fixed

- **Themes on Steam's December 2026 client.** Steam's latest update rebuilt its UI with a
  new bundler (Vite/Rolldown): every class name changed to a short new hash
  (`LSS0qxTFA50-`) and the tables Stellar read the readable names from are gone, so
  Millennium themes such as Aika only reached the Store and Community pages while the top
  bar, library and bottom bar stayed stock. Stellar now ships a map from each new hash to
  its readable name (`BottomBar`, `OuterFrame`, `SuperNav`, …) and to its old hash, used
  automatically on these builds. It covers about 9,600 of Steam's classes, 95% of the
  Steam class names Aika uses. The map is made from Steam's public UI builds by
  `tools/steam-classes/build.py`; nothing is fetched at runtime.

## [1.3.3]

### Changed

- **FACEIT Stats 1.1.0: FACEIT stats for every player, no key needed.** Releases carry
  Stellar's own FACEIT API key (written in by the release build from the repository's
  `FACEIT_API_KEY` secret, never stored in the source), so every profile shows the
  player's FACEIT nickname, flag, level, matches, Elo and K/D, then headshots, ADR and win
  rate. A key you save under ⚙ still takes priority. If Stellar's key is refused or
  rate-limited, the card falls back to Leetify for players who use it; a build from source
  without the secret uses Leetify only.

## [1.3.2]

### Changed

- **FACEIT Stats 1.0.1 looks the part.** FACEIT's own level icons (the vector icons FACEIT's
  site draws) and arrow mark instead of drawn stand-ins; stats as three even tiles (value
  over label) that page with a click or Enter; a compact row when a player has no public
  FACEIT level, with a link to find them; the source and age moved into the footer's
  tooltip; visible keyboard focus on every control.
- **No Elo on the card.** Without a key there's no reliable source for it, so FACEIT Stats
  no longer shows one. Without a key the level comes from Leetify; with your own key the
  tiles are matches, K/D, win rate, headshots, ADR and best win streak.

## [1.3.1]

### Changed

- **FACEIT Stats 1.0.0: no API key, and a new card.** On a Community profile it now shows
  when the account was created, its restrictions (VAC, trade, limited account, each green
  or red), when the player started CS2 (their first CS2 achievement), their CS2 hours in
  total and over the last two weeks, and below that their FACEIT nickname, flag, level
  gauge, and Matches, Elo and K/D (click for headshots, ADR and win rate), with a link to
  detailed stats. Without a key, the FACEIT level and Elo come from Leetify's public API,
  for players who use Leetify; a FACEIT key (optional, under ⚙) covers every player.
  Inspired by alowave's millennium-faceit-stats; its embedded API key is not used.
- **`stellar.net.get` may read a Steam profile's public XML.** Plugins' requests still
  never go to Valve's servers, with one read-only exception: `steamcommunity.com/profiles/
  <id>/?xml=1` (or `/id/<name>/`), its `games/?tab=all&xml=1` and its `stats/CSGO/?xml=1`,
  with no header but `Accept`. Stellar has no cookies, so Steam answers as it would anyone
  signed out: only what the player has made public.
- **`stellar.net.get` follows redirects**, at most three, and checks each one by the same
  rules as the request (HTTPS, public address, Valve's servers refused but for the XML
  above). The API key or other headers go along only when the redirect stays on the same
  host.

## [1.3.0]

### Added

- **Remove a theme or plugin**: **Library → Remove…**, **Remove** in a theme's Workshop
  details, or `stellar remove <ids…>`. It comes off Steam at once. Nothing is deleted: the
  folder moves to `backups/themes` or `backups/plugins`, and `config.toml` forgets its
  settings and permissions.
- **`stellar doctor` has a Workshop section**: the saved catalogue, and which installed
  themes have updates (from the saved copy; the doctor doesn't go online).
- **`stellar options <theme> [name value]`** lists a Millennium theme's settings, changes
  one, or (`--reset`) puts them back, with the same checks as the panel.

### Changed

- **Downloads refuse hosts on this computer or the local network.** Workshop previews
  and themes, and Stellar's own updates, are now checked the way plugins' requests always
  were: a host whose address is private or local is refused, and the checked address is
  the one connected to. (A preview address in the catalogue could otherwise have pointed
  at something on your network.) A host that can't be looked up locally is still reached
  through your proxy, as before.
- The Workshop's preview cache stays under 200 MB; the oldest previews go first.
- On Windows, theme downloads are unpacked by Windows' own `tar.exe`, by its full path, so
  a `tar` placed earlier on PATH is never used (as Stellar already does for `curl`). The
  install tests now run on Windows too.
- Piping Stellar's output (`stellar list | head`) no longer ends with a panic message when
  the reader stops early.

### Fixed

- **Workshop updates that never cleared.** "Update" compared version strings as written,
  so `v1.0.2` against `1.0.2` (or a copy newer than the catalogue's) counted as an update.
  Versions are now compared as numbers, and the version the Workshop installed counts over
  the theme's own spelling of it.
- **Workshop themes without a `github` entry in their `skin.json`** showed as not
  installed; they're now recognised from what the Workshop installed.
- **Updating a theme in a folder with a space in its name** ("Aika Theme") failed.
- **Removing a theme unzipped one folder down** (`themes/Foo/Foo-main/`) failed.
- **The "Support Discord" link** in a theme's details pointed to a broken address.
- **A theme option whose default doesn't match its values exactly** ("yes" for "Yes")
  now uses the matching value, and one that names no value applies nothing, as under
  Millennium. A slider default written with its unit ("6px") is read as 6, not the minimum.
- **A page stylesheet loaded as `preload` and switched to `stylesheet`** could end up after
  the theme and win ties; Stellar's styles now notice the switch.
- Two requests for the same preview image at once could fail.
- **Dropdowns could still be cut off on a slow or busy PC.** Stellar grows a dropdown's
  window to fit a theme's bigger menu, measuring for half a second after it changes. A
  theme stylesheet or font that finished loading later than that was never measured. It
  now measures again whenever one finishes loading.
- **Keyboard use in the panel.** Dialogs now keep Tab inside them (the page behind is
  inert) and put focus back on what opened them when they close. Switching something on
  or off with the keyboard no longer loses your place, either while Stellar applies it or
  when the page redraws as Steam's state comes in.
- **Every theme in Millennium's catalogue now loads.** Checked against all 36 `skin.json`s
  in the catalogue:
  - A patch may name a list of files (`"TargetCss": ["a.css", "b.css"]`), as the
    Microsoft Office 2007 theme and Juxtematic do. Stellar read only single files, so those
    themes didn't load at all.
  - A theme made only of scripts (Steam Enhanced's client side), or only of options that
    are off by default, was refused as having "no stylesheets". It loads now, its scripts
    waiting for **Allow scripts** as usual.
  - Two different themes with the same name (forks, like the two Xbox 360 Blades) can be
    installed side by side: the second one's id adds its folder name.
  - Themes using Millennium's default patches no longer warn that a dozen scripts "can't
    run": the default script files are optional, and only ones the theme ships count.

## [1.2.0]

A Workshop for Millennium's themes, theme settings, and faster Store and Community pages.

### Added

- **Workshop.** A new page in the panel (and `stellar workshop [search]`) lists every theme
  in Millennium's catalogue: preview, author, description, tags, install count, version,
  last change, and links to its source code, its steambrew.app page and its support Discord.
  Search by name, author or tag, sort by popularity, last update or name, and filter to
  installed themes or ones with updates. **Install to Stellar** (or
  `stellar workshop --install owner/repo`) downloads a theme from its author's GitHub
  repository, the exact commit the catalogue lists, into your themes folder; **Switch on**
  turns it on. The catalogue comes from steambrew.app, or Millennium's theme list on GitHub
  when that's unreachable, and is kept for six hours. Previews are fetched by Stellar (only
  addresses the catalogue names, only real images) and cached, so the panel itself still
  loads nothing from the internet.
- **Theme updates.** When a theme's author publishes a new version, **Update** shows on the
  theme in the Workshop and in the Library, and the Workshop icon counts the updates
  waiting. Updating keeps the old copy in `backups/` and keeps your settings. Themes you
  installed by hand are recognised from the `github` entry in their `skin.json`.
- **Theme settings.** A Millennium theme's own options (its `skin.json` `Conditions`) open
  from **Library → Settings**: choices as buttons or a list, sliders for CSS variables,
  grouped by the theme's tabs and sections, with a mark on what you changed and **Reset to
  defaults**. Steam restyles as you change them. Choices are saved in `config.toml` under
  `[theme-options]`; only values the theme offers are accepted.

### Changed

- **FACEIT Stats 0.9.0 needs no API key.** On every Community profile it shows one-click
  links to the player's CS2 stats on csstats.gg and Leetify. (Both sites block programs
  from reading their pages, so Stellar links to them rather than scraping them.) Your own
  FACEIT key is optional and adds the FACEIT level, Elo and recent results on the profile.
- **Library → Ready-made themes** links to the Workshop instead of steambrew.app.

### Fixed

- **Store and Community pages load faster with a theme on.** Stellar keeps its styles after
  the page's own, and it used to move them back to the end every time a page added anything
  to `<head>`. Moving a `<style>` makes the browser parse it again, and the Store adds
  dozens of scripts while it loads. In a test page that adds 150 scripts under a 600 KB
  theme, that was 2.2 seconds of extra work; it's now under 0.1. Styles only move when
  another stylesheet lands after them.
- **FACEIT Stats only appeared on the first profile you opened.** Plugins ran when a page
  started, before it had a body, so opening another profile showed nothing. They now run
  once the page's document is ready, and a page that reloads gets everything it's missing.
- **A plugin could get stuck after you moved between pages quickly.** If a page navigated
  while Stellar was answering a plugin, Stellar took the old document vanishing for the
  window closing and stopped looking after that window, so the plugin's answer never came
  (FACEIT Stats stayed on "Loading…"). A document going away is now treated as part of
  navigating. FACEIT Stats also shows its csstats.gg and Leetify links before anything
  else loads.

## [1.1.0]

Stellar's themes are Millennium themes now.

### Changed

- **The bundled themes are gone; two Millennium themes take their place.** Stellar's own
  looks (Stellar, Afterglow, Aurora, Deep Space, Glacier, Nebula, Noir, OLED, Sakura,
  Snowfall, Synthwave), the Instant and System Type add-ons, the old SpaceTheme port and
  the Theme Tuner plugin that adjusted them are removed. Instead:
  - **SpaceTheme** ships as SpaceTheme publishes it for Millennium
    ([SpaceTheme/Steam](https://github.com/SpaceTheme/Steam), MIT, licence included), in
    `examples/themes/SpaceTheme`. Stellar runs it the way it runs any Millennium theme.
  - **Aika** ([hatewxb/Aika](https://github.com/hatewxb/Aika)) isn't licensed for
    redistribution, so it isn't shipped: Stellar downloads the author's latest release from
    GitHub onto your computer when you ask.
  - Every other theme comes from Millennium's theme store,
    [steambrew.app](https://steambrew.app/themes), or GitHub. A new guide,
    [How to install Millennium themes](docs/MILLENNIUM-THEMES.md), walks through it.
- The installer downloads Aika and switches it on, with the Command Palette and the Session
  Clock, on a first install (SpaceTheme instead if there's no internet). On an upgrade, the
  removed looks and Theme Tuner are switched off and moved to `backups/`, never deleted.

### Added

- **`stellar get [name]`** downloads a featured theme (Aika) from its author's GitHub: the
  `.zip` attached to its latest release, accepted only from that repository's own releases,
  unpacked by the system's own tool into a staging folder, checked to stay inside it, then
  moved into `themes/`. A copy it replaces is kept in `backups/`. Without a name it lists
  what it can get.
- **Library → Ready-made themes**: **Get Aika** (or **Update Aika**), and links to
  Millennium's theme store and the install guide.

## [1.0.7] (2026-11-30)

### Fixed

- **FACEIT Stats works in Steam.** Stellar never runs plugins on Steam's web pages (the
  Store and Community, where you're signed in), and in Steam a Community profile is one, so
  FACEIT Stats could never appear. (The tests served the profile from a local address,
  which hid this.) A new sensitive permission, **`web`**, lets a plugin run on the web
  pages its manifest names, and only those, once you allow it in the Library or with
  `stellar grant`. On those pages its in-page requests and cookie access stay blocked
  whatever else it's granted; its network access goes through `stellar.net.get`, which
  sends no cookies. FACEIT Stats (0.8.0) asks for it.
- **`stellar.net.get` refuses Steam's and Valve's servers** (steampowered.com,
  steamcommunity.com, their CDNs and chat), so no plugin request reaches them through
  Stellar.

## [1.0.6] (2026-11-30)

### Changed

- **Every Stellar look is rebuilt on a new base, Stellar.** The ten looks (Afterglow,
  Aurora, Deep Space, Glacier, Nebula, Noir, OLED, Sakura, Snowfall, Synthwave) used to
  extend the SpaceTheme port, whose layout targets generated class names from an older
  Steam build: on current builds parts of it hit the wrong elements (game names missing
  from the library list) and its mark showed in the corner. The new base, **Stellar**,
  restyles Steam without rearranging it (surfaces, colours, corners, the selected game,
  the current tab, the Play button, the top and bottom bars, menus, dialogs) using only
  Steam's readable class names, so a Steam update can at worst leave a part unstyled.
  Each look sets the base's palette variables (`--sl-*`) and keeps its own atmosphere
  (stars, aurora, petals, snow, glow) and Theme Tuner control, kept out of Steam's
  dropdown windows. The looks' old hard-wired touches on generated class names are gone.
- **Stellar** is the starter look on a new install, instead of SpaceTheme. SpaceTheme stays
  available, unchanged, as the original port.
- Readable class names (1.0.4) are added for every theme, not only Millennium ones.

## [1.0.5] (2026-11-30)

### Fixed

- **Plugins notice game pages in real Steam.** Steam's main window keeps one address
  (`about:blank?createflags=…`) whatever it shows, so plugins never heard that a game's page
  had opened: Install Size, Field Notes' per-game notes and anything else using
  `onGamePageLoad` stayed idle. Where the address doesn't say, the SDK now reads the page
  from the screen (a game's page shows its banner art, `…/apps/<id>/…library_hero…`, not a
  class name) and reports `steam://library/app/<id>` or `steam://library/home`.
- **Dropdowns no longer get cut off.** Steam sizes each dropdown window (the top menus, the
  Store/Library/Community dropdowns, context menus) to its content as it opens; a theme
  that makes menus bigger, arriving a moment later, left them clipped. While a theme is
  on, Stellar grows those windows to fit their content, up to the screen's edge, through
  Steam's own window call. It never shrinks a window, and measures the layout rather than
  Steam's class names.

### Changed

- **Install Size** (0.8.0): the pill now sits on the game's banner (found by its art, and
  it follows the page as it scrolls and resizes), hovering shows the breakdown and clicking
  keeps it open. It no longer opens the install folder. Its position can't be overridden
  by a theme's CSS.
- **Faster rescans.** Bundled stylesheets are cached until a file they were built from
  changes, so switching something on or off no longer re-encodes a theme's fonts and
  images: with Aika and every example installed, a rescan went from about 106 ms to 7 ms.
  Release builds use full link-time optimisation.

## [1.0.4] (2026-11-30)

### Fixed

- **Millennium themes style Steam's library, top bar, menus and dialogs again on current
  Steam builds.** Recent Steam builds (Windows too, not only Linux) put only hashed class
  names on the client's elements (`_3Z7VQ1IMk4E3HsHvrkLNgo`), while Millennium themes such
  as Aika are written against the readable ones (`.BottomBar`, `.TitleBarControls`). The
  theme's files loaded and its colours were set, but its rules matched nothing, so only the
  Store and Community pages (a separate kind of page) looked themed. Stellar now reads the
  hash-to-name tables from Steam's own `steamui` bundles on disk (read only, never run,
  nothing downloaded) and adds the readable names the theme uses next to the hashes in
  Steam's windows, including ones rendered later. Patches that match windows by class
  (`.ModalDialogPopup`, `.ContextMenuPopup`) use them too. Turning the theme off takes
  them away again. If a Steam update changes the bundles' format, nothing is added and
  nothing breaks; they're read again when Steam updates.

## [1.0.3] (2026-11-30)

### Fixed

- **Millennium themes didn't show on some Steam setups.** 1.0.2 links a theme's files from
  `https://millennium.host/…` and answers those requests per window. Chromium routes a
  window's requests through other paths too (a popup's go through the window that opened
  it), so on Steam some never reached Stellar and the theme stayed off. Stellar now also
  answers them for the whole browser, as Millennium does, and each window loads a tiny
  test stylesheet first: if any Steam window can't load served files, Millennium themes
  fall back to inline CSS (the pre-1.0.2 way), so they still show. The activity log says
  when that happens. Links that fail are retried a few times.
- **Patches match exactly as in Millennium**: the pattern against the window's title, or
  within the classes on its `<html>`/`<body>`, and `^Steam$` covers the games list window
  too. 1.0.2 looked for the selector anywhere in the page, so a main window showing a
  dialog took the dialog's stylesheet as well. Windows also watch only their title and
  those classes now, instead of every change on the page.
- **`"UseDefaultPatches"`** is honoured: themes that use it get Millennium's default patches
  (`libraryroot.custom.css` for the main window, menus and dialogs, `friends.custom.css`,
  `bigpicture.custom.css`), except where they have their own patch for the same pattern.
  They used to get almost nothing.

## [1.0.2] (2026-11-30)

### Fixed

- **Millennium themes are much lighter, and apply where Millennium applies them.** Stellar
  used to copy a Millennium theme's CSS into every Steam window, fonts and images
  included: Aika came to 4 to 11 MB of CSS per window, parsed again for every menu and
  dialog that opened, which slowed Steam down. Now Stellar answers the address Millennium
  serves themes from (`https://millennium.host/v1/themes/…`) itself, and each window links
  the files by URL, so the browser loads each once and caches it. Each window now carries
  about 6 KB of Stellar's own CSS instead.
- Patches now match windows as Millennium matches them: by window title or address, or by
  a selector the window contains (`.ModalDialogPopup`, `.ContextMenuPopup`,
  `.friendsui-container`), checked again as content arrives. Before, those became broad
  window kinds, so some windows got the wrong stylesheets (the sign-in CSS on every
  popup) and others missed theirs.
- Millennium themes' scripts load as ordinary ES modules from the same address, so
  anything that refers to the theme's own files by URL works, as under Millennium.

## [1.0.1] (2026-11-29)

### Added

- **Open themes folder** and **Open plugins folder** in the Library. They open Stellar's
  folder in Explorer, so you can drag a theme in, a Stellar or a Millennium one, and it
  shows up in the Library straight away, ready to switch on. If no file manager can be
  opened, the panel says where the folder is.

## [1.0.0] (2026-11-29)

Stellar 1.0: it runs in the background, starts with Windows, and Steam no longer needs
restarting for it. Together with 0.7.0 and 0.8.0 (never published as releases), this
is everything since 0.6.0.

### Added

- **Stellar keeps running after you close its window,** so your themes stay on. Open it
  from the Start menu to come back. **Quit Stellar** (System → Background) or
  `stellar stop` stops it, and it removes everything it added to Steam as it goes.
- **Start Stellar when you sign in** (installer option, on by default; also in
  System → Background and `stellar startup on|off`). It starts with no window
  (`stellar-app --background`), so Steam is themed as soon as it opens.
- **Steam starts ready for Stellar** (installer option, on by default; also in
  System → Background and `stellar steam-ready on|off`). Stellar adds an empty
  `.cef-enable-remote-debugging` file to Steam's folder, which Steam checks for itself, so
  debugging is on however Steam is opened (its autostart, a shortcut, a game) and Stellar
  never needs to restart it. None of Steam's own files change; turning it off, or
  uninstalling, deletes the file. Restart Steam once after turning it on. See
  [ADR-0007](docs/adr/0007-background-and-steam-ready.md).

### Changed

- The README now describes Stellar as what it is: a fast, lightweight Steam theme
  changer in Rust that runs Millennium themes.
- The installer stops a running Stellar with `stellar stop` before updating, so Steam is
  cleaned up properly.

### Removed

- **Classic XP.** Use a Millennium theme for that look instead. Updating switches it off
  and moves an installed copy to `%APPDATA%\Stellar\backups\themes`.

## [0.8.0]

### Added

- **Millennium themes' scripts run too, once you allow them.** A Millennium theme's CSS
  runs as soon as it's on. Its scripts (animations and extras, such as Aika's) wait for
  **Allow scripts** in the Library or Trust, with the same typed confirmation as a
  `main-world` plugin, because they run inside Steam's own JavaScript. They load as real
  ES modules: imports between files and top-level `await` work as in Millennium. Each
  runs once per window. Stellar's own themes stay CSS-only, and Millennium plugins
  aren't supported: they need native Lua backends and Millennium's own APIs.

### Fixed

- A dialog that opened while another was still closing, such as approving a theme's
  scripts and then being offered a Steam restart, could be hidden by the old one's close
  animation.

## [0.7.0] (2026-11-29)

### Fixed

- **Updating Stellar now updates its themes and plugins.** The installer used to skip
  bundled themes and plugins you already had, so an update left the old versions in your
  Stellar folder. That's why 0.5 and 0.6's new themes never appeared on an existing
  install. Updates now replace them. A copy that differs, such as one you edited, is
  kept in `%APPDATA%\Stellar\backups`. (`stellar add --force` does the same.)
- The Overview's "shaping N of M windows" counts only windows Stellar works in, not
  Store and Community pages that no theme targets.

### Added

- **Millennium themes work in Stellar.** Put a Millennium theme folder (with its
  `skin.json`) in Stellar's `themes` folder, or run `stellar add` on it. Stellar reads it
  as a full theme: each patch goes to the matching Steam windows, every option is at its
  default, and slider options become CSS variables. Its root colours and Store/Community
  styling come along. Its scripts don't run, because Stellar themes are CSS only, and the
  overlay is left out. Nothing is written into the folder. Tested with SpaceTheme and Aika.
- **Themes style the Store and Community pages** and the login window, as well as
  every Steam window.
- **A startup screen** in the main window while Steam builds itself: the theme's
  background with a spinner, then the interface fades in. It's pure CSS.
- **Each theme reshapes Steam's own controls**: its title bar, the current-tab
  indicator, the Play button's shape and colour, and corner rounding.
- `stellar targets --all` lists every target Steam exposes, including ones Stellar skips,
  with each one's type. It's for bug reports.
- Theme stylesheets merge `@font-face` rules that differ only in weight, so a variable
  font declared once per weight is inlined once.

## [0.6.0] (2026-11-29)

### Changed

- **Every theme is now a full theme** built on SpaceTheme's layout: Glacier, Nebula,
  Noir, Snowfall, Deep Space, Aurora, OLED, Synthwave, Sakura, Afterglow and Classic XP.
  Each keeps its own palette and effects on top of the redesigned layout. As full
  themes, only one is on at a time, and the app offers a Steam restart after a switch.
- **Classic XP** sits on SpaceTheme's layout too, with its glass chrome, buttons and
  light/dark modes on top.
- **Instant** and **System Type** are now add-ons. They aren't looks, so they stack on
  any full theme.
- The installer's starter look is SpaceTheme, the Command Palette and the Session Clock.
- **Stellar reaches every Steam window**, including any Steam reports on its debug port as
  a `webview` rather than a `page`, so themes apply everywhere Steam draws its interface.
  The in-game overlay stays off-limits.

### Added

- **`extends` in a theme's manifest.** `extends = "spacetheme"` makes Stellar load that
  theme's CSS first and this theme's own on top, so full themes share one layout instead
  of copying it. It's one level deep, and `stellar inspect` warns if the base isn't
  installed. Afterglow went from a 1 MB copy of SpaceTheme to one stylesheet.

## [0.5.0] (2026-11-29)

### Added

- **Full themes.** Themes that redesign all of Steam (its layout, buttons and controls,
  not just colours) are marked `exclusive = true`. Only one is on at a time: turning one
  on turns the others off, in the app, the CLI and the engine. After a switch the app
  offers to restart Steam, which is when Steam lays itself out again.
- **SpaceTheme**, ported: SpaceTheme for Steam by SpaceEnergy (MIT), with its own
  stylesheets, every option at its default, and its icon font cut from 1.4 MB to 22 KB.
  `tools/ports/spacetheme.py` refreshes the port when SpaceTheme updates for a new Steam.
  SpaceTheme's JavaScript extras aren't ported, because they rewrite Steam's React
  components.
- **Afterglow** is now a full theme: SpaceTheme's layout with its own warm, violet layer.
- **Classic XP** is now a full theme in the glossy style of the late-2000s Windows desktop.
  It has a glass title bar, pill tabs with the current one glowing blue, round glass back
  and forward buttons, a glass bottom bar, Vista-style buttons, a green Play button and a
  light content area, with a dark style in Theme Tuner.
- **Theme stylesheets are bundled** when a theme loads. Relative `@import`s are inlined,
  and the package's images and fonts become data URLs, so themes can be split across
  files. Reads never leave the package. A reference to a missing file is reported rather
  than fatal.

### Fixed

- **FACEIT Stats showed nothing in Steam.** Steam's built-in store and community browser
  can appear as `webview` targets, which Stellar skipped. Web views now count when they
  hold a remote page that a package names; the overlay stays refused. FACEIT Stats also
  now says in the Activity tab when it runs and why it shows no card.
- The file-watcher test no longer fails on macOS, which can deliver setup events late.

## [0.4.0] (2026-11-29)

### Added

- **Update notices.** When a newer Stellar is out, the app says so: a pill in the top
  bar, a card once per version, and a dialog with the release highlights. On Windows,
  **Install update** downloads the installer from the GitHub release, checks it against
  the release's `SHA256SUMS.txt`, and opens it; the installer closes Stellar while it
  updates. Elsewhere it links to the release. Stellar asks GitHub when the app starts, at
  most every six hours, and sends nothing else. Turn it off in **System → Updates**, which
  also has **Check now**, or with `check-updates = false` in `config.toml`.
- **Seven new looks**, all original CSS:
  - **Deep Space**: near-black space, a faint starfield, rounded modular panels and a
    violet-blue accent. Inspired by SpaceTheme.
  - **Afterglow**: a calm, warm dark with soft amber and rose light and one violet accent.
    Inspired by Aika. Aika has no licence, so none of its code is used.
  - **Classic XP**: Steam as it looked on Windows XP in 2004. A navy title bar, grey
    bevelled buttons, white lists and panels, a navy selection, blue block progress bars,
    chequered scrollbars and Tahoma. Light by default, with a dark style in Theme Tuner.
    No Microsoft artwork. Light mode inverts Steam's dark interface and turns pictures
    back, so it needs no class names.
  - **Aurora**, **OLED**, **Synthwave** and **Sakura**.

  Each has a window layer that needs no Steam class names and a component layer that uses
  only Steam's readable class names (`DialogButton`, `TitleBar`, `LibraryItemBox`, …). If
  Steam renames one, that touch stops applying and the rest keeps working. Every one is
  adjustable from Theme Tuner.
- **FACEIT Stats plugin.** On a Steam Community profile, a card with the player's
  FACEIT CS2 level, Elo, matches, win rate, K/D, headshot rate and last five results.
  It uses your own free FACEIT API key, entered once in the card, and talks only to
  FACEIT's official API. It reads the SteamID from the page, makes no requests to Steam,
  and never runs in the in-game overlay. Inspired by alowave's FACEIT stats plugin.
- **`stellar.net.get`**: HTTPS GET requests made by Stellar for plugins with the
  `network` permission, which work where Steam's pages block a plugin's own `fetch`.
  Stricter than page fetch: https only, public hosts only (resolved, checked and pinned,
  so no localhost or LAN), no cookies, no redirects, a few allowed headers, 1 MiB and
  10 s limits. It uses the system's `curl`, so Stellar carries no TLS stack.
- **Install Size plugin.** On a game's page, a chip shows how much space the game really
  takes: Steam's own figure plus Workshop content and shader cache, with a breakdown and
  the drive. Click it to open the install folder. Inspired by Size on Disk for Millennium.
- **The `library` permission and `stellar.steam`.** A read-only plugin API for installed
  games' sizes, read from Steam's own files on disk (`libraryfolders.vdf`, app manifests,
  Workshop manifests, the shader cache folder). It never contacts Steam or Valve's servers,
  and plugins get sizes, a drive and a folder name, never a full path. The host checks the
  permission, and `stellar inspect` flags `stellar.steam` used without it. Opening the
  install folder only works from a click or key press.

### Changed

- `url:` targets that reach Steam's websites (`steamcommunity.com`,
  `steampowered.com`) now get the same login-session warning as `web`.
- Every example is version 0.3.0, and Theme Tuner has controls for all ten adjustable
  themes.
- The examples' end-to-end test now covers all 20 packages. The new looks are each
  switched on alone, checked, and switched off, leaving the page as it was.

### Not included

- **Extendium** wasn't brought over. It runs Chrome Web Store extensions inside Steam's
  store and community pages, which carry your login session, so any extension would get
  that session, outside Stellar's permission model.

## [0.3.0] (2026-11-29)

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
