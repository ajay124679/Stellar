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

## The easy way: the Workshop

Every theme in Millennium's catalogue is in Stellar's **Workshop** (the grid icon in the
panel's rail):

1. **Search** by name, author or tag, or click a tag (`dark`, `minimal`, `glass`…). Sort by
   **Popular**, **Updated** or **A–Z**.
2. Click a theme for its preview, description, install count, last change and a
   **Source code** link to its GitHub repository.
3. Click **Install to Stellar**. Stellar downloads the theme from its author's GitHub
   repository (the exact version Millennium's catalogue lists) into your themes folder.
4. Click **Switch on**. If the theme has settings, **Settings** opens them.

From a terminal:

```bash
stellar workshop glass
```

```bash
stellar workshop --install owner/repo
```

The catalogue comes from [steambrew.app](https://steambrew.app/themes), Millennium's theme
store, or from Millennium's theme list on GitHub when steambrew.app can't be reached. Stellar
keeps a copy for six hours (**Refresh** fetches it again) and shows previews through itself,
so the panel never loads anything from the internet directly. It only ever downloads a
theme from the GitHub repository the catalogue names for it, and never runs anything
while installing: the theme's scripts still wait for **Allow scripts**.

How the Workshop works, and why it's safe to use: [ADR-0008](adr/0008-workshop.md).

Themes are made by their authors, not by Stellar or Millennium. Have a look at the source
before you allow a theme's scripts.

## By hand

A theme from anywhere else (a fork, a theme still in development, one you made) installs in
the five steps below.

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

One thing they can't do is replace the functions Steam uses to change pages. A script that did
could stop every button in Steam, so Stellar keeps Steam's own. Aika's fade between pages works
that way, so it doesn't play.

## Updating a theme

When the author of a theme in the Workshop publishes a new version, an **Update** button
shows on the theme in the Workshop and in the Library, and the Workshop icon counts the
updates waiting. Click it and Stellar replaces the theme with the new version; the copy it
replaces is kept in `backups/`, and your settings for it stay as they were. A theme you
installed by hand is recognised too, from the `github` entry in its `skin.json`.

For a theme from elsewhere, download the new version and drag its folder in again,
replacing the old one. For Aika, **Update Aika** in the Library (or `stellar get aika`)
works as well.

## Theme settings

Many themes have options: where the top bar sits, colours, corner sizes, which parts of
Steam to hide. **Library → Settings** on a theme lists them, grouped by the theme's own tabs
and sections:

* **Choices** are buttons (or a list, when there are many).
* **Sliders** set a CSS variable the theme reads.
* A dot marks a setting you've changed; **Reset to defaults** undoes them all.

Steam restyles as you change them, with no restart. Your choices are saved in `config.toml`
under `[theme-options]`, and only values the theme itself offers are accepted.

From a terminal, `stellar options <theme>` lists them, and these change one or put them all
back:

```bash
stellar options spacetheme-for-steam "What's New" Hide
```

```bash
stellar options spacetheme-for-steam --reset
```

## Removing a theme

**Library → expand the theme → Remove theme…** (or **Remove** in its Workshop details, or
`stellar remove <id>`). It comes off Steam straight away. Nothing is deleted: its folder
moves to Stellar's `backups/themes` folder, and its settings are forgotten. To put it back,
move the folder back into `themes/`.

## What works

Stellar reads a theme's `skin.json` the way Millennium does:

| Millennium feature | In Stellar |
|---|---|
| `Patches` (which window gets which CSS and JS) | ✅ Matched by window title or by the classes on a window, exactly as Millennium matches them |
| `UseDefaultPatches` | ✅ Millennium's default patches (`libraryroot.custom.css`, `friends.custom.css`, …) |
| `RootColors` | ✅ |
| `Steam-WebKit` (Store and Community pages) | ✅ |
| `Conditions` (theme options) | ✅ In **Library → Settings**, applied live; slider options become CSS variables |
| Theme scripts (`TargetJs`) | ✅ Once you click **Allow scripts** |
| Files at `https://millennium.host/v1/themes/…` (fonts, images, imports) | ✅ Stellar serves them from the theme's folder |
| Readable class names (`.BottomBar`, `.TitleBarControls`) on Steam builds that only ship generated ones | ✅ Stellar adds them while the theme is on |
| The in-game overlay | ❌ Stellar never touches the overlay |
| Millennium *plugins* (Lua/Python backends) | ❌ They need Millennium itself |

## If something looks wrong

* **The theme doesn't appear in the Library.** The folder you dragged in probably isn't the
  one with `skin.json` directly inside it. Open it and move the inner folder out.
* **Parts of Steam aren't themed.** Themes target the Steam build they were made for. If
  Steam updated since, wait for the theme to update, then download it again.
* **Still stuck?** `stellar inspect <id>` lists what the theme does and anything Stellar
  couldn't use, and Stellar's **Activity** page shows what happened as Steam's windows
  opened.

For writing your own theme, see [Writing a theme](THEMES.md).
