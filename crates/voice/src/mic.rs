use crate::cpu_vad::SilenceGateVad;
use anyhow::{anyhow, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use tokio::sync::mpsc;

/// Live microphone metrics + 8-band real-time spectrogram shared lock-free with the Rune UI.
#[derive(Debug, Default)]
pub struct MicTelemetry {
    /// Current RMS energy encoded as f32 bits (0.0..1.0).
    level_bits: AtomicU32,
    /// 8 frequency-band energies (0.0..1.0) for the hidden-mode voice spectrogram.
    band_bits: [AtomicU32; 8],
    pub speech_active: AtomicBool,
    pub running: AtomicBool,
    pub isolation: AtomicBool,
}

impl MicTelemetry {
    pub fn level(&self) -> f32 {
        f32::from_bits(self.level_bits.load(Ordering::Relaxed))
    }

    pub fn set_level(&self, lvl: f32) {
        self.level_bits
            .store(lvl.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
    }

    pub fn bands(&self) -> [f32; 8] {
        let mut out = [0.0_f32; 8];
        for (i, slot) in self.band_bits.iter().enumerate() {
            out[i] = f32::from_bits(slot.load(Ordering::Relaxed));
        }
        out
    }

    pub fn set_bands(&self, bands: [f32; 8]) {
        for (slot, val) in self.band_bits.iter().zip(bands.iter()) {
            slot.store(val.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
        }
    }

    pub fn is_speech(&self) -> bool {
        self.speech_active.load(Ordering::Relaxed)
    }
}

// Continuous 16 kHz filter state. Estimate the quiet level independently
// in each band so a fan doesn't close the gate on higher speech frequencies.
#[derive(Default)]
struct Cleaner {
    low: [f32; 5],
    floor: [f32; 4],
    gain: [f32; 4],
}

impl Cleaner {
    fn process(&mut self, pcm: &mut [f32]) {
        for block in pcm.chunks_mut(160) {
            let mut bands = [[0.0f32; 4]; 160];
            let mut power = [0.0; 4];
            for (row, &sample) in bands.iter_mut().zip(block.iter()) {
                for (v, a) in self.low.iter_mut().zip([0.039, 0.13, 0.32, 0.62, 0.91]) {
                    *v += a * (sample - *v);
                }
                for i in 0..4 {
                    row[i] = self.low[i+1] - self.low[i];
                    power[i] += row[i] * row[i];
                }
            }
            for i in 0..4 {
                let rms = (power[i] / block.len() as f32).sqrt();
                let floor = self.floor[i].max(0.0003);
                let rate = if rms < floor { 0.2 } else { 0.008 };
                self.floor[i] = floor + rate * (rms.min(0.015) - floor);
                let target = (1.0 - (floor / rms.max(1e-6)).powi(2)).clamp(0.12, 1.0);
                let speed = if target > self.gain[i] { 0.95 } else { 0.15 };
                self.gain[i] += speed * (target - self.gain[i]);
            }
            for (out, row) in block.iter_mut().zip(bands) {
                *out = row.iter().zip(self.gain).map(|(v,g)| v*g).sum();
            }
        }
    }
}

#[test]
fn isolation_suppresses_stationary_noise_and_passes_onsets() {
    let mut cleaner = Cleaner::default();
    let mut samples: Vec<f32> = (0..64000).map(|i| 0.005*(i as f32*0.08).sin()).collect();
    cleaner.process(&mut samples);
    assert!(samples[60000..].iter().all(|v| v.abs() < 0.0015));
    let mut speech: Vec<f32> = (0..1600).map(|i| 0.06*(i as f32*0.5).sin()).collect();
    cleaner.process(&mut speech);
    assert!(speech.iter().any(|v| v.abs() > 0.025));
}

/// Computes 8 lightweight voice-band energies (180Hz..4200Hz) via Goertzel DFT in <0.05ms on CPU.
fn compute_voice_bands(samples: &[f32], sample_rate: f32) -> [f32; 8] {
    const FREQS: [f32; 8] = [180.0, 320.0, 520.0, 820.0, 1250.0, 1850.0, 2700.0, 3900.0];
    let n = samples.len().min(512);
    if n == 0 {
        return [0.0; 8];
    }
    let slice = &samples[..n];
    let mut out = [0.0_f32; 8];
    for (i, &freq) in FREQS.iter().enumerate() {
        let omega = 2.0 * std::f32::consts::PI * freq / sample_rate;
        let coeff = 2.0 * omega.cos();
        let mut s_prev = 0.0_f32;
        let mut s_prev2 = 0.0_f32;
        for &x in slice {
            let s = x + coeff * s_prev - s_prev2;
            s_prev2 = s_prev;
            s_prev = s;
        }
        let power = (s_prev2 * s_prev2 + s_prev * s_prev - coeff * s_prev * s_prev2).max(0.0);
        let mag = (power.sqrt() / (n as f32 * 0.25)).clamp(0.0, 1.0);
        out[i] = (mag * 2.4).clamp(0.0, 1.0);
    }
    out
}

/// Chunk of 16 kHz mono PCM captured from the user's microphone.
#[derive(Debug, Clone)]
pub struct MicAudioChunk {
    pub pcm_f32_16k: Vec<f32>,
    pub speech_active: bool,
    pub rms: f32,
}

/// Lists available OS microphone input device names with the OS default device FIRST,
/// so index 0 is always the user's active default Windows microphone (not Stereo Mix / Line In).
pub fn list_input_devices() -> Vec<String> {
    let host = cpal::default_host();
    let default_name = host
        .default_input_device()
        .and_then(|d| d.name().ok());

    let mut out = Vec::new();
    if let Some(ref def) = default_name {
        out.push(def.clone());
    }
    if let Ok(devs) = host.input_devices() {
        for d in devs {
            if let Ok(name) = d.name() {
                if !out.contains(&name) {
                    out.push(name);
                }
            }
        }
    }
    out
}

/// Linear-interpolation fractional resampler converting interleaved multi-channel PCM at `src_rate`
/// into exact 16,000 Hz mono PCM (fixes 44.1 kHz -> 22.05 kHz pitch/FFT distortion).
pub fn resample_to_16k_mono(
    interleaved: &[f32],
    channels: usize,
    src_rate: u32,
    phase: &mut f64,
    out: &mut Vec<f32>,
) {
    let ch = channels.max(1);
    let total_frames = interleaved.len() / ch;
    if total_frames == 0 {
        return;
    }
    let step = (src_rate as f64 / 16_000.0).max(0.1);
    let mono_at = |frame_idx: usize| -> f32 {
        let base = frame_idx * ch;
        let end = (base + ch).min(interleaved.len());
        let sum: f32 = interleaved[base..end].iter().copied().sum();
        sum / ((end - base).max(1) as f32)
    };

    while (*phase as usize) < total_frames {
        let idx0 = *phase as usize;
        let frac = (*phase - idx0 as f64) as f32;
        let s0 = mono_at(idx0);
        let s1 = if idx0 + 1 < total_frames {
            mono_at(idx0 + 1)
        } else {
            s0
        };
        out.push(s0 + (s1 - s0) * frac);
        *phase += step;
    }
    *phase -= total_frames as f64;
    if *phase < 0.0 {
        *phase = 0.0;
    }
}

/// Starts a real `cpal` microphone stream on a dedicated OS thread, resampling accurately to 16 kHz mono,
/// applying the local SilenceGateVad (0-idle-burn), and forwarding active chunks over `tx`.
pub fn start_live_mic(
    preferred_device: Option<String>,
    telemetry: Arc<MicTelemetry>,
    stop_flag: Arc<AtomicBool>,
    tx: mpsc::Sender<MicAudioChunk>,
) -> Result<std::thread::JoinHandle<()>> {
    let host = cpal::default_host();
    let device = if let Some(ref name) = preferred_device {
        host.input_devices()?
            .find(|d| d.name().map(|n| n == *name).unwrap_or(false))
            .or_else(|| host.default_input_device())
    } else {
        host.default_input_device()
    }
    .ok_or_else(|| anyhow!("No microphone input device found on this system"))?;

    let config = device.default_input_config()?;
    let sample_rate = config.sample_rate().0;
    let channels = config.channels() as usize;
    let sample_format = config.sample_format();
    let stream_cfg: cpal::StreamConfig = config.into();

    let (startup_tx, startup_rx) = std::sync::mpsc::sync_channel(1);
    let handle = std::thread::spawn(move || {
        telemetry.running.store(true, Ordering::Relaxed);
        let stop_loop = stop_flag.clone();
        let telemetry_cb = telemetry.clone();
        let mut vad = SilenceGateVad::new(0.003, 6);
        let mut cleaner = Cleaner::default();
        let mut accum_16k: Vec<f32> = Vec::with_capacity(1600);
        let mut resample_phase = 0.0_f64;

        let mut process_f32 = move |samples: &[f32]| {
            if stop_flag.load(Ordering::Relaxed) {
                return;
            }
            resample_to_16k_mono(samples, channels, sample_rate, &mut resample_phase, &mut accum_16k);

            if accum_16k.len() >= 1600 {
                if telemetry_cb.isolation.load(Ordering::Relaxed) {
                    cleaner.process(&mut accum_16k);
                } else {
                    cleaner = Cleaner::default();
                }
                let sum_sq: f32 = accum_16k.iter().map(|s| s * s).sum();
                let rms = (sum_sq / accum_16k.len() as f32).sqrt();
                let speech = vad.is_speech(&accum_16k);
                let bands = compute_voice_bands(&accum_16k, 16_000.0);
                telemetry_cb.set_level((rms * 14.0).min(1.0));
                telemetry_cb.set_bands(bands);
                telemetry_cb.speech_active.store(speech, Ordering::Relaxed);

                let chunk = MicAudioChunk {
                    pcm_f32_16k: std::mem::take(&mut accum_16k),
                    speech_active: speech,
                    rms,
                };
                let _ = tx.try_send(chunk);
            }
        };

        let err_fn = |err| tracing::warn!("cpal input stream error: {err}");
        let stream_res = match sample_format {
            cpal::SampleFormat::F32 => {
                device.build_input_stream(&stream_cfg, move |d: &[f32], _| process_f32(d), err_fn, None)
            }
            cpal::SampleFormat::I16 => device.build_input_stream(
                &stream_cfg,
                move |d: &[i16], _| {
                    let converted: Vec<f32> = d.iter().map(|&s| s as f32 / 32768.0).collect();
                    process_f32(&converted);
                },
                err_fn,
                None,
            ),
            cpal::SampleFormat::U16 => device.build_input_stream(
                &stream_cfg,
                move |d: &[u16], _| {
                    let converted: Vec<f32> =
                        d.iter().map(|&s| (s as f32 - 32768.0) / 32768.0).collect();
                    process_f32(&converted);
                },
                err_fn,
                None,
            ),
            _ => Err(cpal::BuildStreamError::StreamConfigNotSupported),
        };

        match stream_res {
            Ok(stream) => match stream.play() {
                Ok(()) => {
                    let _ = startup_tx.send(Ok(()));
                    while !stop_loop.load(Ordering::Relaxed) {
                        std::thread::sleep(std::time::Duration::from_millis(50));
                    }
                }
                Err(err) => {
                    let _ = startup_tx.send(Err(format!(
                        "Failed to start microphone stream: {err}"
                    )));
                }
            },
            Err(err) => {
                let _ = startup_tx.send(Err(format!("Failed to create microphone stream: {err}")));
            }
        }

        telemetry.set_level(0.0);
        telemetry.set_bands([0.0; 8]);
        telemetry.speech_active.store(false, Ordering::Relaxed);
        telemetry.running.store(false, Ordering::Relaxed);
    });

    match startup_rx.recv() {
        Ok(Ok(())) => Ok(handle),
        Ok(Err(err)) => {
            let _ = handle.join();
            Err(anyhow!(err))
        }
        Err(err) => {
            let _ = handle.join();
            Err(anyhow!(
                "Microphone startup worker exited before the stream was ready: {err}"
            ))
        }
    }
}

/// Converts 16 kHz mono f32 PCM to little-endian 16-bit PCM bytes (for Gemini Live & WAV STT).
pub fn pcm_f32_to_i16_le(samples: &[f32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(samples.len() * 2);
    for &s in samples {
        let clamped = (s.clamp(-1.0, 1.0) * 32767.0) as i16;
        out.extend_from_slice(&clamped.to_le_bytes());
    }
    out
}

/// Cleans raw 16 kHz microphone audio before Speech-to-Text:
/// 1. Removes DC offset
/// 2. Cuts sub-75 Hz laptop fan / desk rumble (1st-order high-pass filter @ 16 kHz)
/// 3. Normalizes quiet speech up to -1.4 dBFS (0.85 peak, capped at 20x gain) so quiet mics transcribe cleanly.
pub fn normalize_speech_samples(samples: &[f32]) -> Vec<f32> {
    if samples.is_empty() {
        return Vec::new();
    }
    let mean = samples.iter().copied().sum::<f32>() / (samples.len() as f32);

    // 1st-order high-pass filter (~75 Hz cutoff at 16 kHz: alpha = 0.971)
    let alpha = 0.971_f32;
    let mut filtered = Vec::with_capacity(samples.len());
    let mut prev_x = samples[0] - mean;
    let mut prev_y = 0.0_f32;
    let mut peak = 0.0_f32;

    for &raw in samples {
        let x = raw - mean;
        let y = alpha * (prev_y + x - prev_x);
        prev_x = x;
        prev_y = y;
        let ay = y.abs();
        if ay > peak {
            peak = ay;
        }
        filtered.push(y);
    }

    if peak >= 0.003 {
        let gain = (0.85 / peak).clamp(1.0, 20.0);
        for s in &mut filtered {
            *s = (*s * gain).clamp(-0.98, 0.98);
        }
    }
    filtered
}

/// Wraps 16 kHz mono f32 PCM samples into a normalized, rumble-filtered RIFF/WAV byte buffer
/// (16-bit PCM, 1 ch, 16000 Hz) for Local Whisper / Groq Whisper STT.
pub fn encode_wav_16k_mono(samples: &[f32]) -> Vec<u8> {
    let cleaned = normalize_speech_samples(samples);
    let pcm = pcm_f32_to_i16_le(&cleaned);
    let data_len = pcm.len() as u32;
    let riff_len = 36 + data_len;
    let mut wav = Vec::with_capacity(44 + pcm.len());
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&riff_len.to_le_bytes());
    wav.extend_from_slice(b"WAVE");
    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&16u32.to_le_bytes()); // PCM chunk size
    wav.extend_from_slice(&1u16.to_le_bytes()); // PCM format
    wav.extend_from_slice(&1u16.to_le_bytes()); // 1 channel (mono)
    wav.extend_from_slice(&16_000u32.to_le_bytes()); // 16 kHz
    wav.extend_from_slice(&(16_000u32 * 2).to_le_bytes()); // byte rate
    wav.extend_from_slice(&2u16.to_le_bytes()); // block align
    wav.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_len.to_le_bytes());
    wav.extend_from_slice(&pcm);
    wav
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resamples_44100_hz_stereo_accurately_to_16000_hz_mono() {
        // 1 second of 44.1 kHz stereo audio should resample to ~16,000 mono samples (not 22,050!).
        let interleaved = vec![0.5_f32; 44_100 * 2];
        let mut phase = 0.0;
        let mut out = Vec::new();
        resample_to_16k_mono(&interleaved, 2, 44_100, &mut phase, &mut out);
        assert!(
            (out.len() as i32 - 16_000).abs() <= 2,
            "expected ~16000 samples, got {}",
            out.len()
        );
        assert!((out[0] - 0.5).abs() < 1e-5);
    }

    #[test]
    fn encodes_valid_16k_wav_header() {
        let wav = encode_wav_16k_mono(&[0.0, 0.5, -0.5, 0.25]);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(wav.len(), 44 + 8);
    }
}
