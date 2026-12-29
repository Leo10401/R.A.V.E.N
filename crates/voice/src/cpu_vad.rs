use crate::VoiceBackend;
use anyhow::Result;
use async_trait::async_trait;

/// Ultra-light CPU Voice Activity Detector (Adaptive Noise Floor + Zero-Idle-Burn Gate).
/// Automatically adapts to quiet laptop mics AND noisy fans so speech triggers reliably and
/// always returns to silence after the user stops speaking.
pub struct SilenceGateVad {
    min_rms_threshold: f32,
    noise_floor: f32,
    consecutive_active: u32,
    hangover_frames: u32,
    hangover_remaining: u32,
}

impl SilenceGateVad {
    pub fn new(min_rms_threshold: f32, hangover_frames: u32) -> Self {
        Self {
            min_rms_threshold,
            noise_floor: (min_rms_threshold * 0.4).max(0.002),
            consecutive_active: 0,
            hangover_frames,
            hangover_remaining: 0,
        }
    }

    /// Evaluates a 16kHz PCM f32 audio frame; returns true only when human speech energy is active.
    pub fn is_speech(&mut self, pcm_samples: &[f32]) -> bool {
        if pcm_samples.is_empty() {
            return false;
        }
        let sum_sq: f32 = pcm_samples.iter().map(|s| s * s).sum();
        let rms = (sum_sq / pcm_samples.len() as f32).sqrt();
        let adaptive_thresh = (self.noise_floor * 2.4).max(self.min_rms_threshold);

        if rms >= adaptive_thresh {
            self.consecutive_active += 1;
            self.hangover_remaining = self.hangover_frames;
            // Slowly track sustained ambient hum if active for >4s so constant fan noise never locks VAD open
            if self.consecutive_active > 40 {
                self.noise_floor = self.noise_floor * 0.92 + rms * 0.08;
            }
            true
        } else if self.hangover_remaining > 0 {
            self.hangover_remaining -= 1;
            true
        } else {
            self.consecutive_active = 0;
            // Smoothly update background noise floor during quiet frames
            self.noise_floor = (self.noise_floor * 0.90 + rms * 0.10).clamp(0.001, 0.08);
            false
        }
    }
}

/// Echo-aware voice barge-in detector active during assistant TTS playback.
/// Tracks far-field speaker bleed (`echo_floor_rms`) and distinguishes deliberate near-field
/// human speech using energy ratio over echo floor, voiced zero-crossing bounds, and sub-frame
/// impulse rejection (ignoring brief keyboard/mouse clicks), while preserving onset frames so
/// the interrupting command's first syllables are never lost.
pub struct BargeInDetector {
    min_barge_rms: f32,
    echo_ratio: f32,
    echo_floor_rms: f32,
    playback_frames_seen: u32,
    settle_frames: u32,
    confirm_frames: u32,
    consecutive_voiced: u32,
    onset_buffer: Vec<Vec<f32>>,
}

#[derive(Debug, PartialEq)]
pub enum BargeInOutcome {
    /// No deliberate user interruption detected; continue TTS playback.
    IgnoreEcho,
    /// Deliberate user speech confirmed! Contains the buffered onset frames (including current frame).
    InterruptWithSpeech(Vec<Vec<f32>>),
}

impl Default for BargeInDetector {
    fn default() -> Self {
        Self::new(0.044, 2.25, 2, 2)
    }
}

impl BargeInDetector {
    pub fn new(
        min_barge_rms: f32,
        echo_ratio: f32,
        settle_frames: u32,
        confirm_frames: u32,
    ) -> Self {
        Self {
            min_barge_rms,
            echo_ratio: echo_ratio.max(1.5),
            echo_floor_rms: 0.012,
            playback_frames_seen: 0,
            settle_frames,
            confirm_frames: confirm_frames.max(1),
            consecutive_voiced: 0,
            onset_buffer: Vec::with_capacity(4),
        }
    }

    /// Resets detector state whenever TTS playback finishes or starts a new turn.
    pub fn reset(&mut self) {
        self.echo_floor_rms = 0.012;
        self.playback_frames_seen = 0;
        self.consecutive_voiced = 0;
        self.onset_buffer.clear();
    }

