# ADR-0002: Process discovery without networking, and enabling debugging without touching Steam

* Status: **Accepted**
* Date: 2026-11-28
* Scope: `crates/stellar-discovery`, `crates/stellar-core/src/locate.rs`, `stellar launch`

## Context

Two things have to be true before Stellar can inject anything. Steam's CEF has to expose
a DevTools endpoint, and Stellar has to find it, without being fooled by another program
on the same port.

## Decisions

### 1. Discovery is OS-only, verification is protocol-only

`stellar-discovery` scans processes and returns **ranked port candidates**. It does no
networking. `stellar-core::locate` probes each candidate's `/json/version` and accepts one
only if:

* the user agent contains `Valve Steam`, **or** one of its targets is served from
  `https://steamloopback.host`; and
* the advertised WebSocket URL is **loopback** (`127.0.0.0/8`, `::1`, `localhost`).
  Anything else is refused as `remote-redirect`.

This keeps OS-specific code synchronous and unit-testable (`ProcessSource` trait) and keeps
the protocol layer free of OS details. It also means a hostile or accidental service on
port 8080 can neither receive injections nor redirect Stellar elsewhere.

### 2. Candidate order, strongest evidence first

1. `--port` / `--endpoint` given by the user
2. `--remote-debugging-port=N` on a `steamwebhelper` command line
3. `<user-data-dir>/DevToolsActivePort`. Chromium writes this only when it picks the port
   itself; we verified that against Chromium 158
4. Port 8080, Steam's documented default, and only when Steam is actually running

Command lines are parsed **joined**, because Chromium helpers on Linux collapse `argv` into
one string, and values with spaces (Windows profile paths) are preserved.

### 3. Enabling debugging: the launch flag, not the marker file

Steam enables CEF remote debugging either with the `-cef-enable-debugging` launch argument
or when a `.cef-enable-remote-debugging` file exists in its install directory.

**Stellar uses only the launch argument** (`stellar launch`). It **never creates the
marker file**, because that would be a write into Steam's installation. It only *reports*
whether one exists (`stellar doctor`), so users understand why debugging is on.

> **Changed by [ADR-0007](0007-background-and-steam-ready.md):** Stellar can now create the
> marker, empty and only when the user turns on *Steam starts ready*. It still never
> modifies Steam's own files, and turning the option off deletes the file.

### 4. Failure is a state, not an exit

Every locate failure maps to a stable code (`steam-not-running`, `debugging-disabled`,
`not-steam`, `remote-redirect`, `unreachable`) that the supervisor publishes while it
backs off (250 ms → 10 s, with jitter) and retries. The CLI and panel turn each code into
the one action the user should take.

## Consequences

* Users who prefer the marker file can create it themselves. Stellar then works the same,
  and `doctor` explains it.
* Discovery has to know Steam's process names per OS (`steam`, `steamwebhelper`,
  `Steam Helper*`). Tests can override them, which is how the end-to-end suite discovers a
  real Chromium through the real process table.
