use crate::mic::MicAudioChunk;
use crate::ogg_opus::{OggOpusStreamDecoder, OggOpusStreamEncoder};
use crate::{VoiceBackend, VoiceEvent};
use anyhow::{anyhow, Result};
use async_trait::async_trait;
use futures_util::{SinkExt, StreamExt};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc;
use tokio_tungstenite::{connect_async, tungstenite::Message};
use url::Url;
use voice_os_core::config::PersonaPlexConfig;

/// Complete list of all 18 official NVIDIA PersonaPlex `.pt` voice conditioning presets.
pub const PERSONAPLEX_VOICES: &[&str] = &[
    "NATF0.pt", "NATF1.pt", "NATF2.pt", "NATF3.pt",
    "NATM0.pt", "NATM1.pt", "NATM2.pt", "NATM3.pt",
    "VARF0.pt", "VARF1.pt", "VARF2.pt", "VARF3.pt", "VARF4.pt",
    "VARM0.pt", "VARM1.pt", "VARM2.pt", "VARM3.pt", "VARM4.pt",
];

/// Binary frame prefixes defined by NVIDIA PersonaPlex / Moshi `/api/chat` WebSocket protocol.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PersonaPlexFrame {
    Ready,                      // 0x00
    Audio(Vec<u8>),             // 0x01 (24 kHz Ogg-Opus stream pages)
    InnerMonologueText(String), // 0x02 (Assistant's spoken inner monologue)
    Error(String),              // 0x05
    Unknown(u8, Vec<u8>),
}

impl PersonaPlexFrame {
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let (&kind, payload) = bytes.split_first()?;
        Some(match kind {
            0x00 => Self::Ready,
            0x01 => Self::Audio(payload.to_vec()),
            0x02 => Self::InnerMonologueText(String::from_utf8_lossy(payload).into_owned()),
            0x05 => Self::Error(String::from_utf8_lossy(payload).into_owned()),
            other => Self::Unknown(other, payload.to_vec()),
        })
    }

    pub fn encode_audio(ogg_opus_payload: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(ogg_opus_payload.len() + 1);
        out.push(0x01);
        out.extend_from_slice(ogg_opus_payload);
        out
    }
}

pub struct PersonaPlexBackend {
    pub config: PersonaPlexConfig,
}

impl PersonaPlexBackend {
    pub fn new(config: PersonaPlexConfig) -> Self {
        Self { config }
    }

    /// Normalizes the user-entered URL (stripping any duplicated query string) and appends
    /// `voice_prompt` (ensuring `.pt` extension) and `text_prompt`.
    pub fn build_endpoint_url(&self) -> Result<Url> {
        let mut url = Url::parse(self.config.ws_url.trim())?;
        // Strip any pre-existing query params if user pasted a full ?voice_prompt=... link
        url.set_query(None);
        if url.path() == "/" || url.path().is_empty() {
            url.set_path("/api/chat");
        }
        let voice = if self.config.voice_prompt.ends_with(".pt") {
            self.config.voice_prompt.clone()
        } else {
            format!("{}.pt", self.config.voice_prompt.trim())
        };
        url.query_pairs_mut()
            .append_pair("voice_prompt", &voice)
            .append_pair("text_prompt", &self.config.text_prompt);
        Ok(url)
    }

