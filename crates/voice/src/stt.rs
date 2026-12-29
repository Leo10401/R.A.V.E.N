use anyhow::{anyhow, Result};

/// Zero-GPU, zero-API-key offline Windows Speech-to-Text using `System.Speech.Recognition`.
/// Used automatically when no Groq Whisper key is configured and the user routes voice to a
/// text-only local CLI provider (Antigravity `agy`, OpenCode, Ollama, etc.).
pub async fn transcribe_wav_windows(wav_bytes: &[u8]) -> Result<String> {
    #[cfg(target_os = "windows")]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;

        let tmp_path = std::env::temp_dir().join(format!(
            "voice_os_stt_{}.wav",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::write(&tmp_path, wav_bytes)?;

        let script = r#"
Add-Type -AssemblyName System.Speech
$rec = New-Object System.Speech.Recognition.SpeechRecognitionEngine
$rec.LoadGrammar((New-Object System.Speech.Recognition.DictationGrammar))
$rec.SetInputToWaveFile($env:VOICE_OS_STT_WAV)
$out = @()
for ($i = 0; $i -lt 12; $i++) {
    try {
        $res = $rec.Recognize()
    } catch {
        break
    }
    if ($null -eq $res) { break }
    if ($res.Text) { $out += $res.Text }
}
$rec.Dispose()
Write-Output ($out -join ' ')
"#;

        let mut cmd = tokio::process::Command::new("powershell");
        cmd.args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", script])
            .env("VOICE_OS_STT_WAV", &tmp_path)
            .creation_flags(CREATE_NO_WINDOW)
            .kill_on_drop(true);

        let output = tokio::time::timeout(std::time::Duration::from_secs(15), cmd.output()).await;
        let _ = std::fs::remove_file(&tmp_path);

        let output = output.map_err(|_| anyhow!("Windows Speech Recognition timed out"))??;
        let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if text.is_empty() && !output.status.success() {
            let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
            return Err(anyhow!("Windows STT unavailable: {err}"));
        }
        Ok(text)
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = wav_bytes;
        Err(anyhow!("Windows native STT is only available on Windows"))
    }
}

#[cfg(all(test, target_os = "windows"))]
mod tests {
    use super::*;

    #[tokio::test]
    async fn windows_stt_transcribes_spoken_wav_end_to_end() {
        let wav_path = std::env::temp_dir().join("voice_os_unit_stt_check.wav");
        let gen_script = "Add-Type -AssemblyName System.Speech; \
                          $t = New-Object System.Speech.Synthesis.SpeechSynthesizer; \
                          $t.SetOutputToWaveFile($env:VOICE_OS_GEN_WAV); \
                          $t.Speak('open notepad'); \
                          $t.Dispose()";
        let status = tokio::process::Command::new("powershell")
            .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", gen_script])
            .env("VOICE_OS_GEN_WAV", &wav_path)
            .status()
            .await
            .expect("powershell tts failed");
        assert!(status.success());

        let wav_bytes = std::fs::read(&wav_path).expect("read generated wav");
        let _ = std::fs::remove_file(&wav_path);

        let transcript = transcribe_wav_windows(&wav_bytes)
            .await
            .expect("Windows STT failed");
        assert!(
            transcript.to_lowercase().contains("notepad"),
            "expected 'notepad' in transcript, got: {transcript:?}"
        );
    }
}
