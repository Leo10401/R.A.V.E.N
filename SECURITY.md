# Security Policy

## Local-First Security Architecture

R.A.V.E.N is designed with defense-in-depth for desktop voice automation:

- **Encrypted Local Credentials:** BYOK API keys are encrypted per-user using Windows DPAPI (`%APPDATA%\voice-os\vault.dpapi`) and are never stored in the repository.
- **Contextual Action Safety:** High-impact controls (destructive, financial, external send/publish, privilege grants, unlabeled controls, and ambiguous duplicates) are evaluated using intent, `AutomationId`/`ClassName`, localized labels, and full bounding boxes, and require explicit 30-second target-bound approval (`approve action`).
- **Pre-Click Fresh Revalidation:** Foreground HWND, window title, warning state, target uniqueness, and control bounds are re-verified right before clicking.
- **Prompt Injection & Shell Guards:** Untrusted screen captures restrict generated shell commands to clean single-process launches with zero command chaining.
- **Hardware Kill-Switch:** Pressing `Escape` or physically moving the mouse aborts autonomous loops immediately.

## Reporting a Vulnerability

If you discover a security issue (such as a safety-firewall bypass, shell-guard escape, or credential exposure), please **do not** open a public issue with exploit details. Instead, use GitHub's **Private Vulnerability Reporting** ("Report a vulnerability" in the repository's **Security** tab) and include steps to reproduce so it can be patched before disclosure.
