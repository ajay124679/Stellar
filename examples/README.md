# Ready-made theme and example plugins

Stellar's themes are [Millennium](https://steambrew.app) themes. One comes with Stellar,
one more downloads in a click, and any other Millennium theme works the same way.

Install the theme and plugins here with `stellar add`:

```bash
for d in examples/themes/* examples/plugins/*; do stellar add "$d"; done
```

Then turn some on:

```bash
stellar enable spacetheme-for-steam command-palette session-clock
```

## Themes

| Theme | Where it comes from |
|---|---|
| **SpaceTheme** (`themes/SpaceTheme`) | [SpaceTheme/Steam](https://github.com/SpaceTheme/Steam) by SpaceEnergy, MIT (its `LICENSE` is in the folder). Included exactly as published for Millennium: a dark, modular redesign of the whole client |
| **Aika** | [hatewxb/Aika](https://github.com/hatewxb/Aika). Not in this folder: Aika isn't licensed for redistribution. `stellar get aika` (or **Library → Get Aika**) downloads the author's latest release from GitHub onto your computer |

Every other theme comes from Millennium's theme store,
[steambrew.app/themes](https://steambrew.app/themes), or from GitHub:
**[How to install Millennium themes](../docs/MILLENNIUM-THEMES.md)**.

## Plugins

| Plugin | Shortcut | What it does | Permissions |
|---|---|---|---|
| **Command Palette** | `Ctrl+K` / `⌘K` | Fuzzy-search every button, tab and link in the current window and activate it from the keyboard. Remembers recent picks | dom-read, dom-write, storage |
| **Field Notes** | `Alt+N` | A notes panel. Each game page gets its own notes, and everything else shares a general page. Saved as you type | dom-write, storage |
| **Break Reminder** | — | A gentle nudge every 30, 45, 60 or 90 minutes in Steam (click to cycle). Counts across window reloads and resets after a real break | dom-write, storage |
| **FACEIT Stats** | — | On every Steam Community profile you open, a card with the account's age, its VAC, trade and limited-account restrictions, when the player started CS2, their CS2 hours, and their FACEIT nickname, level, matches, Elo and K/D (click for headshots, ADR and win rate). No key needed: Stellar's releases include a FACEIT key. Your own, from [developers.faceit.com](https://developers.faceit.com/), can be saved under ⚙ instead. If FACEIT can't be reached, the level comes from Leetify for players who use it. Runs only on profile pages, never in the overlay. Inspired by [millennium-faceit-stats](https://github.com/alowave/millennium-faceit-stats) | dom-read, dom-write, storage, network, **web** |
| **Install Size** | — | On a game's page, a pill with the space the game really takes: Steam's own figure plus Workshop content and shader cache, with a breakdown (game, DLC, Workshop, shader cache) and the drive. Hover for the breakdown, click to keep it open. Hidden for games that aren't installed. Inspired by [Size on Disk](https://github.com/k0d13/steam-size-on-disk) | dom-write, library |
| **Library Tools** | — | **On the library:** a dice roll picks a game (installed, never played, or by tag), and hidden games are listed, to peek at or bring back. **On a game's page:** give it one of six colour tags (rename them to suit) or hide it. Tags show as dots in the game list and on covers; hidden games leave the list, grids and shelves. It only changes what this PC shows, per Steam account: Steam's own collections and hidden games aren't touched | dom-read, dom-write, storage, library |
| **Playtime Stats** | — | Hours over the past 7 days, 12 weeks and 12 months, with a chart and the most-played games, plus all-time totals. Steam keeps one total per game, not a history, so this counts from the day you turn it on, looking every ten minutes while Steam is open. Time counts towards the day a game was last played | dom-write, storage, library |
| **Achievement Progress** | — | How far you are through a game's achievements, on its page, with your latest and the easiest left to get (hidden ones stay secret). On the library, the games you're closest to finishing. Click a game to open its page. Steam stores a game's achievements on this PC once you've opened its page, so a game you've never opened there may show nothing. It only reads those files: it can't unlock anything, and sends nothing | dom-write, library |
| **Price History** | — | On a game's Store page, above the buy box and in its style: the lowest price ever and when, the best price now and where, and every shop compared (a click opens it in your browser). Prices are [CheapShark's](https://www.cheapshark.com), in US dollars, and it says so when your Store uses another currency. Games it doesn't follow, like free ones, show nothing. Prices are kept for an hour. Runs only on `store.steampowered.com/app/` pages, never the cart or checkout | dom-read, dom-write, storage, network, **web** |
| **ProtonDB** | — | On a game's page, its [ProtonDB](https://www.protondb.com) rating for Linux and Steam Deck, with the recent trend, best result, number of reports and a link. Answers are kept for three days | dom-write, storage, network |
| **HowLongToBeat** | — | On a game's page, how long the main story takes, with extras and completionist times in the card. The site has no public API and its search is closed to programs, so the game is matched through [Wikidata](https://www.wikidata.org/wiki/Property:P2816) (about 40,000 Steam games) and its public page is read. Games Wikidata doesn't list show no pill; if the page can't be read, the pill links to it instead. Times are kept for a month | dom-write, storage, network |
| **Session Clock** | — | Time and session length in the library corner. Click to switch 12/24h | dom-write, storage |

![The Command Palette over the Steam library, in the Aika theme](../docs/media/example-command-palette.webp)

![Install Size on Counter-Strike 2's page, with its breakdown open, in the Aika theme](../docs/media/example-install-size.webp)

![FACEIT Stats on a Steam Community profile, in the Aika theme](../docs/media/example-faceit-stats.webp)

None of them read cookies. FACEIT Stats and Price History have a sensitive permission,
`web`, because they run on Community profiles and Store pages, where you're signed in: allow
it in the Library first. They can't send requests from those pages.

Four of them use the network, always through `stellar.net.get`, never with your cookies.
ProtonDB and HowLongToBeat send the number of the game whose page you open (to protondb.com,
and to Wikidata, then howlongtobeat.com) and nothing about you. Price History sends the number of the game whose Store page you open to
cheapshark.com. FACEIT Stats asks for the profile's public XML on Steam Community (what anyone signed out can see), FACEIT's official API (with Stellar's key, or yours), and Leetify's public API as a fallback. Only the SteamID is sent. 
The `library` permission (Install Size, Library Tools, Playtime Stats, Achievement Progress) is read-only: Stellar
reads Steam's own files on your disk (`libraryfolders.vdf`, `appmanifest` and Workshop
manifests, the shader cache folder, the app cache for names, your playtime in
`localconfig.vdf`, and achievements in `librarycache` and `appcache/stats`), never talks to Steam or Valve's servers, and gives plugins no full path
and no account name or SteamID.

## Screen layout

Plugin UI sits at the top of the stacking order (z-index `2147483644` and up), above
anything a theme draws. Each plugin keeps to its own zone:

```
 ┌──────────────── palette (top centre) ────────────────┐
 │          [tag] [achievements] [how long] [protondb] [size]  │
 │                                          ┌──────────┐│
 │                                          │  notes   ││
 │                                          │ (right)  ││
 │                                          └──────────┘│
 │                        [pick a game] [nearly done] [playtime] │
 │                       reminder (bottom centre)  clock│
 └──────────────────────────────────────────────────────┘
```

## Caveats

* Shortcuts are captured before Steam sees them. If Steam ever uses `Ctrl+K` or `Alt+N`
  for something you need, disable the plugin or change the key in its JS.
* Hidden games rely on how Steam draws its lists. If an update changes that, the games simply
  show again; what you hid and tagged is kept.
* When a game is hidden from a cover grid, the rest of its row closes up, but rows aren't
  refilled from the next one.
* Field Notes and the pills know a game's page by its banner art when Steam's address
  doesn't say (it never does in Steam's main window).
* All of these are tested together in `crates/stellar-runtime/tests/e2e_examples.rs`,
  against a Chromium standing in for Steam, not against Steam itself.

## Make your own

Copy a plugin here as a starting point. [Make your own theme or plugin, and share it](../docs/MAKE-AND-SHARE.md)
covers the whole process, from the first line of CSS to publishing on GitHub. Community
packages are listed in [COMMUNITY.md](../COMMUNITY.md).
