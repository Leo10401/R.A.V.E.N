# R.A.V.E.N improvement handoff

This is a prioritized implementation brief for an AI coding agent, based on a spot review, not a full audit. Inspect current code and tests before changing anything; verify observations against the current revision. Preserve user configuration and existing behavior unless a change is needed.

## Current status
The reply overlay in crates/app/src/state.rs, fallback.rs and ui.rs is a draft, checked with cargo check --offline -p voice-os-app and smoke-tested in Guide mode: a 3 + 4 response appeared in a bubble, partly obscured by the Skydive composer. Review wrapping, placement, clipping, hit testing and clear/reset behavior.
A basic "2 + 2" text request succeeded in Guide mode. Voice and desktop control were not end-to-end tested. The five items below are proposed, not implemented.

## 1. Contextual action safety
In crates/app/src/engine.rs, an English label gate and fixed proximity around dangerous controls can miss blank, renamed or localized labels and large controls.
Implement a policy using intent, target semantics, context and consequences, not just labels. Treat ambiguity conservatively. Bind approval to the target and effect; revalidate after approval and cancel if context changes. Never replay a click after interruption.
Acceptance: test blank, renamed, localized and misleading labels, adjacent controls, unknown actions, approval denial and changed targets. Harmless actions work; risky actions require approval. Use fixtures, not real sends or purchases.

## 2. Multi-monitor and fresh targets
Snapshot::resolve uses primary_physical_size. Audit coordinate conversion and UIA bounds for secondary screens, negative origins, mixed DPI and windows spanning displays. Keep unique-match checks.
Re-snapshot before each action; verify foreground window, target identity, bounds and state, then verify the result. Stop on mismatch, timeout or interruption. Test duplicate names, moved windows, focus changes and stale targets; manually test mixed-DPI monitors for wrong-screen clicks.

## 3. Profile inspection latency
engine.rs inspect() starts PowerShell per inspection with a five-second timeout. Measure cold/warm latency and failure rates before optimizing; do not assume it is the bottleneck.
If measurement justifies it, consider a persistent UIA worker with bounded requests, cancellation, timeout, restart and foreground validation. Compare p50/p95 before and after; test hangs, crashes and stale responses. Avoid logging sensitive UI content.

## 4. Voice barge-in
ENGINE.md describes ignoring the mic during playback. Add echo cancellation and voice activity detection so deliberate user speech can interrupt output without reacting to speaker echo. Preserve a safe push-to-talk or mute fallback.
Test headphones and speakers, varied loudness, background noise, silence and overlapping speech. Measure interruption latency, missed speech and false triggers; ensure canceled playback does not resume unexpectedly and mic state stays visible.

## 5. Repeatable desktop evaluation
Extend the opt-in desktop_benchmark documented in ENGINE.md with safe fixtures for navigation, forms, ambiguous targets, approvals, interruption and recovery. Record task success, wrong actions, blocked actions and p50/p95 latency separately.
Keep runs isolated and repeatable with resettable fixture state; no external sends or purchases. Document setup and commands, report environment and failure reasons, compare a baseline to changes, and fail tests on wrong actions rather than only scoring success.

## Delivery
Implement in small, reviewable changes with tests and documentation. Report files changed, commands run, results and untested cases. Do not change provider keys or user settings. Resolve current overlay validation before treating it as complete.