    /// Processes a 16kHz mono PCM chunk (~100ms = 1,600 samples) captured while TTS is active.
    pub fn observe_during_playback(&mut self, pcm: &[f32]) -> BargeInOutcome {
        if pcm.len() < 160 {
            return BargeInOutcome::IgnoreEcho;
        }
        self.playback_frames_seen = self.playback_frames_seen.saturating_add(1);

        let n = pcm.len() as f32;
        let total_energy: f32 = pcm.iter().map(|s| s * s).sum();
        let rms = (total_energy / n).sqrt();

        // Initial playback settle window (~200ms): calibrate initial speaker bleed floor without triggering.
        if self.playback_frames_seen <= self.settle_frames {
            self.echo_floor_rms = if self.playback_frames_seen == 1 {
                rms.clamp(0.003, 0.25)
            } else {
                (self.echo_floor_rms * 0.60 + rms * 0.40).clamp(0.003, 0.25)
            };
            return BargeInOutcome::IgnoreEcho;
        }

        // Voiced speech spectral cues:
        // 1. Zero-crossing rate (human voiced speech @ 16kHz sits around 0.012..0.32; pure DC thumps <0.008, white hiss >0.42).
        let mut crossings = 0usize;
        for pair in pcm.windows(2) {
            if (pair[0] >= 0.0) != (pair[1] >= 0.0) {
                crossings += 1;
            }
        }
        let zcr = crossings as f32 / (pcm.len() - 1).max(1) as f32;
        let plausible_voice_zcr = (0.010..=0.34).contains(&zcr);

        // 2. Impulse / keyboard-click rejection: split frame into 8 sub-windows and verify that
        //    energy is sustained across speech vowels rather than concentrated >78% in one transient spike.
        let sub_len = (pcm.len() / 8).max(1);
        let mut max_sub_energy = 0.0_f32;
        let mut active_subs = 0usize;
        let sub_floor = (total_energy / 8.0) * 0.25;
        for sub in pcm.chunks(sub_len) {
            let e: f32 = sub.iter().map(|s| s * s).sum();
            if e > max_sub_energy {
                max_sub_energy = e;
            }
            if e >= sub_floor && total_energy > 0.0 {
                active_subs += 1;
            }
        }
        let is_sustained_voice =
            total_energy > 0.0 && (max_sub_energy / total_energy) < 0.72 && active_subs >= 4;

        let dynamic_thresh = (self.echo_floor_rms * self.echo_ratio).max(self.min_barge_rms);

        if rms >= dynamic_thresh && plausible_voice_zcr && is_sustained_voice {
            self.consecutive_voiced += 1;
            self.onset_buffer.push(pcm.to_vec());
            if self.consecutive_voiced >= self.confirm_frames {
                let captured = std::mem::take(&mut self.onset_buffer);
                self.consecutive_voiced = 0;
                return BargeInOutcome::InterruptWithSpeech(captured);
            }
            BargeInOutcome::IgnoreEcho
        } else {
            self.consecutive_voiced = 0;
            self.onset_buffer.clear();
            // Update rolling speaker-echo floor smoothly on sustained non-barge frames only;
            // never let rejected transient clicks/thumps inflate the echo floor!
            if is_sustained_voice || rms <= self.echo_floor_rms {
                let capped_rms = rms.min((self.echo_floor_rms * 1.45).max(0.04));
                self.echo_floor_rms =
                    (self.echo_floor_rms * 0.84 + capped_rms * 0.16).clamp(0.003, 0.20);
            }
            BargeInOutcome::IgnoreEcho
        }
    }
}

/// 0-GPU CPU Voice Pipeline: Local VAD + Groq Free Whisper / local Moonshine STT + Kokoro-82M CPU TTS.
pub struct CpuHybridVoiceBackend {
    pub kokoro_voice_preset: String,
    pub use_groq_free_whisper: bool,
}

impl CpuHybridVoiceBackend {
    pub fn new(kokoro_voice_preset: impl Into<String>, use_groq_free_whisper: bool) -> Self {
        Self {
            kokoro_voice_preset: kokoro_voice_preset.into(),
            use_groq_free_whisper,
        }
    }
}

#[async_trait]
impl VoiceBackend for CpuHybridVoiceBackend {
    fn name(&self) -> &str {
        "0-GPU CPU Hybrid (Silero/RMS VAD + Groq/Local STT + Kokoro-82M CPU Voice)"
    }

