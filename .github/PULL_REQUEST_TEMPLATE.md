## What this changes

<!-- One or two sentences, and why. -->

## Checks

- [ ] `cargo fmt --all` and `cargo clippy --workspace --all-targets` are clean
- [ ] `cargo test --workspace` passes, with a Chromium available for the end-to-end tests
- [ ] UI changes: `node tools/ui-check/panel-check.mjs` passes, and I looked at the screenshots
- [ ] Nothing writes to Steam's install folder, touches Valve's servers or the overlay, or reads credentials
- [ ] New Steam selectors or routes are data (profile or manifest), not hard-coded
