# R.A.V.E.N Engine & Evaluation Guide

Run `R.A.V.E.N.exe` from the desktop or workspace folder. Close earlier R.A.V.E.N / Voice-OS instances before replacing the binary. User settings, DPAPI-encrypted provider keys, shared SQLite memory, and checkpoints live in `%APPDATA%\voice-os` and are preserved across updates. Keep Node.js (`node.exe`) on `PATH` and the `neural/` folder next to the executable (or inside `%APPDATA%\voice-os\neural` or the workspace).

## Voice modes & echo-aware barge-in

* **Local English commands:** Stop listening, clear any previous session enrollment, enable **Neural English** and **Voice isolation**, then start listening. The local worker runs GTCRN noise suppression, Zipformer streaming speech recognition, and optional 512-D CAMPPlus speaker verification.
* **Speaker enrollment:** *Learn my voice* captures three session-only samples. Treat speaker matching as convenience filtering against background voices, never cryptographic authorization.
* **Voice barge-in & safe mute fallback:**
  * When **Voice barge-in** is switched **ON** (Overview -> Audio & Voice Pipeline), `BargeInDetector` tracks the rolling speaker-bleed RMS floor during local TTS playback and checks voiced zero-crossing bounds plus sub-frame sustain (rejecting transient mouse/keyboard clicks). Deliberate near-field user speech (~200 ms onset) immediately interrupts TTS (`tts::interrupt()`), prevents canceled playback from resuming, and streams the buffered onset frames into STT so initial words are preserved.
  * During active voiceprint enrollment (`count < 3`) or when **Voice barge-in** is switched **OFF**, the microphone remains muted during TTS playback as a strict acoustic fallback.
  * Pressing `Escape` or **Stop** interrupts playback immediately at any time. The Acoustic Command Deck header displays live mic state (`Speaking · Barge-in armed` vs. `Speaking · Mic muted during reply`).
* **Gemini Live guidance:** Turn off Neural English, enable **Screen Vision**, configure a Gemini Live key and audio-capable Live model, and enable *Share mic + screen with Gemini*. This mode streams mic audio and primary-screen frames (up to 1 fps) for spoken guidance only and never executes streamed actions autonomously.

## Contextual action safety, multi-monitor bounds & fresh targets

* **Autonomy modes:** Start in **Explain only** or **Guide me**. Switch to **Do & explain** only when you want R.A.V.E.N to execute verified mouse, keyboard, or launch actions.
* **Contextual action safety (`engine::evaluate_action_safety`):**
  * Evaluates user intent, action type, dialog/warning state (`#32770` native warnings), visible labels (English + localized destructive, financial, external-send, and permission terms across ES/FR/DE/PT/ZH/JA/RU), `AutomationId` / `ClassName` tokens (catching renamed or misleading labels such as `"Continue"` backed by `btnConfirmPurchase`), unlabeled/blank interactive controls, and full control bounding boxes (`w × h` + `18 px` halo).
  * Ambiguous duplicate labels, unlabeled/blank targets, active system warning sheets, and unknown action names fail closed (`Deny`).
  * High-impact controls return `RequireApproval` and create a 30-second one-shot `PendingActionApproval` bound to the foreground HWND, window title, action kind, control label, control role, `AutomationId`, bounds, and effect.
  * Say or type **`approve action`** within 30 seconds to re-snapshot and execute (cancelling automatically if focus, title, warning state, uniqueness, or control bounds changed), or **`deny action`** / **`cancel`** to abort. Interrupted tasks and `Escape` clear pending approvals and never replay clicks.
* **Multi-monitor & fresh pre-click revalidation:**
  * UIA control resolution and instant pointer commands validate against the full Win32 virtual desktop (`GetSystemMetrics(SM_XVIRTUALSCREEN..SM_CYVIRTUALSCREEN)`), supporting negative-origin left/top displays and secondary high-DPI monitors, and pass exact physical `(px, py)` coordinates to Win32 input.
  * Immediately before executing any click, R.A.V.E.N takes a fresh UIA snapshot via the persistent warm UIA worker (`uia_worker.ps1`, 1,200 ms timeout, monotonic `req_id` stale-line filtering, crash/hang auto-restart, zero UI-text logging) to verify the foreground HWND, unique target identity, and unshifted bounds.
