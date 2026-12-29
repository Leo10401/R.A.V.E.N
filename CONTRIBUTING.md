# Contributing to R.A.V.E.N

Thank you for your interest in contributing to **R.A.V.E.N** (*Rust Agent for Voice Execution & Navigation*)!

## Development Setup

1. Install the Rust toolchain (`rustup` — see `rust-toolchain.toml`) and MinGW-w64 (`gcc`/`windres`) on Windows.
2. Optional: Install Node.js 18+ if modifying `neural/` or `browser-bridge/`.
3. Build and test the full workspace:

```powershell
cargo test --workspace
node --test browser-bridge/mark.test.cjs
```

## Pull Request Guidelines

- **Keep changes focused and reviewable:** Group related changes into clean commits and include unit tests for new safety, routing, voice, or UI logic.
- **Never commit secrets or binaries:** Do not commit `.voice-os-data/`, `*.dpapi`, `*.sqlite`, `*.exe`, `*.onnx`, or API keys.
- **Respect user privacy & safety defaults:**
  - Never log raw UI control labels, screenshots, or typed payloads.
  - High-impact desktop actions must remain gated behind contextual safety evaluation and target-bound approval.
  - Never replay clicks after interruption or `Escape`.
- **Run verification before opening a PR:**
  - `cargo test --workspace` must pass with zero test failures.
  - For desktop automation changes, run `cargo test -p voice-os-app desktop_benchmark -- --ignored --nocapture` and confirm `wrong_actions=0`.
