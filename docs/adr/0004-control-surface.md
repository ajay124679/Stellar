# ADR-0004: The control surface. CLI first, with an optional local web panel

* Status: **Accepted**
* Date: 2026-11-28
* Scope: `crates/stellar-cli`, `panel/`

## Question

Is a GUI control panel in scope for v1, or is the CLI plus hot-reloading files enough?

## Recommendation for the minimal v1

**The CLI plus hot reload is enough to *use* Stellar**, and it is the supported minimum:

| Need | v1 answer |
|---|---|
| Is it working? | `stellar status`, `stellar doctor` |
| What's installed? | `stellar list`, `stellar inspect <id>` |
| Turn things on and off | `stellar enable/disable`, or edit `config.toml` (hot-reloaded) |
| Trust decisions | `stellar grant`, which shows the permission's meaning and needs typed confirmation |
| Theme authoring | Save the CSS and watch Steam update. No restart |

## What else is included, and why it doesn't add v1 risk

A **control panel** is included as an **opt-in** (`stellar run --panel`). It's built so it
costs the core nothing:

* **Where it runs.** A page served by the CLI on `127.0.0.1` and opened in the user's own
  browser. It isn't injected into Steam. Steam's CEF stays untouched by Stellar's own UI,
  and Steam's scrolling and navigation are never overridden.
* **No framework.** Plain ES modules. GSAP handles animation and Lenis handles scrolling
  inside the panel only. There's no React and no bundler, so no build step ships with the
  Rust binary (assets are embedded with `include_bytes!`).
* **Separation.** The panel only calls the same JSON API (`/api/state`, `/api/events`,
  `POST /api/packages/{id}/…`) that `stellar status` uses. The runtime, loader and core
  don't know it exists. If it were deleted, nothing else would change.
* **Security.** A per-run token, a loopback bind, `Host`-header checking against DNS
  rebinding, POST with a custom header plus `Origin` checks against CSRF, and a strict CSP
  with no remote origins.

## Not chosen

* **Native GUI toolkits** (egui, iced, Slint) can't realistically express the visual
  identity (frosted glass, GSAP-grade motion, typographic control) without large custom
  rendering work, and they would add heavy dependencies to the main binary.
* **Tauri or webview wrappers** give a native window around the same HTML, at the cost of
  per-OS webview dependencies and packaging. This is easy to add later: the panel is
  already a self-contained page with a JSON API.
* **A panel injected into Steam** would mean Stellar's own UI competes with Steam's input
  and scroll handling. That's the opposite of "never interfere with Steam".
