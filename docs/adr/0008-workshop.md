# ADR-0008: A Workshop for Millennium's themes

* Status: **Accepted**
* Date: 2026-11-30
* Scope: `crates/stellar-cli/src/workshop.rs`, the panel's `/api/workshop…` routes and its
  Workshop page, `stellar workshop`
* Builds on: [ADR-0004](0004-control-surface.md) (the panel only uses the local API)

## Question

Stellar runs Millennium themes, but finding one meant leaving Stellar: browse
steambrew.app, download a zip from GitHub, unzip it, find the folder with `skin.json` and
drag it into the themes folder. Steambrew's own "Copy Theme ID" only works inside
Millennium. People also had no way to know when a theme they had was updated.

## Decision

### 1. One catalogue, two sources

The catalogue is Millennium's: steambrew.app's public API (`/api/v2`), which lists each
theme with its `skin.json`, GitHub repository, latest commit and install count. When that
can't be reached, Millennium's theme list on GitHub (`SteamClientHomebrew/ThemeDatabase`
`metadata.json`) plus each listed repository's `skin.json` gives the same themes without
the counts and dates. Stellar keeps a copy for six hours under `state/workshop/`.

Stellar doesn't host, mirror or rank anything itself. The order is the catalogue's install
count, and every theme's details link to its source code.

### 2. Installs come from the author's repository only

`POST /api/workshop/{owner}/{repo}/install` (or `stellar workshop --install`) takes an
owner and repository, finds them **in the catalogue**, and downloads GitHub's archive of
that repository: the exact commit the catalogue lists when there is one, else its branch.
The page never supplies a URL. The archive goes through the same path as `stellar get`:
unpacked by the system's own tool into a staging folder, checked to stay inside it, the
folder with `skin.json` moved into `themes/`, and any copy it replaces kept in `backups/`.

Nothing runs on install. A theme's scripts still need **Allow scripts**, exactly as for a
theme dragged in by hand.

### 3. Updates by commit, then by version

Stellar records which commit and catalogue version it installed (`installed.json`). A
theme has an update when the catalogue lists a different commit, or, without commits, a
newer version (compared as numbers, so `v1.2` and `1.2.0` are the same). Themes installed
by hand are matched to the catalogue by the `github` entry in their `skin.json`.

### 4. Previews through the engine

The panel's CSP allows only its own origin, so previews come through
`GET /api/workshop/image/{owner}/{repo}/{header|splash}`. The engine fetches only addresses
the catalogue names for that theme, over HTTPS, refuses hosts that resolve to private or
local addresses, caps each at 16 MB, serves a file only when its first bytes are an image
format, and keeps the cache under 200 MB.

### 5. Theme settings

A Millennium theme's `Conditions` are its settings. The loader reads them as options
(choices and sliders), the panel shows them grouped by the theme's tabs and sections, and
choices are saved in `config.toml` under `[theme-options]`. Only values the theme offers
are accepted (`stellar_loader::millennium::choose`). A theme's revision includes the
chosen values, so Steam's windows relink its files when one changes.

## Consequences

* Finding, installing, updating, configuring and removing a theme all happen inside
  Stellar, and none of it touches Steam's files or Valve's servers.
* Stellar depends on steambrew.app's API shape. If it changes, the GitHub list still works,
  without install counts and dates. `parse_steambrew` is tested on the response's shape
  as of this writing, and was checked against the live API (all 36 themes read).
* The catalogue is third-party content. Descriptions and names are shown as text, never
  markup; links go only to the repository, steambrew.app and Discord addresses Stellar
  builds itself.
