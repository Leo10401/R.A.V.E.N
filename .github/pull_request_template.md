## Summary

<!-- Briefly describe what this PR changes and why. Link any related issue (`Closes #...`). -->

## Changes
-

## Verification
- [ ] `cargo test --workspace` passes locally
- [ ] `node --test browser-bridge/mark.test.cjs` passes (if touching `browser-bridge/`)
- [ ] No secrets, `.dpapi` vaults, `.exe` binaries, or raw UI-text logs were introduced
- [ ] Desktop safety changes verified with `cargo test -p voice-os-app desktop_benchmark -- --ignored --nocapture` (`wrong_actions = 0`)
