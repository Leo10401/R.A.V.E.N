use anyhow::{anyhow, Context, Result};
use reqwest::Client;
use serde_json::Value;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Child;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

pub const LOCAL_WHISPER_MODELS: &[&str] = &[
    "ggml-base-q5_1.bin",
    "ggml-small-q5_1.bin",
];

const VOCAB_PROMPT: &str = "R.A.V.E.N (Raven) Windows desktop commands: Open Notepad, Chrome, Brave, Edge, Terminal, PowerShell, Task Manager, Explorer, VS Code, Antigravity, OpenCode, CPU, RAM, GPU, memory, diagram, architecture, flowchart, sequence.";

struct WhisperDaemon {
    child: Child,
    port: u16,
    model_name: String,
}

static WHISPER_DAEMON: OnceLock<Mutex<Option<WhisperDaemon>>> = OnceLock::new();

fn whisper_root_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    if let Ok(appdata) = std::env::var("APPDATA") {
        if !appdata.trim().is_empty() {
            return PathBuf::from(appdata).join("voice-os").join("whisper");
        }
    }
    PathBuf::from(".voice-os-data").join("whisper")
}

fn find_exe(root: &Path, exe_name: &str) -> Option<PathBuf> {
    let direct = root.join(exe_name);
    if direct.is_file() {
        return Some(direct);
    }
    let rel = root.join("Release").join(exe_name);
    if rel.is_file() {
        return Some(rel);
    }
    None
}

fn pick_free_port() -> Result<u16> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let port = listener.local_addr()?.port();
    drop(listener);
    Ok(port)
}

/// Auto-downloads `whisper-blas-bin-x64.zip` or the requested quantized GGML model if missing.
fn ensure_whisper_assets(root: &Path, model_file: &str) -> Result<(PathBuf, PathBuf)> {
    std::fs::create_dir_all(root)?;

    if find_exe(root, "whisper-server.exe").is_none() {
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            let zip_path = root.join("whisper-blas.zip");
            let status = std::process::Command::new("curl.exe")
                .args([
                    "-sL",
                    "https://github.com/ggml-org/whisper.cpp/releases/download/b5907/whisper-blas-bin-x64.zip",
                    "-o",
                ])
                .arg(&zip_path)
                .creation_flags(CREATE_NO_WINDOW)
                .status()
                .context("Failed invoking curl.exe to download whisper.cpp")?;
            if status.success() && zip_path.is_file() {
                let _ = std::process::Command::new("powershell")
                    .args([
                        "-NoProfile",
                        "-WindowStyle",
                        "Hidden",
                        "-Command",
                        "Expand-Archive -Path $env:W_ZIP -DestinationPath $env:W_DIR -Force",
                    ])
                    .env("W_ZIP", &zip_path)
                    .env("W_DIR", root)
                    .creation_flags(CREATE_NO_WINDOW)
                    .status();
                let _ = std::fs::remove_file(&zip_path);
            }
        }
    }

    let server_exe = find_exe(root, "whisper-server.exe")
        .ok_or_else(|| anyhow!("whisper-server.exe not found in {}", root.display()))?;

    let safe_model = if LOCAL_WHISPER_MODELS.contains(&model_file) {
        model_file
    } else {
        "ggml-base-q5_1.bin"
    };
    let model_path = root.join(safe_model);
    let min_bytes = if safe_model.contains("small") {
        150_000_000
    } else {
        45_000_000
    };

    let needs_download = match std::fs::metadata(&model_path) {
        Ok(m) => m.len() < min_bytes,
        Err(_) => true,
    };

    if needs_download {
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            let url = format!(
                "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/{safe_model}"
            );
            let _ = std::process::Command::new("curl.exe")
                .args(["-sL", &url, "-o"])
                .arg(&model_path)
                .creation_flags(CREATE_NO_WINDOW)
                .status();
        }
    }

    if !model_path.is_file() {
        return Err(anyhow!(
            "Whisper model '{}' missing at {}",
            safe_model,
            model_path.display()
        ));
    }

    Ok((server_exe, model_path))
}

fn ensure_daemon_port(model_file: &str) -> Result<u16> {
    let lock = WHISPER_DAEMON.get_or_init(|| Mutex::new(None));
    let mut guard = lock.lock().unwrap();

    if let Some(ref mut d) = *guard {
        let alive = matches!(d.child.try_wait(), Ok(None));
        if alive && d.model_name == model_file {
            return Ok(d.port);
        }
        let _ = d.child.kill();
        let _ = d.child.wait();
        *guard = None;
    }

    let root = whisper_root_dir();
    let (server_exe, model_path) = ensure_whisper_assets(&root, model_file)?;
    let port = pick_free_port()?;
    let threads = std::thread::available_parallelism()
        .map(|n| (n.get() / 2).clamp(4, 8))
        .unwrap_or(6);

    let mut cmd = std::process::Command::new(&server_exe);
    if let Some(bin_dir) = server_exe.parent() {
        cmd.current_dir(bin_dir);
    }
    cmd.arg("-m")
        .arg(&model_path)
        .args([
            "--host",
            "127.0.0.1",
            "--port",
            &port.to_string(),
            "-t",
            &threads.to_string(),
            "-l",
            "en",
            "-ac",
            "512",
            "-bs",
            "1",
            "-bo",
            "1",
            "-nf",
            "-nt",
            "-sns",
            "--prompt",
            VOCAB_PROMPT,
        ])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let child = cmd.spawn().context("Failed starting local whisper-server.exe")?;
    *guard = Some(WhisperDaemon {
        child,
        port,
        model_name: model_file.to_string(),
    });
    Ok(port)
}

