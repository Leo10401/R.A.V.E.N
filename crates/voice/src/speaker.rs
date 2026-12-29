use anyhow::{anyhow, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc;

/// Starts a real `cpal` speaker playback thread that receives 24 kHz mono f32 PCM chunks
/// (from PersonaPlex / Gemini Live / Kokoro) and resamples cleanly to the OS speaker's native rate.
pub fn start_live_speaker(
    stop_flag: Arc<AtomicBool>,
    mut pcm_24k_rx: mpsc::Receiver<Vec<f32>>,
) -> Result<std::thread::JoinHandle<()>> {
    let host = cpal::default_host();
    let device = host
        .default_output_device()
        .ok_or_else(|| anyhow!("No audio output (speaker) device found on this system"))?;

    let config = device.default_output_config()?;
    let out_rate = config.sample_rate().0;
    let channels = config.channels() as usize;
    let sample_format = config.sample_format();
    let stream_cfg: cpal::StreamConfig = config.into();

    let queue: Arc<Mutex<VecDeque<f32>>> = Arc::new(Mutex::new(VecDeque::with_capacity(24_000)));
    let queue_writer = queue.clone();
    let stop_reader = stop_flag.clone();

    // Background pump: resamples incoming 24 kHz mono PCM to speaker native rate and pushes to ring queue.
    std::thread::spawn(move || {
        let step = 24_000.0 / (out_rate.max(8_000) as f64);
        let mut phase = 0.0_f64;
        while let Some(chunk_24k) = pcm_24k_rx.blocking_recv() {
            if stop_reader.load(Ordering::Relaxed) {
                break;
            }
            if chunk_24k.is_empty() {
                continue;
            }
            let len = chunk_24k.len();
            let mut resampled = Vec::with_capacity((len as f64 / step) as usize + 4);
            while (phase as usize) < len {
                let idx0 = phase as usize;
                let frac = (phase - idx0 as f64) as f32;
                let s0 = chunk_24k[idx0];
                let s1 = if idx0 + 1 < len { chunk_24k[idx0 + 1] } else { s0 };
                resampled.push(s0 + (s1 - s0) * frac);
                phase += step;
            }
            phase -= len as f64;
            if phase < 0.0 {
                phase = 0.0;
            }

            if let Ok(mut q) = queue_writer.lock() {
                // Keep max ~1.5s latency buffer so audio never drifts behind real time.
                let max_samples = (out_rate as usize) * 3 / 2;
                while q.len() + resampled.len() > max_samples {
                    q.pop_front();
                }
                q.extend(resampled);
            }
        }
    });

    let handle = std::thread::spawn(move || {
        let stop_loop = stop_flag.clone();
        let err_fn = |err| tracing::warn!("cpal output stream error: {err}");

        let stream_res = match sample_format {
            cpal::SampleFormat::F32 => {
                let q = queue.clone();
                device.build_output_stream(
                    &stream_cfg,
                    move |data: &mut [f32], _| {
                        let mut guard = q.lock().unwrap();
                        for frame in data.chunks_mut(channels) {
                            let s = guard.pop_front().unwrap_or(0.0);
                            for ch in frame.iter_mut() {
                                *ch = s;
                            }
                        }
                    },
                    err_fn,
                    None,
                )
            }
            cpal::SampleFormat::I16 => {
                let q = queue.clone();
                device.build_output_stream(
                    &stream_cfg,
                    move |data: &mut [i16], _| {
                        let mut guard = q.lock().unwrap();
                        for frame in data.chunks_mut(channels) {
                            let s = (guard.pop_front().unwrap_or(0.0).clamp(-1.0, 1.0) * 32767.0)
                                as i16;
                            for ch in frame.iter_mut() {
                                *ch = s;
                            }
                        }
                    },
                    err_fn,
                    None,
                )
            }
            cpal::SampleFormat::U16 => {
                let q = queue.clone();
                device.build_output_stream(
                    &stream_cfg,
                    move |data: &mut [u16], _| {
                        let mut guard = q.lock().unwrap();
                        for frame in data.chunks_mut(channels) {
                            let s = ((guard.pop_front().unwrap_or(0.0).clamp(-1.0, 1.0) + 1.0)
                                * 32767.5) as u16;
                            for ch in frame.iter_mut() {
                                *ch = s;
                            }
                        }
                    },
                    err_fn,
                    None,
                )
            }
            _ => Err(cpal::BuildStreamError::StreamConfigNotSupported),
        };

        if let Ok(stream) = stream_res {
            if stream.play().is_ok() {
                while !stop_loop.load(Ordering::Relaxed) {
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
            }
        }
    });

    Ok(handle)
}
