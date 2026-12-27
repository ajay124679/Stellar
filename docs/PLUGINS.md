# Writing a Stellar plugin

A plugin is JavaScript that Stellar runs inside Steam's windows, in **its own isolated
world**. It sees and changes the same DOM as Steam, but Steam's JavaScript (and every other
plugin) is invisible to it, and it is invisible to them. See
[ADR-0003](adr/0003-plugin-runtime.md) for why.

```bash
stellar new plugin hello
```

```bash
stellar enable hello
```

```bash
stellar run
```

## Manifest

```toml
manifest = 1
id = "hello"
kind = "plugin"
name = "Hello"
version = "0.1.0"
permissions = ["dom-write", "storage"]

[[inject]]
targets = ["main-window"]
js = ["main.js"]
```

Each `js` file runs as `(function (stellar) { … })(sdk)` inside a `try`, so one failing
plugin can't break another.

## SDK

```js
stellar.id; stellar.version; stellar.permissions;
stellar.page            // { kind, title, url } of the window you're in

stellar.onLibraryLoad(({ url }) => {})          // library route shown
stellar.onGamePageLoad(({ appId, url }) => {})  // a game's library page
stellar.onNavigate(({ url, previous }) => {})   // any route change
stellar.onUnload(({ reason }) => {})            // disabled, updated, or Stellar stopping
stellar.addCleanup(() => {})                    // run on unload (timers, observers…)
```

Steam's main window keeps one address (`about:blank?createflags=…`) whatever it
shows. Where the address doesn't name the page, the SDK reads it from the screen: a
game's page shows its banner art (`…/apps/<id>/…library_hero…`), and the hooks get
`steam://library/app/<id>` as `url`. The rest of the library is known by its list of games
(`steam://library/home`), and the Store, Community and Downloads are `steam://other`. Match
`/app/<id>` in it rather than a full Steam path.

```js

await stellar.storage.get(key)                  // host-backed, per plugin (needs "storage")
await stellar.storage.set(key, jsonValue)
await stellar.storage.remove(key)
await stellar.storage.keys()

await stellar.steam.appSize(appId)              // installed size, or null (needs "library")
  // → { appId, name, folder, drive, totalBytes, gameBytes, dlcBytes,
  //     workshopBytes, shaderCacheBytes }
await stellar.steam.games()                     // null without Steam (needs "library")
  // → { account, games: [{ appId, name, installed, playtimeMinutes,
  //     recentMinutes, lastPlayed, cover }] }
await stellar.steam.achievements(appId)         // null when Steam has none stored (needs "library")
  // → { appId, unlocked, total, list: [{ id, name, description, hidden,
  //     unlocked, unlockedAt, percent }] }
await stellar.steam.achievementProgress()       // → [{ appId, unlocked, total }], every game counted
await stellar.steam.purchase(appId)             // null when Steam doesn't say (needs "library")
  // → { appId, name, purchasedAt, releasedAt, unreleased, playtimeMinutes, running, free }
await stellar.steam.recentPurchases()           // → [the same], bought or released in the last 30 days
stellar.steam.showSupport(appId)                // Steam Support's page about it; only from a click or key press
stellar.steam.showGame(appId)                   // its library page; only from a click or key press
await stellar.steam.openInstallFolder(appId)    // only from a click or key press; true if opened

await stellar.net.get(url, { headers })         // HTTPS GET made by Stellar (needs "network")
  // → { status, body }. Public https hosts only; Authorization, Accept and
  //   Accept-Language headers; no cookies; up to 3 redirects, each checked; 1 MiB, 10 s

const pill = stellar.ui.pill({ label, icon, order, css })   // see below (needs "dom-write")
stellar.ui.openLink('https://…')                // in the user's browser; only from a click or key press

stellar.log.info(…); stellar.log.warn(…); stellar.log.error(…)   // → `stellar run` and the panel
```

Every `on*` returns an unsubscribe function. Handlers registered after the page has loaded
still receive the current page once, so plugins behave the same whether they load before
or after Steam.

