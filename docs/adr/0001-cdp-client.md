# ADR-0001 — A minimal in-house CDP client instead of chromiumoxide / headless_chrome

* Status: **Accepted (provisionally)**: the owner asked to review this before injection code
  was written, then asked for the work to continue overnight without check-ins. It was
  implemented on that basis and stays open for review. Changing course is cheap because
  of how the code is split (see "Reversibility").
* Date: 2026-11-28
* Scope: `crates/stellar-cdp`

## Context

Stellar needs a small, stable slice of the Chrome DevTools Protocol to talk to the Steam
client's embedded Chromium (CEF):

| Need | CDP surface |
|---|---|
| Find pages, follow windows opening/closing | `Target.setDiscoverTargets`, `Target.getTargets`, `targetCreated/Destroyed/InfoChanged` |
| Talk to many pages at once | `Target.attachToTarget { flatten: true }` + `sessionId` routing |
| Inject CSS/JS that survives reloads | `Page.addScriptToEvaluateOnNewDocument` / `remove…` |
| Inject into the current document | `Runtime.evaluate` |
| Isolate plugin JS from Steam's globals | `Page.createIsolatedWorld`, `worldName` on add-script |
| Plugin ↔ host messaging (Stage 3) | `Runtime.addBinding`, `Runtime.bindingCalled` |
| Follow SPA navigation | `Page.frameNavigated`, `Page.navigatedWithinDocument` |
| Visual verification | `Page.captureScreenshot` |

That is about 15 commands and 12 events. Steam's CEF lags upstream Chrome and contains
Valve-specific targets (`SharedJSContext`, popup windows rendered by a shared React tree).

## Options measured

Measured on 2026-11-28 with `cargo tree -e normal` in an empty crate:

| | chromiumoxide 0.9 | headless_chrome 1.0 | minimal client (chosen) |
|---|---|---|---|
| Transitive crates | **151** (pulls in `reqwest`, `hyper`, `tower`, ICU…) | **113** (`ureq`, `rustls`, `ring`, build-time codegen) | **53** (`tokio`, `tokio-tungstenite`, `serde`) |
| Async model | async (tokio or async-std) | **blocking**, thread per connection | tokio |
| Protocol coverage | full, generated from PDL for one Chrome revision | full, generated | the ~15 methods we use, plus `call_raw` for anything else |
| Unknown events or fields | generated enums. Upstream has had decode failures when Chrome is newer than the PDL snapshot | same risk | unknown events stay raw and are ignored. Fields are lenient (`#[serde(default)]`) |
| Main focus | launching and driving a browser it owns (`Browser::launch`) | the same, plus its own launcher | attaching to a browser **we do not own** |
| Target and session model | owns its own target and page bookkeeping, which competes with ours | the same | none: `stellar-core` owns all policy |
| Compile cost | heavy (the generated `chromiumoxide_cdp` is very large) | medium | small |

## Decision

Write a **minimal, typed CDP client** (`stellar-cdp`):

* One WebSocket to the **browser** endpoint (from `/json/version`). Every page is a
  flattened `Session` on that socket. Target lifecycle events arrive without polling.
* `trait Command { const METHOD; type Response }`, with plain serde structs. Adding a method
  takes about 10 lines and no codegen.
* `Connection::call_raw(method, params, session)` is the escape hatch, so a missing typed
  wrapper never blocks work.
* A connection actor with id→oneshot correlation, per-call timeouts, broadcast events with
  explicit lag reporting, and **fail-fast on disconnect** (in-flight calls error
  immediately and event streams end).
* A tiny HTTP/1.1 GET for `/json/version` and `/json/list` (loopback only, 4 MiB cap) instead
  of a full HTTP stack.
* No knowledge of Steam, plugins or themes.

## Consequences

Positive
* About 3× fewer dependencies, faster builds, and a smaller attack surface for a tool that
  runs next to a logged-in Steam session.
* Behaviour on reconnects, lag and unknown messages is ours to define and test. This is
  where Steam restarts, window churn and CEF drift actually hurt.
* No second, competing model of targets and sessions inside a dependency.

Negative
* We maintain about 900 lines of protocol code ourselves. Mitigations: the surface is small
  and stable (these domains have been stable for years), and it is covered by mock-socket
  tests plus end-to-end tests against a real Chromium.
* No ready-made helpers like `page.find_element()`. Stellar doesn't need them: all DOM work
  happens inside injected JS.

## Reversibility

The rest of the system only sees `stellar-core`'s injection abstraction (`InjectionSet`,
`Supervisor`). Swapping `stellar-cdp` for chromiumoxide would mean rewriting
`stellar-core::session` (about 300 lines). The plugin loader, runtime, CLI and GUI would not
change.