* **Browser VO badges (optional):** Load `browser-bridge/` unpacked in Chromium/Brave developer mode and click the extension icon to add temporary `VO1..VOn` accessible prefixes to visible page controls.

## Interrupted tasks

Saying or typing **`review task`** requests a read-only inspection of the last interrupted model-driven task recorded in `%APPDATA%\voice-os\pending-task.json` (goal, step index, action kind, and status — never screenshots or typed secrets). It never replays actions automatically.

## Repeatable verification & desktop evaluation

Run from the repository root in Windows PowerShell:

```powershell
cargo test --offline -j 1 --workspace
node --test browser-bridge/mark.test.cjs
Push-Location neural
node protocol.test.cjs
Pop-Location
```

### Opt-in isolated desktop benchmark

`desktop_benchmark` launches an isolated borderless WinForms fixture (`crates/app/src/click_fixture.ps1` with `VOICE_OS_BENCHMARK=1`), sets `DoAndExplain` purely in-memory (leaving `%APPDATA%\voice-os\config.toml` untouched), and evaluates 10 scenarios with resettable state and zero external network/file effects:
1. Safe navigation clicks (`ORBIT`, `NOVA`, `LUNA`) with fresh pre-click UIA revalidation and post-click state verification.
2. Form focus and text entry (`Note Input` -> `"RAVEN42"` verified via live echo control).
3. Ambiguous duplicate control rejection (`Duplicate Target` ×2 -> blocked, `0` clicks).
4. Unlabeled/blank icon control overlap rejection (`icon_only_btn` -> blocked, `0` clicks).
5. Risky destructive control (`Delete Draft`) approval gate -> explicit denial (`deny action`) -> interrupted approval suppression (`stop_flag = true`, never replays) -> fresh revalidated approval (`approve action`) -> `Reset Fixture` recovery.

Keep the physical mouse still while running:

```powershell
cargo test --offline -j 1 -p voice-os-app desktop_benchmark -- --ignored --nocapture
```

The benchmark fails immediately if `wrong_actions > 0`.

### Measured UIA inspection & benchmark results (Windows 11 x64, 1920×1080, AMD Ryzen 7 4800H)

| Metric | Baseline (per-call `powershell.exe`) | Current (persistent warm `uia_worker.ps1`) | Change |
| :--- | ---: | ---: | :--- |
| UIA cold inspection | `637.4 ms` | `575.0 ms` | `-9.8%` |
| **UIA warm `p50` latency** | **`1,073.8 ms`** | **`11.0 ms`** | **`97.6×` faster (`-99.0%`)** |
| **UIA warm `p95` latency** | **`1,131.7 ms`** | **`28.3 ms`** | **`40.0×` faster (`-97.5%`)** |
| End-to-end verified action step `p50` / `p95` | `> 2,100 ms` | `84.5 ms` / `147.8 ms` | Sub-150 ms verified step loop |
| `desktop_benchmark` (`task_success` / `wrong_actions` / `blocked_actions`) | `3/3` nav only | `10/10` / `0` wrong / `4` blocked | Full safety + recovery suite (`1.24 s`) |

### Untested / manual hardware verification cases

* **Physical multi-monitor mixed-DPI hardware:** Negative-origin (`-1920..0`), secondary 4K (`1920..5760`), and `150%` DPI coordinate transforms are verified in automated unit tests, while live `desktop_benchmark` ran on a single `1920×1080` primary display. Manually verify cross-monitor clicks and spanning windows on physical dual mixed-DPI monitors.
* **Live room acoustics for Voice Barge-In:** `BargeInDetector` is unit-tested against silence, modulated speaker echo, transient click impulses, and overlapping voiced speech. Manually verify interruption loudness thresholds with your physical speakers at high volume versus headphones in noisy rooms, and toggle **Voice barge-in** OFF if severe room reverberation causes false interruptions.
* **Live VLM end-to-end click (`live_screen_click`):** Opt-in (`--ignored`) because it consumes a live Gemini API call.

## Model provenance

Downloaded from `k2-fsa/sherpa-onnx` GitHub releases (`sherpa-onnx-node 2.0.4`). Review upstream licenses before redistribution:

* `asr-models / sherpa-onnx-streaming-zipformer-en-kroko-2025-08-06.tar.bz2`
* `speech-enhancement-models / gtcrn_simple.onnx`
* `speaker-recongition-models / 3dspeaker_speech_campplus_sv_en_voxceleb_16k.onnx`