**`stellar.steam` is read-only and local.** Except for purchase dates (below), it reads the files Steam keeps on disk
(`libraryfolders.vdf`, each game's `appmanifest_<id>.acf`, Workshop manifests, and the
shader cache folder) and never talks to Steam or Valve's servers. It gives you sizes, a
drive letter and a folder *name*, never a full path, since paths can contain the user's
name. `totalBytes` is Steam's own size plus Workshop content and shader cache, which Steam
doesn't count.

**`stellar.steam.games()`** lists games that are installed or were ever played by the
signed-in account, without tools and redistributables. Playtime is in minutes and comes
from Steam's `localconfig.vdf`, which Steam updates when a game closes; `lastPlayed` is
Unix seconds (0 for never); `cover`, when Steam has it cached, loads from
`/assets/<cover>`. `account` is an opaque key for telling accounts on one PC apart, not a
SteamID. It's null when nobody is signed in.

**`stellar.steam.achievements()`** is read-only too: nothing in Stellar can unlock or reset an
achievement. `unlocked` and `total` are the counts Steam's own library page shows. `list` has
every achievement this PC has details for, which can be fewer than `total`; `unlockedAt` is
Unix seconds (0 when locked or unknown), and `percent` is the share of players who have it, or
null. Don't show the text of one that is `hidden` and still locked. Steam stores all this once
the game's library page has loaded, so ask again a few seconds after the first null. The files
aren't documented (`userdata/<account>/config/librarycache` and `appcache/stats`): if Steam
changes them, what can't be read is left out.

**`stellar.steam.purchase()`** is the one thing here that doesn't come from a file:
Steam has purchase dates in the memory of its library window, so Stellar asks that window with a fixed, read-only
script ([`purchases.js`](../crates/stellar-runtime/src/purchases.js)). Nothing is sent to
Valve, and there's no price, payment or receipt in the answer. `purchasedAt` is when the game
joined the account, in Unix seconds, so a key or a gift has one too. `releasedAt` is 0 when
Steam has no date, `unreleased` means it was bought ahead and can't be played yet, and `free`
is null when Steam hasn't said. Games borrowed through Steam Family, demos and soundtracks
are left out. The names it reads are Steam's own and undocumented: if an update changes them,
the answer is null, so treat null as "don't know".

**`stellar.ui.pill`** adds a small label to the row on a game's banner, or to the corner of
the library, next to other plugins' pills and in the theme's colours:

```js
const pill = stellar.ui.pill({
  label: 'My plugin',        // read out by screen readers
  icon: '<svg viewBox="0 0 16 16" …>',
  order: 50,                 // place in the row; low is rightmost
  css: '.card { width: 240px; }',
});
stellar.onGamePageLoad(({ appId }) => {
  pill.text('42 h', 'this month');           // a value, and a quieter aside
  pill.card.textContent = `App ${appId}`;    // the card: opens on hover, stays on a click
  pill.show();
});
```

It hides by itself on every page change, so call `show()` for the pages it belongs on. It
also has `hide()`, `close()` (the card), `fit()` (after changing the card's size while it's
open) and `onOpen`. In `css` you can use `--accent`, `--surface`, `--text`, `--muted`,
`--line` and `--fill`, and the classes `btn`, `btn primary` and `note`. A theme can set
`--stellar-accent`, `--stellar-surface`, `--stellar-text` and `--stellar-font`; Aika's and
SpaceTheme's own colours are picked up without that.

**Prefer `stellar.net.get` to `fetch` for APIs.** Steam's web pages can block a plugin's
own `fetch` (Content-Security-Policy), and most APIs don't allow cross-origin requests.
`stellar.net.get` is made by Stellar itself, with tighter rules than the page has: it
refuses anything but `https://` on a public host (so no `localhost`, debug port or LAN),
never sends cookies, says it comes from `Stellar/<version>`, and checks every redirect it follows (at most three) the same way. It uses the system's `curl` (built into
Windows 10 and later). Plugins that call it are flagged by `stellar inspect` unless they
declare `network`.

