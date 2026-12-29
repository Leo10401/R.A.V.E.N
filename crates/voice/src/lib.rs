pub mod cpu_vad;
pub mod gemini_live;
pub mod mic;
pub mod ogg_opus;
pub mod personaplex;
pub mod speaker;
pub mod stt;
pub mod tts;
pub mod whisper_local;

use anyhow::Result;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum VoiceEvent {
    Ready,
    AudioOut { opus_or_pcm: Vec<u8> },
    AssistantMonologue(String),
    UserTranscript(String),
    BargeInDetected,
    Error(String),
}

#[async_trait]
pub trait VoiceBackend: Send + Sync {
    fn name(&self) -> &str;
    fn requires_gpu(&self) -> bool;
    fn supports_full_duplex(&self) -> bool;
    async fn health_check(&self) -> Result<String>;
}

pub use cpu_vad::{BargeInDetector, BargeInOutcome, CpuHybridVoiceBackend, SilenceGateVad};
pub use gemini_live::GeminiLiveBackend;
pub use mic::{
    encode_wav_16k_mono, list_input_devices, normalize_speech_samples, pcm_f32_to_i16_le,
    start_live_mic, MicAudioChunk, MicTelemetry,
};
pub use ogg_opus::{OggOpusStreamDecoder, OggOpusStreamEncoder};
pub use personaplex::{PersonaPlexBackend, PersonaPlexFrame, PERSONAPLEX_VOICES};
pub use speaker::start_live_speaker;
pub use stt::transcribe_wav_windows;
pub use tts::speak_text_nonblocking;
pub use whisper_local::{
    prewarm_local_whisper, shutdown_local_whisper, transcribe_wav_local_whisper,
    LOCAL_WHISPER_MODELS,
};
