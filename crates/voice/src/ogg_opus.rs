use anyhow::{anyhow, Result};
use ogg::writing::{PacketWriteEndInfo, PacketWriter};
use opus2::{Application, Channels, Decoder, Encoder};

pub const OPUS_SAMPLE_RATE: u32 = 24_000;
/// 20 ms frame at 24 kHz mono = 480 samples; 960 granule ticks on the 48 kHz Ogg-Opus clock.
pub const OPUS_FRAME_SAMPLES_24K: usize = 480;
const OPUS_GRANULE_STEP_48K: u64 = 960;
const OGG_SERIAL: u32 = 0x564F_5331; // "VOS1"

/// Builds RFC 7845 OpusHead packet (19 bytes) for 24 kHz mono speech.
fn build_opus_head() -> Vec<u8> {
    let mut head = Vec::with_capacity(19);
    head.extend_from_slice(b"OpusHead");
    head.push(1); // Version
    head.push(1); // Mono
    head.extend_from_slice(&312u16.to_le_bytes()); // Pre-skip (48kHz samples)
    head.extend_from_slice(&OPUS_SAMPLE_RATE.to_le_bytes()); // Original input rate (24000)
    head.extend_from_slice(&0i16.to_le_bytes()); // Output gain
    head.push(0); // Channel mapping family 0
    head
}

/// Builds RFC 7845 OpusTags packet.
fn build_opus_tags() -> Vec<u8> {
    let vendor = b"voice-os";
    let mut tags = Vec::with_capacity(16 + vendor.len());
    tags.extend_from_slice(b"OpusTags");
    tags.extend_from_slice(&(vendor.len() as u32).to_le_bytes());
    tags.extend_from_slice(vendor);
    tags.extend_from_slice(&0u32.to_le_bytes()); // 0 user comments
    tags
}

/// Encodes streaming 16 kHz mono f32 PCM into 24 kHz Ogg-Opus stream pages compatible with
/// NVIDIA PersonaPlex / Kyutai Moshi (`sphn.OpusStreamReader`).
pub struct OggOpusStreamEncoder {
    encoder: Encoder,
    writer: PacketWriter<'static, Vec<u8>>,
    resample_phase: f64,
    pcm_24k_buf: Vec<f32>,
    granule_pos: u64,
    headers_emitted: bool,
}

impl OggOpusStreamEncoder {
    pub fn new() -> Result<Self> {
        let encoder = Encoder::new(OPUS_SAMPLE_RATE, Channels::Mono, Application::Voip)
            .map_err(|e| anyhow!("Opus encoder init failed: {e}"))?;
        let writer = PacketWriter::new(Vec::new());
        Ok(Self {
            encoder,
            writer,
            resample_phase: 0.0,
            pcm_24k_buf: Vec::with_capacity(OPUS_FRAME_SAMPLES_24K * 4),
            granule_pos: 0,
            headers_emitted: false,
        })
    }

    /// Emits the initial Ogg-Opus header pages (`OpusHead` + `OpusTags`) once per WebSocket session.
    pub fn take_header_pages(&mut self) -> Result<Vec<u8>> {
        if self.headers_emitted {
            return Ok(Vec::new());
        }
        self.writer
            .write_packet(build_opus_head(), OGG_SERIAL, PacketWriteEndInfo::EndPage, 0)?;
        self.writer
            .write_packet(build_opus_tags(), OGG_SERIAL, PacketWriteEndInfo::EndPage, 0)?;
        self.headers_emitted = true;
        Ok(std::mem::take(self.writer.inner_mut()))
    }

    /// Pushes 16 kHz mono PCM samples, resamples to 24 kHz, encodes 20 ms Opus frames,
    /// and returns flushed Ogg-Opus page chunks ready to send with `0x01` prefix.
    pub fn push_pcm_16k(&mut self, pcm_16k: &[f32]) -> Result<Vec<Vec<u8>>> {
        if pcm_16k.is_empty() {
            return Ok(Vec::new());
        }
        // Linear interpolation 16,000 Hz -> 24,000 Hz (step = 2/3)
        let step = 16_000.0 / 24_000.0;
        let len = pcm_16k.len();
        while (self.resample_phase as usize) < len {
            let idx0 = self.resample_phase as usize;
            let frac = (self.resample_phase - idx0 as f64) as f32;
            let s0 = pcm_16k[idx0];
            let s1 = if idx0 + 1 < len { pcm_16k[idx0 + 1] } else { s0 };
            self.pcm_24k_buf.push(s0 + (s1 - s0) * frac);
            self.resample_phase += step;
        }
        self.resample_phase -= len as f64;
        if self.resample_phase < 0.0 {
            self.resample_phase = 0.0;
        }

        let mut pages = Vec::new();
        let mut opus_out = [0u8; 1024];

        while self.pcm_24k_buf.len() >= OPUS_FRAME_SAMPLES_24K {
            let frame: Vec<f32> = self.pcm_24k_buf.drain(..OPUS_FRAME_SAMPLES_24K).collect();
            let n = self
                .encoder
                .encode_float(&frame, &mut opus_out)
                .map_err(|e| anyhow!("Opus encode error: {e}"))?;
            self.granule_pos += OPUS_GRANULE_STEP_48K;
            self.writer.write_packet(
                opus_out[..n].to_vec(),
                OGG_SERIAL,
                PacketWriteEndInfo::EndPage,
                self.granule_pos,
            )?;
            let bytes = std::mem::take(self.writer.inner_mut());
            if !bytes.is_empty() {
                pages.push(bytes);
            }
        }
        Ok(pages)
    }
}