    /// Live HTTP/S reachability check for a local WSL2 or Cloudflare Tunnel PersonaPlex server.
    pub async fn check_tunnel_live(ws_url: &str) -> Result<String> {
        let parsed = Url::parse(ws_url.trim())?;
        let http_scheme = match parsed.scheme() {
            "wss" | "https" => "https",
            "ws" | "http" => "http",
            other => return Err(anyhow!("Unsupported scheme '{other}' (expected wss:// or ws://)")),
        };
        let host = parsed
            .host_str()
            .ok_or_else(|| anyhow!("Missing host in PersonaPlex URL"))?;
        let port_suffix = parsed.port().map(|p| format!(":{p}")).unwrap_or_default();
        let probe_url = format!("{http_scheme}://{host}{port_suffix}/");

        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(6))
            .build()?;
        let resp = client.get(&probe_url).send().await?;
        let status = resp.status();
        if status.is_success() || status.as_u16() == 404 || status.as_u16() == 426 {
            Ok(format!("PersonaPlex tunnel LIVE ({host})"))
        } else {
            Err(anyhow!("Tunnel returned HTTP {}", status.as_u16()))
        }
    }

    /// Runs a full-duplex 24 kHz Ogg-Opus session bridging:
    /// - `mic_rx` (16 kHz PCM from `cpal`) -> `OggOpusStreamEncoder` -> `0x01` WebSocket frames
    /// - `0x01` WebSocket frames -> `OggOpusStreamDecoder` -> `speaker_tx` (24 kHz PCM to `cpal` speaker)
    /// - `0x02` WebSocket frames -> `event_tx` (live assistant transcript text)
    pub async fn run_full_duplex_bridge(
        &self,
        mut mic_rx: mpsc::Receiver<MicAudioChunk>,
        speaker_tx: mpsc::Sender<Vec<f32>>,
        event_tx: mpsc::Sender<VoiceEvent>,
        stop_flag: Arc<AtomicBool>,
    ) -> Result<()> {
        let url = self.build_endpoint_url()?;
        let (ws_stream, _) = connect_async(url.as_str()).await?;
        let (mut write, mut read) = ws_stream.split();

        let mut ogg_encoder = OggOpusStreamEncoder::new()?;
        let mut ogg_decoder = OggOpusStreamDecoder::new()?;

        // Send Ogg-Opus stream headers immediately after handshake or upon 0x00 Ready
        let ready_flag = Arc::new(AtomicBool::new(false));
        let ready_tx = ready_flag.clone();
        let stop_tx = stop_flag.clone();

        let send_task = tokio::spawn(async move {
            let mut headers_sent = false;
            while let Some(chunk) = mic_rx.recv().await {
                if stop_tx.load(Ordering::Relaxed) {
                    break;
                }
                if !ready_tx.load(Ordering::Acquire) {
                    continue;
                }
                if !headers_sent {
                    if let Ok(hdr) = ogg_encoder.take_header_pages() {
                        if !hdr.is_empty() {
                            let frame = PersonaPlexFrame::encode_audio(&hdr);
                            if write.send(Message::Binary(frame.into())).await.is_err() {
                                break;
                            }
                        }
                    }
                    headers_sent = true;
                }

                // Stream continuous 24 kHz Ogg-Opus pages (full-duplex PersonaPlex expects steady clock)
                if let Ok(pages) = ogg_encoder.push_pcm_16k(&chunk.pcm_f32_16k) {
                    for page in pages {
                        let frame = PersonaPlexFrame::encode_audio(&page);
                        if write.send(Message::Binary(frame.into())).await.is_err() {
                            return;
                        }
                    }
                }
            }
        });

        while let Some(msg) = read.next().await {
            if stop_flag.load(Ordering::Relaxed) {
                break;
            }
            let msg = match msg {
                Ok(m) => m,
                Err(e) => {
                    let _ = event_tx.send(VoiceEvent::Error(e.to_string())).await;
                    break;
                }
            };
            if let Message::Binary(bin) = msg {
                if let Some(frame) = PersonaPlexFrame::decode(&bin) {
                    match frame {
                        PersonaPlexFrame::Ready => {
                            ready_flag.store(true, Ordering::Release);
                            let _ = event_tx.send(VoiceEvent::Ready).await;
                        }
                        PersonaPlexFrame::Audio(ogg_bytes) => {
                            if let Ok(pcm_24k) = ogg_decoder.push_ogg_bytes(&ogg_bytes) {
                                if !pcm_24k.is_empty() {
                                    let _ = speaker_tx.try_send(pcm_24k);
                                }
                            }
                        }
                        PersonaPlexFrame::InnerMonologueText(t) => {
                            let _ = event_tx.send(VoiceEvent::AssistantMonologue(t)).await;
                        }
                        PersonaPlexFrame::Error(e) => {
                            let _ = event_tx.send(VoiceEvent::Error(e)).await;
                        }
                        PersonaPlexFrame::Unknown(_, _) => {}
                    }
                }
            }
        }

        send_task.abort();
        Ok(())
    }
}

#[async_trait]
impl VoiceBackend for PersonaPlexBackend {
    fn name(&self) -> &str {
        "NVIDIA PersonaPlex-7B (24kHz Ogg-Opus Full-Duplex WS)"
    }

    fn requires_gpu(&self) -> bool {
        true
    }

    fn supports_full_duplex(&self) -> bool {
        true
    }

    async fn health_check(&self) -> Result<String> {
        Self::check_tunnel_live(&self.config.ws_url).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_and_decodes_personaplex_protocol_frames() {
        assert_eq!(PersonaPlexFrame::decode(&[0x00]), Some(PersonaPlexFrame::Ready));
        let pkt = PersonaPlexFrame::encode_audio(&[1, 2, 3]);
        assert_eq!(
            PersonaPlexFrame::decode(&pkt),
            Some(PersonaPlexFrame::Audio(vec![1, 2, 3]))
        );
        let mut txt = vec![0x02];
        txt.extend_from_slice(b"Opening Chrome");
        assert_eq!(
            PersonaPlexFrame::decode(&txt),
            Some(PersonaPlexFrame::InnerMonologueText("Opening Chrome".into()))
        );
    }

    #[test]
    fn normalizes_full_tunnel_url_without_duplicating_query_params() {
        let cfg = PersonaPlexConfig {
            ws_url: "wss://example.trycloudflare.com/api/chat?voice_prompt=OLD&text_prompt=OLD"
                .into(),
            voice_prompt: "NATF2".into(),
            text_prompt: "Hello".into(),
            enable_parallel_stt_sidecar: false,
        };
        let backend = PersonaPlexBackend::new(cfg);
        let built = backend.build_endpoint_url().unwrap();
        let pairs: Vec<(String, String)> = built.query_pairs().into_owned().collect();
        assert_eq!(pairs.len(), 2);
        assert_eq!(pairs[0], ("voice_prompt".into(), "NATF2.pt".into()));
        assert_eq!(pairs[1], ("text_prompt".into(), "Hello".into()));
    }
}
