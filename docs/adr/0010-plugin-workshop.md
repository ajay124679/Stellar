# ADR-0010: A Workshop for plugins

* Status: **Accepted**
* Date: 2026-12-24
* Scope: `crates/stellar-cli/src/plugins.rs`, `workshop/plugins.json`, the panel's
  `/api/plugins…` routes, `stellar plugins`
* Builds on: [ADR-0003](0003-plugin-runtime.md), [ADR-0008](0008-workshop.md)

## Question

Themes can be found and updated inside Stellar; other people's plugins had to be downloaded
and copied by hand. Plugins run code in Steam's windows, so a catalogue of them needs more
care than one of themes.

## Decision

### 1. A reviewed list, pinned to commits

`workshop/plugins.json` in this repository is the catalogue. An entry names a repository, a
folder and **one commit**: the one that was read. That commit is what gets installed, so
a later push to the author's repository reaches nobody until the entry is changed. Stellar
fetches the list from GitHub (kept for six hours) and falls back to the copy it shipped with.

A plugin that isn't listed can be added by its GitHub address. Stellar resolves the branch to
a commit, shows the name, author and permissions of *that* commit, and installs the same one.
Such plugins say **not reviewed**, also when their repository is listed but the installed
commit isn't the listed one.

### 2. Files one by one, no archives

Stellar reads `stellar.toml` at the commit, then downloads only the files it names, from
`raw.githubusercontent.com`. Paths, sizes and file count are limited before anything is
fetched, nothing is unpacked, and the result is validated like any other package before it
moves into `plugins/`. A copy it replaces goes to `backups/`.

### 3. Permissions still decide

Installing grants nothing. Sensitive permissions stay blocked until allowed in **Trust**. If
an update declares a permission the installed version didn't, the plugin is switched off until
the user switches it on again.

### 4. One plugin per id

Stellar records where each plugin came from (`state/workshop/plugins-installed.json`). An
install from another repository with the same id is refused, so nobody can take over an
installed plugin and its saved data. The installer's own copies follow the same rule, and never
replace a newer version.

## Consequences

* Review takes someone's time, and a listed plugin's updates wait for it.
* Review finds honest mistakes and obvious abuse. Plugins share Steam's page, so it's a
  safeguard and not a guarantee, as [ADR-0003](0003-plugin-runtime.md) says.
* FACEIT Stats is listed without a commit: releases carry a key its repository copy doesn't,
  so it installs from the files that come with Stellar.