/// Decodes incoming `0x01` Ogg-Opus stream pages from PersonaPlex (`sphn.OpusStreamWriter`)
/// into 24 kHz mono f32 PCM for `cpal` speaker playback.
pub struct OggOpusStreamDecoder {
    decoder: Decoder,
    pending_ogg: Vec<u8>,
    pending_packet: Vec<u8>,
}

impl OggOpusStreamDecoder {
    pub fn new() -> Result<Self> {
        let decoder = Decoder::new(OPUS_SAMPLE_RATE, Channels::Mono)
            .map_err(|e| anyhow!("Opus decoder init failed: {e}"))?;
        Ok(Self {
            decoder,
            pending_ogg: Vec::new(),
            pending_packet: Vec::new(),
        })
    }

    /// Appends raw Ogg-Opus bytes received from a `0x01` WebSocket frame, extracts every Opus packet
    /// directly from Ogg page lacing tables (works mid-stream without requiring BOS), and decodes to 24 kHz PCM.
    pub fn push_ogg_bytes(&mut self, data: &[u8]) -> Result<Vec<f32>> {
        if data.is_empty() {
            return Ok(Vec::new());
        }
        self.pending_ogg.extend_from_slice(data);

        let mut decoded_pcm = Vec::new();
        let mut pcm_frame = vec![0.0_f32; OPUS_FRAME_SAMPLES_24K * 6];

        while let Some(page_len) = complete_ogg_page_len(&self.pending_ogg) {
            let page: Vec<u8> = self.pending_ogg.drain(..page_len).collect();
            let num_segments = page[26] as usize;
            let header_len = 27 + num_segments;
            let lacing = &page[27..header_len];
            let mut offset = header_len;

            for &seg_len in lacing {
                let sl = seg_len as usize;
                let end = (offset + sl).min(page.len());
                self.pending_packet.extend_from_slice(&page[offset..end]);
                offset = end;

                // In Ogg framing, any segment < 255 terminates the current packet.
                if seg_len < 255 {
                    let pkt = std::mem::take(&mut self.pending_packet);
                    if !pkt.is_empty() && !pkt.starts_with(b"OpusHead") && !pkt.starts_with(b"OpusTags") {
                        if let Ok(samples) = self.decoder.decode_float(&pkt, &mut pcm_frame, false) {
                            decoded_pcm.extend_from_slice(&pcm_frame[..samples]);
                        }
                    }
                }
            }
        }

        // Prevent unbounded growth if garbage bytes precede an OggS sync header.
        if self.pending_ogg.len() > 65_536 {
            if let Some(pos) = self.pending_ogg.windows(4).position(|w| w == b"OggS") {
                self.pending_ogg.drain(..pos);
            } else {
                self.pending_ogg.clear();
            }
        }

        Ok(decoded_pcm)
    }
}

/// Checks if `buf` starts with a complete Ogg page and returns its exact byte length.
fn complete_ogg_page_len(buf: &[u8]) -> Option<usize> {
    if buf.len() < 27 {
        return None;
    }
    if &buf[0..4] != b"OggS" {
        return None;
    }
    let page_segments = buf[26] as usize;
    let header_len = 27 + page_segments;
    if buf.len() < header_len {
        return None;
    }
    let body_len: usize = buf[27..header_len].iter().map(|&b| b as usize).sum();
    let total = header_len + body_len;
    if buf.len() >= total {
        Some(total)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ogg_opus_24k_roundtrip_encodes_and_decodes_pcm() {
        let mut enc = OggOpusStreamEncoder::new().unwrap();
        let mut dec = OggOpusStreamDecoder::new().unwrap();

        let headers = enc.take_header_pages().unwrap();
        assert!(headers.starts_with(b"OggS"));
        let hdr_pcm = dec.push_ogg_bytes(&headers).unwrap();
        assert!(hdr_pcm.is_empty());

        // Feed 100 ms of 16 kHz sine wave (1600 samples -> 2400 @ 24 kHz = 5 frames of 480)
        let sine_16k: Vec<f32> = (0..1600)
            .map(|i| (2.0 * std::f32::consts::PI * 440.0 * (i as f32) / 16_000.0).sin() * 0.4)
            .collect();
        let pages = enc.push_pcm_16k(&sine_16k).unwrap();
        assert!(!pages.is_empty());

        let mut out_pcm = Vec::new();
        for p in pages {
            out_pcm.extend(dec.push_ogg_bytes(&p).unwrap());
        }
        assert!(
            out_pcm.len() >= 1920,
            "expected ~2400 decoded 24kHz samples, got {}",
            out_pcm.len()
        );
    }
}
