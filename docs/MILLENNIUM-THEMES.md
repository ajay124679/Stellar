# Installing Millennium themes in Stellar

Stellar runs [Millennium](https://steambrew.app) themes. You don't need Millennium installed,
and you don't change anything in Steam's own folders. A theme is a folder with a `skin.json`
in it: put that folder in Stellar's themes folder and it shows up in the Library.

Two themes are ready out of the box:

* **SpaceTheme** ([SpaceTheme/Steam](https://github.com/SpaceTheme/Steam), MIT) comes with
  Stellar.
* **Aika** ([hatewxb/Aika](https://github.com/hatewxb/Aika)) downloads from its author's
  GitHub in one click: **Library → Ready-made themes → Get Aika**, or `stellar get aika`.
  The installer gets it for you the first time. Aika isn't licensed for redistribution, so
  Stellar never ships a copy; it fetches the author's own release, as you would by hand.

Every other Millennium theme installs by hand, in the five steps below.

## 1. Find a theme

* **[steambrew.app/themes](https://steambrew.app/themes)** is Millennium's official theme
  store. Every theme there has a page with screenshots and a link to its source.
* **GitHub.** Most themes live in a GitHub repository. Searching GitHub for
  `millennium steam theme` finds many more.

## 2. Download it

On the theme's GitHub page, either:

* open **Releases** (on the right) and download the `.zip` under the newest release, if
  there is one, or
* click **Code → Download ZIP**.

> Steambrew's **Copy Theme ID** button only works inside Millennium. With Stellar, download
> the theme's files instead.

## 3. Unzip it

Unzip the download. Inside you'll find the theme's folder: the one that has `skin.json`
directly inside it. Sometimes that's the top folder, and sometimes it's one level down (for
example `Aika-0.1.8.zip` contains an `Aika` folder).

## 4. Put it in Stellar's themes folder

1. Open Stellar, go to **Library**, and click **Open themes folder**.
2. Drag the theme's folder (the one with `skin.json` in it) into that window.

Stellar notices the new folder and the theme appears in the Library. From a terminal, the
same step is:

```bash
stellar add path/to/the-theme-folder
```

The themes folder is `%APPDATA%\Stellar\themes` on Windows, `~/.config/stellar/themes` on
Linux and `~/Library/Application Support/Stellar/themes` on macOS.

## 5. Switch it on

Turn the theme on with its switch in the Library (or `stellar enable <id>`; `stellar list`
shows the id). Millennium themes are full themes, so only one is on at a time, and Stellar
offers to restart Steam, because Steam only lays itself out again on a fresh start.

**If the theme has scripts** (animations and extras, like Aika's), its CSS works straight
away and its scripts wait for you: the Library shows **scripts off**, and **Allow scripts**
(or **Trust**) turns them on. They run inside Steam's own JavaScript, as they do under
Millennium, so only allow scripts from themes you trust.

## Updating a theme

Download the new version and drag its folder in again, replacing the old one. For Aika,
click **Update Aika** in the Library (or run `stellar get aika` again); the copy it replaces
is kept in `backups/`.

## What works

Stellar reads a theme's `skin.json` the way Millennium does:

| Millennium feature | In Stellar |
|---|---|
| `Patches` (which window gets which CSS and JS) | ✅ Matched by window title or by the classes on a window, exactly as Millennium matches them |
| `UseDefaultPatches` | ✅ Millennium's default patches (`libraryroot.custom.css`, `friends.custom.css`, …) |
| `RootColors` | ✅ |
| `Steam-WebKit` (Store and Community pages) | ✅ |
| `Conditions` (theme options) | ✅ At their defaults; slider options become CSS variables |
| Theme scripts (`TargetJs`) | ✅ Once you click **Allow scripts** |
| Files at `https://millennium.host/v1/themes/…` (fonts, images, imports) | ✅ Stellar serves them from the theme's folder |
| Readable class names (`.BottomBar`, `.TitleBarControls`) on Steam builds that only ship generated ones | ✅ Stellar adds them while the theme is on |
| The in-game overlay | ❌ Stellar never touches the overlay |
| Millennium *plugins* (Lua/Python backends) | ❌ They need Millennium itself |
| An options menu to change a theme's settings | ❌ Not yet: options stay at their defaults |

## If something looks wrong

* **The theme doesn't appear in the Library.** The folder you dragged in probably isn't the
  one with `skin.json` directly inside it. Open it and move the inner folder out.
* **Parts of Steam aren't themed.** Themes target the Steam build they were made for. If
  Steam updated since, wait for the theme to update, then download it again.
* **Still stuck?** `stellar inspect <id>` lists what the theme does and anything Stellar
  couldn't use, and Stellar's **Activity** page shows what happened as Steam's windows
  opened.

For writing your own theme, see [Writing a theme](THEMES.md).
