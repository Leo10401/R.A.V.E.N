use crate::state::SharedApp;
use std::{io::{BufRead, BufReader, Write}, process::{Command, Stdio}, sync::{Arc, Mutex, atomic::{AtomicBool, Ordering}}};
use serde_json::json;

pub fn resolve_neural_dir() -> anyhow::Result<std::path::PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            candidates.push(parent.join("neural"));
            candidates.push(parent.join("R.A.V.E.N").join("neural"));
            candidates.push(parent.join("voice-os").join("neural"));
        }
    }
    candidates.push(voice_os_core::AppConfig::default_data_dir().join("neural"));
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("neural"));
    }
    candidates.push(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("neural"),
    );

    for dir in candidates {
        if dir.join("voice.cjs").is_file() {
            return Ok(dir);
        }
    }
    anyhow::bail!(
        "Neural folder ('voice.cjs' + ONNX models) not found next to executable, in %APPDATA%\\voice-os\\neural, or in voice-os\\neural"
    )
}

pub fn listen(app: &Arc<Mutex<SharedApp>>, mic: &mut tokio::sync::mpsc::Receiver<voice_os_voice::MicAudioChunk>,
              stop: &Arc<AtomicBool>, rt: &tokio::runtime::Runtime) -> anyhow::Result<()> {
    let dir = resolve_neural_dir()?;
    let mut cmd = Command::new("node.exe");
    #[cfg(windows)] {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let mut worker = cmd.current_dir(dir).arg("voice.cjs")
        .stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?;
    let mut input = worker.stdin.take().unwrap();
    let mut output = BufReader::new(worker.stdout.take().unwrap());
    let mut exchange = |msg: serde_json::Value| -> anyhow::Result<serde_json::Value> {
        writeln!(input, "{msg}")?;
        let mut line = String::new();
        anyhow::ensure!(output.read_line(&mut line)? > 0, "Audio worker exited");
        Ok(serde_json::from_str(&line)?)
    };
    let mut active = false;
    let mut quiet = 0;
    let mut length = 0;
    let mut prefix = std::collections::VecDeque::new();
    let mut enrollment = None;
    let mut barge_in = voice_os_voice::BargeInDetector::default();
    let mut was_tts_active = false;
    while let Some(chunk) = mic.blocking_recv() {
        if stop.load(Ordering::Acquire) { break; }
        let (clean, identify, enrolled, allow_barge_in) = {
            let a = app.lock().unwrap();
            (
                a.config.routing.voice_isolation,
                a.speaker_filter.enabled,
                a.speaker_filter.count >= 3,
                a.config.routing.voice_barge_in,
            )
        };
        let tts_now = voice_os_voice::tts::speech_active();
        if tts_now != was_tts_active {
            barge_in.reset();
            was_tts_active = tts_now;
        }
        if enrollment.is_some_and(|e| e != identify) {
            if active { exchange(json!({"clear":true}))?; }
            active = false;
            enrollment = None;
            prefix.clear();
            length = 0;
            continue;
        }
        if tts_now {
            if active {
                exchange(json!({"clear":true}))?;
                active = false;
                enrollment = None;
                length = 0;
            }
            prefix.clear();
            // Do not allow barge-in during voice enrollment samples so speaker bleed cannot corrupt voiceprints.
            if allow_barge_in && (!identify || enrolled) {
                if let voice_os_voice::BargeInOutcome::InterruptWithSpeech(onset_frames) =
                    barge_in.observe_during_playback(&chunk.pcm_f32_16k)
                {
                    voice_os_voice::tts::interrupt();
                    was_tts_active = false;
                    barge_in.reset();
                    {
                        let mut a = app.lock().unwrap();
                        a.status_banner = "Interrupted speech — listening…".into();
                        a.bump_rev();
                    }
                    enrollment = Some(identify);
                    active = true;
                    quiet = 0;
                    length = 0;
                    for samples in onset_frames {
                        length += samples.len();
                        exchange(json!({"pcm":samples,"clean":clean}))?;
                    }
                }
            }
            continue;
        }
        if !active && !chunk.speech_active {
            if prefix.len() == 3 { prefix.pop_front(); }
            prefix.push_back(chunk.pcm_f32_16k);
            continue;
        }
        if !active {
            enrollment = Some(identify);
            active = true;
            for samples in prefix.drain(..) { exchange(json!({"pcm":samples,"clean":clean}))?; }
        }
        quiet = if chunk.speech_active { 0 } else { quiet+1 };
        length += chunk.pcm_f32_16k.len();
        let finish = quiet >= 3 || length >= 192000;
        let mut result = exchange(json!({"pcm":chunk.pcm_f32_16k,"finish":finish,"clean":clean,"identify":identify,"enrolled":enrolled}))?;
        let text = result["text"].as_str().unwrap_or("").trim().to_owned();
        if !finish {
            if !identify && !text.is_empty() {
                let mut a = app.lock().unwrap();
                a.status_banner = format!("Hearing… {text}");
                a.bump_rev();
            }
            continue;
        }
        active = false;
        enrollment = None;
        length = 0;
        if text.is_empty() || stop.load(Ordering::Acquire) { continue; }
        {
            let mut a = app.lock().unwrap();
            if a.speaker_filter.enabled != identify { continue; }
            if let Err(reason) = a.speaker_filter.accept_embedding(serde_json::from_value(result["embedding"].take())?) {
                a.status_banner = reason;
                a.bump_rev();
                continue;
            }
        }
        rt.block_on(crate::fallback::handle_text_with_llm(app.clone(),text,stop.clone()));
        while mic.try_recv().is_ok() {}
    }
    let _ = worker.kill();
    let _ = worker.wait();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_neural_dir_even_outside_exe_folder() {
        let dir = resolve_neural_dir().expect("neural dir should resolve via workspace fallback");
        assert!(dir.join("voice.cjs").is_file());
    }
}
