use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;

static PLAYBACK: std::sync::Mutex<()> = std::sync::Mutex::new(());
static GENERATION: AtomicUsize = AtomicUsize::new(0);
static ACTIVE_GEN: AtomicUsize = AtomicUsize::new(0);
static PENDING: AtomicUsize = AtomicUsize::new(0);

/// Immediately cancels active and queued local TTS playback. Canceled utterances never resume.
pub fn interrupt() {
    GENERATION.fetch_add(1, Ordering::AcqRel);
    ACTIVE_GEN.store(0, Ordering::Release);
}

#[cfg(windows)]
fn escape() -> bool {
    #[link(name = "user32")]
    extern "system" {
        fn GetAsyncKeyState(key: i32) -> i16;
    }
    unsafe { GetAsyncKeyState(27) < 0 }
}

/// Returns `true` only while an un-interrupted TTS utterance is actively playing or cooling down.
/// Clears immediately when `interrupt()` is called so voice barge-in can capture the user's phrase without delay.
pub fn speech_active() -> bool {
    let cur = GENERATION.load(Ordering::Acquire);
    PENDING.load(Ordering::Acquire) != 0 && ACTIVE_GEN.load(Ordering::Acquire) == cur && cur != 0
}

/// Zero-GPU, zero-download native Windows Text-to-Speech using `System.Speech.Synthesis`.
/// Sets `speaking_flag` while speaking and stops within ~20ms if `interrupt()`, `stop_flag`, or `Esc` is triggered.
pub fn speak_text_nonblocking(
    text: String,
    stop_flag: Arc<AtomicBool>,
    speaking_flag: Arc<AtomicBool>,
) {
    let trimmed = text.trim().to_string();
    if trimmed.is_empty() {
        return;
    }
    let id = GENERATION.fetch_add(1, Ordering::AcqRel).wrapping_add(1);
    ACTIVE_GEN.store(id, Ordering::Release);
    PENDING.fetch_add(1, Ordering::AcqRel);
    speaking_flag.store(true, Ordering::Release);
    std::thread::spawn(move || {
        let _exclusive = PLAYBACK.lock().unwrap_or_else(|e| e.into_inner());
        let cancelled =
            || stop_flag.load(Ordering::Acquire) || GENERATION.load(Ordering::Acquire) != id;
        let mut was_interrupted = cancelled();
        if !was_interrupted {
            #[cfg(target_os = "windows")]
            {
                use std::os::windows::process::CommandExt;
                const CREATE_NO_WINDOW: u32 = 0x0800_0000;

                // Pass speech text safely via environment variable (zero PowerShell injection risk).
                let script = "Add-Type -AssemblyName System.Speech; \
                              $s = New-Object System.Speech.Synthesis.SpeechSynthesizer; \
                              $s.Rate = 1; \
                              $s.Speak($env:VOICE_OS_TTS_TEXT)";

                if let Ok(mut child) = std::process::Command::new("powershell")
                    .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", script])
                    .env("VOICE_OS_TTS_TEXT", &trimmed)
                    .creation_flags(CREATE_NO_WINDOW)
                    .spawn()
                {
                    loop {
                        if cancelled() || escape() {
                            was_interrupted = true;
                            ACTIVE_GEN.compare_exchange(id, 0, Ordering::AcqRel, Ordering::Relaxed).ok();
                            let _ = child.kill();
                            let _ = child.wait();
                            break;
                        }
                        match child.try_wait() {
                            Ok(Some(_)) | Err(_) => break,
                            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(20)),
                        }
                    }
                }
                // Only apply speaker reverb tail cooldown when speech ended naturally (not on user barge-in!).
                if !was_interrupted && !cancelled() {
                    std::thread::sleep(std::time::Duration::from_millis(320));
                }
            }
            #[cfg(not(target_os = "windows"))]
            {
                let _ = trimmed;
            }
        }
        let _ = was_interrupted;
        speaking_flag.store(false, Ordering::Release);
        ACTIVE_GEN
            .compare_exchange(id, 0, Ordering::AcqRel, Ordering::Relaxed)
            .ok();
        PENDING.fetch_sub(1, Ordering::AcqRel);
    });
}
