# ADR-0009: Quick CSS, and a button inside Steam

* Status: **Accepted**
* Date: 2026-12-24
* Scope: `crates/stellar-loader/src/quick.rs`, `crates/stellar-runtime/src/menu.rs` and
  `steam_menu.js`, `crates/stellar-cli/src/panel/window.rs`, the panel's Quick CSS page
* Builds on: [ADR-0003](0003-plugin-runtime.md), [ADR-0006](0006-desktop-app.md)

## Question

Millennium lets people type CSS that applies at once, and opens from inside Steam. In
Stellar, a small tweak meant making a theme, and every setting meant switching windows. How
do we offer both without putting code in Steam's process or changing its files?

## Decision

### 1. Two plain files

`quick.css` styles Steam's own windows and `quick-web.css` the Store and Community. They
belong to the user: nothing is added to them, each save is atomic, and a file that can't be
read (another encoding, over 256 KB, locked) is reported and never written over.

They're the last stylesheet of every window. Styles whose set id starts
with `stellar:quick` go after every theme's, and stay last when Steam adds sheets of its own.

A save doesn't rescan the library. Only the Quick CSS is compiled again, so typing shows up
in Steam in a fraction of a second. The panel waits for a rule to be finished before it sends
one with an open bracket or quote.

### 2. The button is one more injected script

It runs in its own isolated world in the main window, behind closed shadow roots, and talks
to the host through a binding with a random name. It can read a short summary (names,
switches, settings), flip those switches and settings, and ask for Stellar's window at one of
seven named pages. It can't grant permissions, install anything or see the panel's token.
Only real clicks and keys count (`isTrusted`), so a script in Steam's page can't press it.

### 3. Finding a place without stable names

The title bar is found from `.title-bar-actions.window-controls`, the one name every Steam
window shares, and the rest from how the page is laid out. If that fails for 20 seconds, the
button floats at the top of the window instead.

Steam draws Store and Community pages in a layer above its own, sized to an element of the
page. So the panel makes the content narrower rather than covering it. If the content can't be
made narrower, the panel lies on top.

### 4. After a crash

A Stellar that is ended without cleaning up leaves its scripts in the page, cut off from any
host. A script used to run once per page for its name, so the next Stellar's copies never ran.
Now it's once per page for its name *and content*. Sandboxed plugins' scripts carry the host's random
binding, so a new engine's always differ, and the SDK unloads the old instance first.

## Consequences

* The button depends on one Steam class name and on layout. A Steam redesign may move it to
  the floating position, or it can be switched off (`steam-button = false`).
* Quick CSS written with Steam's readable names keeps working while Stellar's class map knows
  them. Anything else simply stops matching.
