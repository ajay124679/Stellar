# ADR-0007: Stellar runs in the background, and Steam can start ready for it

* Status: **Accepted**
* Date: 2026-11-29
* Scope: `crates/stellar-desktop`, `crates/stellar-cli` (`steam.rs`, `startup.rs`, the
  panel's `/api/quit` and `/api/system`), `installer/`
* Supersedes: the window-owns-the-engine lifeline in [ADR-0006](0006-desktop-app.md), and
  "never creates the marker file" in [ADR-0002](0002-discovery-and-enabling-debugging.md) §3

## Question

Two things made Stellar feel unfinished as an installed app:

1. Closing the window stopped the engine, so the themes came off Steam with it.
2. Steam only opens its debug port when it is started with `-cef-enable-debugging`. Steam's
   own autostart, its shortcuts and game launchers don't pass the flag, so after every boot
   Stellar had to close and reopen Steam before anything applied.

## Decision

### 1. The engine outlives the window

`stellar-app` starts `stellar run --panel` as an independent, windowless process (no
stdin lifeline; on Windows `CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP`). Closing the
window, or the app crashing, leaves it running. Opening the app again attaches to it
through `state/daemon.json`, as before.

Stopping is explicit: **Quit Stellar** in the panel (System → Background), or
`stellar stop`. Both `POST /api/quit` (token and origin checked like every other write);
`stellar run` then removes everything it injected and exits 0. The installer runs
`stellar stop` before it replaces files, and only then ends what is left.

`stellar-app --background` makes sure the engine runs and exits, with no window. The
installer's **Start Stellar when you sign in** option (on by default) points the per-user
`HKCU\…\CurrentVersion\Run` entry at it; `stellar startup on|off` and the panel change it.
It does not start Steam: Steam's own autostart does that, and with §2 Steam is ready.

### 2. "Steam starts ready": the marker file, opt-in

Steam also enables debugging when an empty `.cef-enable-remote-debugging` file exists in
its install folder. Stellar can now create it (`stellar steam-ready on`, the panel's
**Steam starts ready for Stellar**, or the installer option, on by default).

Why this is acceptable where ADR-0002 said no:

* It **adds** one empty file that Steam itself looks for. It modifies, replaces or patches
  nothing of Steam's, and it is the only thing Stellar ever writes in Steam's folder.
* It is **the user's choice**, shown with the file's name in the installer and the panel,
  and **reversible**: turning it off deletes the file; so does the uninstaller.
* The alternative for "works without the flag" is loading code into Steam's process (a DLL
  next to `steam.exe`, as some loaders do). That changes what Steam runs and is out of
  scope for Stellar.

The cost, stated in the README's safety warning: with the marker, the debug port (still
127.0.0.1 only) is open whenever Steam runs, not only while Stellar does.

`stellar-discovery` stays read-only. The write lives in `stellar-cli/src/steam.rs`, and the
Steam state treats "marker present" like "flag passed". Turning the marker on while Steam
is already open without the flag offers one restart.

## Consequences

* After one restart (or the next boot), Steam is themed however it is opened.
* "Close the window to put Steam back" is no longer true; the docs, installer and panel
  say Quit Stellar instead.
* `--exit-on-stdin-close` stays for scripts that want the old tie, but the app no longer
  uses it.
* The release smoke test also starts `--background`, checks the engine is left running,
  and stops it with `stellar stop`.