    fn requires_gpu(&self) -> bool {
        false
    }

    fn supports_full_duplex(&self) -> bool {
        true // Simulated full-duplex via instant local echo-aware barge-in cut-off
    }

    async fn health_check(&self) -> Result<String> {
        Ok(format!(
            "0-GPU CPU voice ready (preset={}, groq_whisper={})",
            self.kokoro_voice_preset, self.use_groq_free_whisper
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synth_voice_frame(amp: f32, freq_hz: f32, samples: usize) -> Vec<f32> {
        (0..samples)
            .map(|i| {
                let t = i as f32 / 16_000.0;
                // Fundamental + 2nd harmonic simulating human voiced formant
                amp * ((2.0 * std::f32::consts::PI * freq_hz * t).sin() * 0.75
                    + (2.0 * std::f32::consts::PI * (freq_hz * 2.1) * t).sin() * 0.25)
            })
            .collect()
    }

    #[test]
    fn vad_blocks_silence_and_triggers_on_speech() {
        let mut vad = SilenceGateVad::new(0.02, 2);
        let silence = vec![0.001_f32; 320];
        let speech = vec![0.15_f32; 320];
        assert!(!vad.is_speech(&silence));
        assert!(vad.is_speech(&speech));
        assert!(vad.is_speech(&silence)); // hangover 1
        assert!(vad.is_speech(&silence)); // hangover 2
        assert!(!vad.is_speech(&silence)); // back to 0-idle-burn
    }

    #[test]
    fn barge_in_ignores_silence_steady_speaker_echo_and_clicks_but_interrupts_on_user_speech() {
        let mut det = BargeInDetector::default();

        // 1. Headphones / silence during TTS -> 0 false triggers:
        let silence = vec![0.0015_f32; 1600];
        for _ in 0..8 {
            assert_eq!(det.observe_during_playback(&silence), BargeInOutcome::IgnoreEcho);
        }

        // Deliberate speech on headphones (amp ~0.09, ~220Hz) interrupts in 2 frames (~200ms) and preserves both frames!
        let user_voice = synth_voice_frame(0.095, 210.0, 1600);
        assert_eq!(det.observe_during_playback(&user_voice), BargeInOutcome::IgnoreEcho);
        match det.observe_during_playback(&user_voice) {
            BargeInOutcome::InterruptWithSpeech(frames) => assert_eq!(frames.len(), 2),
            other => panic!("Expected barge-in trigger on headphones, got {other:?}"),
        }

        // 2. Open laptop speakers bleeding TTS into mic at steady moderate RMS (~0.05) -> 0 false triggers:
        det.reset();
        let speaker_echo = synth_voice_frame(0.065, 190.0, 1600);
        for i in 0..15 {
            // Mild +-15% syllabic modulation from speaker output must NOT self-interrupt:
            let mod_echo = synth_voice_frame(0.065 * (1.0 + 0.14 * ((i as f32).sin())), 190.0, 1600);
            assert_eq!(
                det.observe_during_playback(&mod_echo),
                BargeInOutcome::IgnoreEcho,
                "Speaker bleed self-triggered at frame {i}"
            );
        }
        let _ = speaker_echo;

        // 3. Loud sharp keyboard/mouse click impulse (high peak in 5ms, silent elsewhere) -> 0 false triggers:
        let mut click = vec![0.01_f32; 1600];
        for s in &mut click[100..160] {
            *s = 0.65;
        }
        assert_eq!(det.observe_during_playback(&click), BargeInOutcome::IgnoreEcho);
        assert_eq!(det.observe_during_playback(&click), BargeInOutcome::IgnoreEcho);

        // 4. User speaks deliberately over speaker playback (overlapping speech, near-field amp ~0.22) -> interrupts cleanly!
        let overlap_speech = synth_voice_frame(0.22, 240.0, 1600);
        assert_eq!(det.observe_during_playback(&overlap_speech), BargeInOutcome::IgnoreEcho);
        match det.observe_during_playback(&overlap_speech) {
            BargeInOutcome::InterruptWithSpeech(frames) => assert_eq!(frames.len(), 2),
            other => panic!("Expected barge-in trigger over speaker bleed, got {other:?}"),
        }
    }
}