**When your code runs.** Once per document, when its HTML has been read
(`DOMContentLoaded`), so `document.body` and the page's own markup are there. A page
that loads anew (Steam's Store and Community pages do, on every link) runs your code
again on the new document. Within a single-page app, such as Steam's library, use
`onNavigate`.

**Clean up in `onUnload`.** Remove every element you added and stop every timer. On a hot
update Stellar unloads the old instance before running the new one, so a plugin that
cleans up properly never shows up twice.

**Lifecycle sources.** Stellar takes navigations from the DevTools protocol
(`frameNavigated`, `navigatedWithinDocument`) and from the page's Navigation API, then
de-duplicates them. The library and game-page routes come from a route table whose
default matches Steam's 2023+ client. That table is data, because Steam's internal
routes are not a stable API. The library and game-page routes are confirmed on Steam for
Windows.

## Building UI

* Put your UI in a shadow root on an element you append. Steam's CSS can't leak in, and
  yours can't leak out.
* Style it with a constructable stylesheet:

  ```js
  const sheet = new CSSStyleSheet();
  sheet.replaceSync(css);
  root.adoptedStyleSheets = [sheet];
  ```

  Unlike a `<style>` element, this isn't blocked by a page's `style-src` CSP.
* Use a z-index of `2147483643` or above for fixed panels, so theme overlays
  (`2147483640`–`2147483642`) stay underneath your UI.
* Call `stopPropagation()` on key events inside your inputs, so typing doesn't trigger
  Steam's shortcuts.

## Permissions

| Permission | Risk | Without it |
|---|---|---|
| `dom-read` | normal | Disclosure only (reading can't be blocked in-page) |
| `dom-write` | normal | `appendChild`, `innerHTML =`, `setAttribute`, … throw |
| `storage` | normal | `stellar.storage` rejects, in the page *and* in the host |
| `library` | normal | `stellar.steam` rejects, in the page *and* in the host |
| `network` | elevated | `fetch`, `XMLHttpRequest`, `WebSocket`, `EventSource`, `sendBeacon` throw, and `stellar.net.get` rejects in the page *and* in the host |
| `cookies` | **sensitive** | `document.cookie` throws |
| `main-world` | **sensitive** | The plugin runs isolated (the default) |
| `web` | **sensitive** | The plugin never runs on Steam's Store and Community pages. With it, it runs on the ones its `url:` targets name, and nowhere else on the web; in-page requests and cookies stay blocked there whatever else is granted (use `stellar.net.get`) |

* **Sensitive permissions block the plugin until the user grants them** with
  `stellar grant <id> <permission>` (which requires a typed confirmation) or in the panel.
  They're never silently allowed.
* **`stellar.net.get` never reaches Steam's or Valve's servers** (steampowered.com,
  steamcommunity.com, their CDNs, …), whatever the permissions, with one read-only
  exception: a Community profile's public XML (`https://steamcommunity.com/profiles/<id>/?xml=1`
  or `/id/<name>/?xml=1`, plus `games/?tab=all&xml=1` and `stats/CSGO/?xml=1`), with no
  header but `Accept`. No cookies go with it, so Steam answers as it would anyone signed
  out.
* **Steam's own `localStorage`, `sessionStorage` and `indexedDB` are never available** to
  plugins, whatever the permissions. Use `stellar.storage`.
* **`main-world` plugins** run inside Steam's JavaScript with no guards and no host
  channel (`stellar.storage` is unavailable). Use this only when you need Steam's internal
  APIs, and expect users to read your code first.
* `stellar inspect <id>` lists the APIs your code uses next to the permissions you declared.
  Fix any mismatches before you publish.

**What isolation does not do.** Plugins share the page's DOM, so a plugin that can write
to the DOM could leak data through, for example, an `<img src>`. The guards protect honest
plugins from mistakes and make their needs explicit. They don't contain a hostile plugin.
The real safeguard is a user who knows what they install, and the tooling above exists to
make that easy.

## Never

* No Valve server automation (store, market, trading, achievements, matchmaking).
  Stellar exists for UI customisation.
* No reading of credentials or session tokens, even with `cookies` granted, beyond what
  your feature visibly needs.
* No changes in the game overlay. Stellar never attaches to it.

## See also

* [`examples/plugins/session-clock`](../examples/plugins/session-clock): lifecycle,
  storage, a shadow-DOM UI and cleanup.