/// Pre-warms `whisper-server.exe` in RAM on a background thread so the very first voice utterance
/// transcribes in ~400ms with zero cold-start delay.
pub fn prewarm_local_whisper(model_file: String) {
    std::thread::spawn(move || {
        let _ = ensure_daemon_port(&model_file);
    });
}

/// Cleanly terminates the background `whisper-server.exe` daemon when Voice-OS exits.
pub fn shutdown_local_whisper() {
    if let Some(lock) = WHISPER_DAEMON.get() {
        if let Ok(mut guard) = lock.lock() {
            if let Some(mut d) = guard.take() {
                let _ = d.child.kill();
                let _ = d.child.wait();
            }
        }
    }
}

fn clean_whisper_transcript(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    // Strip common Whisper silence/noise markers
    let lower = trimmed.to_lowercase();
    let junk_markers = [
        "[blank_audio]",
        "(blank audio)",
        "[music]",
        "[silence]",
        "(silence)",
        "(keyboard clicking)",
        "[inaudible]",
    ];
    for m in junk_markers {
        if lower == m {
            return String::new();
        }
    }
    // Ignore pure bracketed/parenthesized sound effects like "(coughing)"
    if (trimmed.starts_with('[') && trimmed.ends_with(']'))
        || (trimmed.starts_with('(') && trimmed.ends_with(')'))
    {
        return String::new();
    }
    trimmed.to_string()
}

/// Transcribes a 16 kHz mono WAV clip locally on CPU via the warm-in-RAM OpenBLAS `whisper-server.exe`
/// (~400ms on Ryzen 7 4800H, 0 GPU, 0 API keys, 0 cloud calls).
pub async fn transcribe_wav_local_whisper(
    wav_bytes: Vec<u8>,
    model_file: &str,
) -> Result<String> {
    let model_owned = model_file.to_string();
    let port = tokio::task::spawn_blocking(move || ensure_daemon_port(&model_owned)).await??;

    let url = format!("http://127.0.0.1:{port}/inference");
    let client = Client::builder()
        .timeout(Duration::from_secs(20))
        .build()?;

    // Retry briefly up to ~3s in case `whisper-server.exe` was just cold-spawned 100ms ago
    let mut last_err = None;
    for attempt in 0..12 {
        let part = reqwest::multipart::Part::bytes(wav_bytes.clone())
            .file_name("speech.wav")
            .mime_str("audio/wav")?;
        let form = reqwest::multipart::Form::new()
            .part("file", part)
            .text("response_format", "json")
            .text("temperature", "0.0");

        match client.post(&url).multipart(form).send().await {
            Ok(resp) => {
                let status = resp.status();
                let val: Value = resp.json().await.unwrap_or(Value::Null);
                if status.is_success() {
                    let raw = val["text"].as_str().unwrap_or_default();
                    return Ok(clean_whisper_transcript(raw));
                }
                last_err = Some(anyhow!("Local Whisper HTTP {}: {}", status, val));
                break;
            }
            Err(e) => {
                last_err = Some(anyhow!("Local Whisper connecting (attempt {}): {e}", attempt + 1));
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
        }
    }

    Err(last_err.unwrap_or_else(|| anyhow!("Local Whisper server unreachable")))
}

#[cfg(all(test, target_os = "windows"))]
mod tests {
    use super::*;

    #[tokio::test]
    async fn local_whisper_transcribes_spoken_wav_accurately() {
        let wav_path = std::env::temp_dir().join("voice_os_whisper_unit.wav");
        let gen_script = "Add-Type -AssemblyName System.Speech; \
                          $t = New-Object System.Speech.Synthesis.SpeechSynthesizer; \
                          $t.SetOutputToWaveFile($env:VOICE_OS_W_WAV); \
                          $t.Speak('Open Notepad and explain how CPU cache works'); \
                          $t.Dispose()";
        let status = tokio::process::Command::new("powershell")
            .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", gen_script])
            .env("VOICE_OS_W_WAV", &wav_path)
            .status()
            .await
            .expect("powershell tts failed");
        assert!(status.success());

        let wav_bytes = std::fs::read(&wav_path).expect("read generated wav");
        let _ = std::fs::remove_file(&wav_path);

        let transcript = transcribe_wav_local_whisper(wav_bytes, "ggml-base-q5_1.bin")
            .await
            .expect("Local Whisper failed");
        shutdown_local_whisper();

        let lower = transcript.to_lowercase();
        assert!(
            lower.contains("notepad") && lower.contains("cpu"),
            "expected 'notepad' and 'cpu' in Whisper transcript, got: {transcript:?}"
        );
    }
}
