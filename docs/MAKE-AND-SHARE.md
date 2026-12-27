# Make your own theme or plugin, and share it

This guide takes you from nothing to a theme or plugin that anyone can install from your
GitHub. You don't need to know Rust. A theme is just CSS, and a plugin is just JavaScript.

* [Before you start](#before-you-start)
* [1. Make a theme](#1-make-a-theme)
* [2. Make a plugin](#2-make-a-plugin)
* [3. Check it before you share it](#3-check-it-before-you-share-it)
* [4. Put it on GitHub](#4-put-it-on-github)
* [5. How people install it](#5-how-people-install-it)
* [6. Get it listed](#6-get-it-listed)
* [Updating it later](#updating-it-later)

When you want the full reference, see [Writing a theme](THEMES.md) and
[Writing a plugin](PLUGINS.md).

## Before you start

You need:

* **Stellar**, installed with the [installer](../README.md#install). Leave
  **Add stellar to PATH** ticked so the `stellar` command works in a terminal.
* **A code editor.** [VS Code](https://code.visualstudio.com) is free and works well.
* **A [GitHub](https://github.com) account**, for sharing.

**Your Stellar folder** is where your themes and plugins live. In the Start menu, open
**Stellar → Themes and plugins folder**. Or go to it directly:

| OS | Stellar folder |
|---|---|
| Windows | `%APPDATA%\Stellar` |
| macOS | `~/Library/Application Support/Stellar` |
| Linux | `~/.config/stellar` |

Inside are `themes\` and `plugins\`, with one folder per package. Stellar watches these
folders, so anything you add or save shows up straight away.

## 1. Make a theme

### Create it

Pick a short id, using lowercase letters, numbers and dashes, such as `frost`. Then open a
terminal (Command Prompt or PowerShell) and run:

```bash
stellar new theme frost
```

That creates `themes\frost\` in your Stellar folder, containing two files:

* **`stellar.toml`** describes the package: its name, version, and which Steam windows the
  CSS goes into.
* **`theme.css`** holds your styles.

Open the Stellar app, go to **Library** and switch **frost** on. Then open Steam (the app's
**Start Steam** button does this). You'll see a faint outline around Steam's window. That's
your theme working.

### Edit it live

Open the `frost` folder in your editor and change `theme.css`. Every time you save, Steam
updates within a second, with no restart. Try:

```css
/* A glowing line along the top of the window */
html[data-stellar-themes~="frost"]::before {
  content: "";
  position: fixed;
  inset: 0 0 auto 0;
  height: 3px;
  background: linear-gradient(90deg, var(--stellar-ice), var(--stellar-nebula));
  z-index: 2147483640;
  pointer-events: none;
}

/* Icy text selection */
html[data-stellar-themes~="frost"] ::selection {
  background: rgb(159 216 255 / 0.3);
}
```

Start every rule with `html[data-stellar-themes~="frost"]`, using your own id. Stellar puts
that attribute on the page only while your theme is on. That means switching your theme off
removes it completely, and it never clashes with someone else's theme.

### Find what to style

Steam's interface is web pages, so you can inspect it like a website.

1. Make sure Steam was started with debugging. The Stellar app does this for you.
2. In Chrome or Edge, open **http://localhost:8080**. You'll see a list of Steam's windows:
   the library, friends list, menus and so on.
3. Click one to open the browser's developer tools for that window. Pick any element to see
   its HTML and CSS, and try out changes live.

`stellar targets` lists the same windows, along with the name Stellar gives each one, such
as `main-window` or `friends-list`. Those are the names you use in `targets` in your
`stellar.toml`.

### Make it survive Steam updates

Steam renames many of its CSS classes with every update. A class like `_3xKZ1Lm` will
probably be gone next month. Your theme lasts longest if you prefer, in this order:

1. element and structural selectors (`body`, `nav`, `button`, `:focus-visible`);
2. ARIA roles and attributes (`[role="tablist"]`, `[aria-selected="true"]`);
3. partial class matches that read like real words (`[class*="Library"]`);
4. exact generated class names, only as a last resort. If you use them, say so in your
   description.

Need more? The [theme reference](THEMES.md) covers design tokens like `var(--stellar-ice)`,
full-window effects, making your theme adjustable, and respecting reduced motion.
[SpaceTheme](../examples/themes/SpaceTheme), which comes with Stellar, is a complete
Millennium theme you can read through.

## 2. Make a plugin

Plugins are for *behaviour*: new panels, shortcuts and buttons. If you only want to change
how Steam looks, a theme is simpler and safer.

### Create it

```bash
stellar new plugin hello
```

That creates `plugins\hello\` with a `stellar.toml` and a `main.js`. Switch **hello** on in
the app's **Library**. A small "Hello from a Stellar plugin" label appears in Steam's
corner.

### How plugins work

Your JavaScript runs inside Steam's windows, but in its **own isolated world**. It can see
and change the page, but not Steam's own code or other plugins, and they can't see yours.
Stellar gives you a small `stellar` object:

```js
// React to Steam's pages
stellar.onLibraryLoad(({ url }) => { /* the library is showing */ });
stellar.onGamePageLoad(({ appId }) => { /* a game's page opened */ });
stellar.onNavigate(({ url }) => { /* any page change */ });

// Remember things between sessions (needs the "storage" permission)
await stellar.storage.set('count', 3);
const count = await stellar.storage.get('count');

// Messages appear in the app's Activity tab
stellar.log.info('hello from my plugin');

// Always clean up after yourself
stellar.onUnload(() => myPanel.remove());
```

Two rules make a good plugin:

* **Clean up in `onUnload`.** Remove every element you added, and stop every timer.
  Stellar reloads your plugin each time you save, and switching it off should leave Steam
  exactly as it was.
* **Ask only for the permissions you use.** List them in `stellar.toml`:

  | Permission | What it allows |
  |---|---|
  | `dom-read`, `dom-write` | Reading and changing the page |
  | `storage` | `stellar.storage` |
  | `library` | `stellar.steam`: your games, their sizes, playtime, achievements and purchase dates |
  | `network` | Talking to the internet, with `fetch` or `stellar.net.get`. Users will see this. |
  | `cookies`, `main-world` | **Sensitive.** Blocked until the user approves it. Avoid these unless you truly need them. |

For building your own panels (shadow roots, keeping Steam's CSS out, z-index), see
[Building UI](PLUGINS.md#building-ui). The example plugins in
[`examples/plugins`](../examples/plugins) are real, complete plugins: Session Clock is the
simplest place to start, and Field Notes shows a full panel.

### When something goes wrong

* **The app's Activity tab** shows your `stellar.log` messages and any errors your plugin
  throws.
* **The app's System tab** lists packages that failed to load, and why. A typo in
  `stellar.toml` shows up here.
* In a terminal, `stellar inspect hello` shows what Stellar thinks of your package.

## 3. Check it before you share it

Run through this list before you publish:

- [ ] **Switch it off and on again.** Steam should look exactly as it did before, with
      nothing left behind.
- [ ] **Run `stellar inspect <id>`.** For plugins, it compares the APIs your code actually
      uses with the permissions you declared. Fix anything it flags.
- [ ] **Fill in `stellar.toml`:** a clear `name`, a one-line `description`, your name in
      `authors`, and a `license`, for example `license = "MIT"`.
- [ ] **Try it alongside the built-in plugins** (Command Palette, Session Clock, Install
      Size) to check nothing clashes.
- [ ] **Keep it legitimate.** No automating Valve's servers (store, market, trading,
      achievements, matchmaking), nothing near anti-cheat, nothing in the in-game overlay,
      and never read logins, tokens or cookies. Stellar is for customising Steam's
      interface. Packages that break these rules won't be listed.

## 4. Put it on GitHub

### One package per repository

Put your package's files at the **top level** of the repository, next to `stellar.toml`.
Don't put them in a subfolder. Then everything a user downloads *is* the package:

```
stellar-theme-frost/        ← your repository
├── stellar.toml
├── theme.css
├── README.md               ← what it does, plus a screenshot
├── LICENSE
└── screenshot.png
```

The README, licence and screenshot don't affect anything. Stellar only reads the files
your `stellar.toml` lists.

### Step by step

1. **Create a repository** on GitHub. Name it `stellar-theme-<id>` or `stellar-plugin-<id>`
   so people can find it, and make it public.
2. **Upload your files.** The simplest way is **Add file → Upload files** on the
   repository page: drag in everything from your package folder. If you use git or GitHub
   Desktop, commit the folder's contents as usual.
3. **Write a README.** Include a screenshot, one sentence on what it does, which
   permissions a plugin uses and why, and the install steps from
   [section 5](#5-how-people-install-it).
4. **Choose a licence.** Under **Add file → Create new file**, type `LICENSE`, then pick a
   template. MIT is a common, permissive choice.
5. **Add topics** so people can find it. Click ⚙ next to **About** on the repository page
   and add `stellar-theme` or `stellar-plugin`, plus `steam`. Everything tagged that way
   appears at [github.com/topics/stellar-theme](https://github.com/topics/stellar-theme)
   and [github.com/topics/stellar-plugin](https://github.com/topics/stellar-plugin).
6. **Make a release** (optional, but tidy). Under **Releases → Draft a new release**, tag
   it with your `stellar.toml` version, for example `v1.0.0`.

## 5. How people install it

For a plugin, one line in your README is enough:

> In Stellar, open **Workshop → Plugins → Add from GitHub…** and paste this page's address.

For a theme, or to install by hand, copy this into your README, replacing the names:

> **Install**
>
> 1. On this page, click **Code → Download ZIP**, and unzip it.
> 2. In the Start menu, open **Stellar → Themes and plugins folder**.
> 3. Move the unzipped folder into **`themes`** (for a theme) or **`plugins`** (for a
>    plugin).
> 4. In the Stellar app, open **Library** and switch it on.
>
> Or, from a terminal:
>
> ```bash
> git clone https://github.com/you/stellar-theme-frost
> ```
>
> ```bash
> stellar add stellar-theme-frost
> ```

Either way works. The folder's name doesn't matter, because Stellar reads the id from
`stellar.toml`. Stellar also handles the extra folder that Windows' **Extract All** creates,
such as `frost-main\frost-main\`.

**If you're installing someone else's plugin**, look at the permissions it asks for in the
app's **Trust** tab. Themes are CSS only and can't run code. Plugins can, but Stellar keeps
the sensitive permissions (`cookies`, `main-world`) blocked until you approve them yourself.
Only approve those for code you've read or authors you trust.

## 6. Get it listed

[`COMMUNITY.md`](../COMMUNITY.md) lists themes and plugins made by the community. To add
yours, open a
[**Share a theme or plugin**](https://github.com/ajay124679/Stellar/issues/new?template=share_package.yml)
issue with your repository's link and a screenshot. If you're comfortable with pull
requests, edit `COMMUNITY.md` directly instead.

### Plugins: the Workshop inside Stellar

A listed plugin can also be installed from **Workshop → Plugins**. The same issue asks for
that. Someone reads the code of one exact commit, and that commit is what everyone gets: later
pushes to your repository reach nobody until they've been reviewed too.

The list is [`workshop/plugins.json`](../workshop/plugins.json). An entry looks like this:

```json
{
  "id": "shelf-count",
  "repo": "you/stellar-plugin-shelf-count",
  "path": "",
  "commit": "the full 40-character commit id that was reviewed",
  "name": "Shelf Count",
  "author": "you",
  "description": "How many games each shelf holds.",
  "version": "1.0.0",
  "permissions": ["dom-write"],
  "tags": ["library"],
  "stellar": ">=1.4, <2",
  "license": "MIT",
  "updated": "2026-12-24"
}
```

`id`, `version` and `permissions` must match your `stellar.toml` at that commit. `path` is the
plugin's folder, or empty when it's at the top level. For an update, open an issue or a pull
request with the new `commit` and `version`.

You don't have to be listed: anyone can use **Workshop → Plugins → Add from GitHub…** with your
repository's address, or `stellar plugins --install you/stellar-plugin-shelf-count`. Stellar
shows them the permissions and says that nobody has reviewed it.

## Updating it later

1. Make your changes.
2. Raise `version` in `stellar.toml`: `1.0.0` → `1.0.1` for fixes, `1.1.0` for new
   features.
3. Upload the changed files, and make a new release if you use them.

People update by downloading again and replacing the old folder, or with
`stellar add <folder> --force`. A plugin's saved data (`stellar.storage`) is kept across
updates, because it's stored by the plugin's id, not inside its folder.
