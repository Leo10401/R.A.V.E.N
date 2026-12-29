use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Selected at first-run install based on hardware detection (switchable anytime).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InstallProfile {
    /// 0-GPU / $0 Free Tier: Gemini Live Free OR Groq Free LPU + Local CPU Kokoro/Silero + OpenRouter :free
    ZeroGpuFree,
    /// Pro / GPU Mode: Local WSL2 or Remote PersonaPlex wss:// + Paid BYOK / Local Ollama/Qwen-Omni
    ProGpuPersonaPlex,
    /// Custom user-defined mix of voice & model providers.
    Custom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VoiceMode {
    /// Free Google AI Studio Gemini Live WebSocket (audio + vision native, 0 local GPU).
    GeminiLiveFree,
    /// 0-GPU CPU voice: Silero VAD + Groq Free Whisper / local Moonshine STT + Kokoro-82M CPU TTS.
    CpuHybridKokoro,
    /// NVIDIA PersonaPlex-7B full-duplex Opus WebSocket (local WSL2 or remote GPU server).
    PersonaPlexWs,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionMode {
    /// Draws live Rune outline diagrams & narrates explanations; never injects OS input.
    ExplainOnly,
    /// Interactive tutor: outlines target UI control, explains why, waits for user click.
    GuideMe,
    /// Outlines target, explains briefly, and executes via NOCA controllers (guarded by firewall).
    DoAndExplain,
    /// Previews full planned action path as a live Rune diagram before executing anything.
    DryRun,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelRole {
    Screen,
    /// Fast low-latency model for live NDJSON diagram streaming & single-step reflex actions.
    Visualizer,
    /// High-reasoning model for multi-step NOCA task decomposition.
    Planner,
    /// Action/vision grounding model for UI & tool execution.
    Executor,
    /// Independent verifier that checks screen/tool evidence before marking a task complete.
    Assessor,
}

#[test]
fn screen_model_round_trips_independently() {
    let mut config = AppConfig::for_profile(InstallProfile::ZeroGpuFree);
    assert_eq!(config.roles[&ModelRole::Screen].model, "gemini-3.5-flash-lite");
    config.roles.get_mut(&ModelRole::Screen).unwrap().model = "gemini-2.5-flash-lite".into();
    let saved = toml::to_string(&config).unwrap();
    assert!(saved.contains("[roles.screen]"));
    let restored: AppConfig = toml::from_str(&saved).unwrap();
    assert_eq!(restored.roles[&ModelRole::Screen].model, "gemini-2.5-flash-lite");
    assert_eq!(restored.roles[&ModelRole::Planner].model, config.roles[&ModelRole::Planner].model);
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoleAssignment {
    pub provider_id: String,
    pub model: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PersonaPlexConfig {
    pub ws_url: String,
    pub voice_prompt: String,
    pub text_prompt: String,
    pub enable_parallel_stt_sidecar: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrivacyConfig {
    /// Process names or window title substrings blacked out in RAM before any frame encoding (0-frame leak).
    pub redacted_windows: Vec<String>,
    /// Exclude the Rune overlay from screen capture via Win32 WDA_EXCLUDEFROMCAPTURE.
    pub exclude_overlay_from_capture: bool,
    /// Gate all cloud API traffic when Silero VAD is silent and screen pixels are unchanged.
    pub zero_idle_burn: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HotkeyConfig {
    pub push_to_talk: String,
    pub emergency_kill_switch: String,
    pub abort_on_physical_mouse_move: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LiveVoiceModelsConfig {
    pub gemini_live_model: String,
    pub groq_live_model: String,
    pub openai_live_model: String,
    pub kokoro_preset: String,
    #[serde(default = "default_local_whisper_model")]
    pub local_whisper_model: String,
}

fn default_local_whisper_model() -> String {
    "ggml-base-q5_1.bin".into()
}

impl Default for LiveVoiceModelsConfig {
    fn default() -> Self {
        Self {
            gemini_live_model: "gemini-2.0-flash-live-001".into(),
            groq_live_model: "whisper-large-v3-turbo".into(),
            openai_live_model: "gpt-4o-realtime-preview".into(),
            kokoro_preset: "af_heart".into(),
            local_whisper_model: default_local_whisper_model(),
        }
    }
}

fn default_true() -> bool {
    true
}

/// On/Off switches controlling which model pipelines are active (persisted in `config.toml`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelRoutingConfig {
    #[serde(default = "default_true")]
    pub voice_isolation: bool,
    /// Allow deliberate user speech to barge in and interrupt TTS playback (with adaptive echo floor).
    #[serde(default = "default_true")]
    pub voice_barge_in: bool,
    /// Master switch for the entire Live Voice Models section (PersonaPlex / Gemini Live / OpenAI RT).
    #[serde(default)]
    pub live_voice_enabled: bool,
    /// Master switch for Normal LLM / Vision APIs & CLI models (OpenCode, Antigravity, Gemini, etc.).
    #[serde(default = "default_true")]
    pub normal_llm_enabled: bool,
    /// Master switch for Local CPU Whisper STT (`ggml-base-q5_1` / `ggml-small-q5_1`).
    #[serde(default = "default_true")]
    pub local_whisper_enabled: bool,
    /// Let the LLM analyze whether a diagram is needed and choose the best diagram archetype.
    #[serde(default = "default_true")]
    pub auto_diagram_analysis: bool,
    /// Allow C.O.R.V.A to capture the live desktop screen for Vision models & mouse/keyboard control.
    #[serde(default = "default_true")]
    pub screen_vision_enabled: bool,
}

impl Default for ModelRoutingConfig {
    fn default() -> Self {
        Self {
            live_voice_enabled: false,
            voice_isolation: true,
            voice_barge_in: true,
            normal_llm_enabled: true,
            local_whisper_enabled: true,
            auto_diagram_analysis: true,
            screen_vision_enabled: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub profile: InstallProfile,
    pub voice_mode: VoiceMode,
    pub execution_mode: ExecutionMode,
    #[serde(default)]
    pub routing: ModelRoutingConfig,
    #[serde(default)]
    pub live_models: LiveVoiceModelsConfig,
    #[serde(default = "default_ollama_url")]
    pub ollama_url: String,
    pub personaplex: PersonaPlexConfig,
    pub roles: HashMap<ModelRole, RoleAssignment>,
    pub privacy: PrivacyConfig,
    pub hotkeys: HotkeyConfig,
    pub data_dir: PathBuf,
}

fn default_ollama_url() -> String {
    "http://127.0.0.1:11434/v1".into()
}

impl AppConfig {
    /// Stable per-user data directory (`%APPDATA%\voice-os` on Windows) so config and vault
    /// persist regardless of which working directory `voice-os-app.exe` is launched from.
    pub fn default_data_dir() -> PathBuf {
        #[cfg(target_os = "windows")]
        if let Ok(appdata) = std::env::var("APPDATA") {
            if !appdata.trim().is_empty() {
                return PathBuf::from(appdata).join("voice-os");
            }
        }
        PathBuf::from(".voice-os-data")
    }

    pub fn for_profile(profile: InstallProfile) -> Self {
        let mut roles = HashMap::new();
        match profile {
            InstallProfile::ZeroGpuFree => {
                roles.insert(
                    ModelRole::Visualizer,
                    RoleAssignment {
                        provider_id: "groq".into(),
                        model: "llama-3.3-70b-versatile".into(),
                    },
                );
                roles.insert(
                    ModelRole::Planner,
                    RoleAssignment {
                        provider_id: "gemini".into(),
                        model: "gemini-2.5-flash".into(),
                    },
                );
                roles.insert(
                    ModelRole::Executor,
                    RoleAssignment {
                        provider_id: "openrouter".into(),
                        model: "qwen/qwen2.5-vl-72b-instruct:free".into(),
                    },
                );
                roles.insert(
                    ModelRole::Assessor,
                    RoleAssignment {
                        provider_id: "gemini".into(),
                        model: "gemini-2.5-flash".into(),
                    },
                );
            }
            InstallProfile::ProGpuPersonaPlex | InstallProfile::Custom => {
                roles.insert(
                    ModelRole::Visualizer,
                    RoleAssignment {
                        provider_id: "gemini".into(),
                        model: "gemini-2.5-flash".into(),
                    },
                );
                roles.insert(
                    ModelRole::Planner,
                    RoleAssignment {
                        provider_id: "anthropic".into(),
                        model: "claude-sonnet-4-20250514".into(),
                    },
                );
                roles.insert(
                    ModelRole::Executor,
                    RoleAssignment {
                        provider_id: "openai".into(),
                        model: "gpt-4o".into(),
                    },
                );
                roles.insert(
                    ModelRole::Assessor,
                    RoleAssignment {
                        provider_id: "anthropic".into(),
                        model: "claude-sonnet-4-20250514".into(),
                    },
                );
            }
        }

        roles.insert(ModelRole::Screen, RoleAssignment {
            provider_id: "gemini".into(),
            model: "gemini-3.5-flash-lite".into(),
        });

        let voice_mode = match profile {
            InstallProfile::ZeroGpuFree => VoiceMode::CpuHybridKokoro,
            InstallProfile::ProGpuPersonaPlex => VoiceMode::PersonaPlexWs,
            InstallProfile::Custom => VoiceMode::GeminiLiveFree,
        };

        Self {
            profile,
            voice_mode,
            execution_mode: ExecutionMode::GuideMe,
            routing: ModelRoutingConfig::default(),
            live_models: LiveVoiceModelsConfig::default(),
            ollama_url: default_ollama_url(),
            personaplex: PersonaPlexConfig {
                ws_url: "wss://127.0.0.1:8998/api/chat".into(),
                voice_prompt: "NATF2.pt".into(),
                text_prompt: "You are a concise, fast, helpful desktop co-pilot who explains actions clearly and pauses immediately when interrupted.".into(),
                enable_parallel_stt_sidecar: true,
            },
            roles,
            privacy: PrivacyConfig {
                redacted_windows: vec![
                    "1Password".into(),
                    "Bitwarden".into(),
                    "KeePass".into(),
                    ".env".into(),
                    "InPrivate".into(),
                    "Incognito".into(),
                    "Bank".into(),
                ],
                exclude_overlay_from_capture: true,
                zero_idle_burn: true,
            },
            hotkeys: HotkeyConfig {
                push_to_talk: "Ctrl+Shift+Space".into(),
                emergency_kill_switch: "DoubleEsc".into(),
                abort_on_physical_mouse_move: true,
            },
            data_dir: Self::default_data_dir(),
        }
    }

    pub fn load_or_default(path: &Path) -> Result<Self> {
        // Auto-migrate legacy CWD-relative `.voice-os-data/config.toml` if target doesn't exist yet.
        let legacy = Path::new(".voice-os-data/config.toml");
        if !path.exists() && legacy.exists() && legacy != path {
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::copy(legacy, path);
        }
        if path.exists() {
            let raw = std::fs::read_to_string(path)
                .with_context(|| format!("Failed reading config at {}", path.display()))?;
            let cfg: Self = toml::from_str(&raw).context("Invalid config.toml")?;
            Ok(cfg)
        } else {
            Ok(Self::for_profile(InstallProfile::ZeroGpuFree))
        }
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let body = toml::to_string_pretty(self)?;
        let tmp = path.with_extension("toml.tmp");
        if std::fs::write(&tmp, &body).is_ok() {
            if std::fs::rename(&tmp, path).is_ok() {
                return Ok(());
            }
            let _ = std::fs::remove_file(&tmp);
        }
        std::fs::write(path, body)?;
        Ok(())
    }
}
