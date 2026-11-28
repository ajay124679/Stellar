# Contributing

1. `cargo fmt --all` and `cargo clippy --workspace --all-targets` must be clean.
2. `cargo test --workspace`. The end-to-end tests need a Chromium (see the README); they
   skip themselves without one, but please run them before sending changes to
   `stellar-core`, `stellar-runtime` or `stellar-loader`.
3. UI changes: `node tools/ui-check/panel-check.mjs`, and look at the screenshots in
   `artifacts/ui/`. Follow [`design/DESIGN.md`](design/DESIGN.md); new colours or sizes
   go into `design/tokens.css`, not into components.
4. Architectural changes get a short ADR in `docs/adr/`.

Keep the layering intact: `stellar-cdp` knows nothing about Steam; `stellar-core` knows
nothing about manifests or plugins; nothing but `stellar-core` holds a CDP session.
