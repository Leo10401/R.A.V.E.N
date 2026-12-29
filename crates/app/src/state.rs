use rune::TextEdit;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc;
use voice_os_core::{
    AppConfig, ExecutionMode, InstallProfile, ModelRole, NocaOrchestrator, RoleAssignment,
    RoutePath, TaskStore, UndoManager, VoiceMode,
};
use voice_os_diagram::DiagramScene;
use voice_os_optimizer::{HardwareReport, PcOptimizer};
use voice_os_providers::{
    default_models_for, llm_provider_options, verify_and_fetch_models, KeyHealth, KeyVault,
};
use voice_os_voice::{
    list_input_devices, prewarm_local_whisper, shutdown_local_whisper, start_live_mic,
    start_live_speaker, CpuHybridVoiceBackend, GeminiLiveBackend, MicAudioChunk, MicTelemetry,
    PersonaPlexBackend, VoiceBackend, VoiceEvent, LOCAL_WHISPER_MODELS, PERSONAPLEX_VOICES,
};

#[derive(Debug, Clone)]
pub struct AgentCursorState {
    pub nx: f32,
    pub ny: f32,
    pub label: String,
    pub clicking: bool,
    pub visible_until: std::time::Instant,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogLevel {
    Info,
    Warn,
    Error,
}

#[derive(Debug, Clone)]
pub struct LogEntry {
    pub timestamp: String,
    pub level: LogLevel,
    pub source: String,
    pub message: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Dashboard,
    SettingsLiveKeys,
    SettingsModels,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DropdownTarget {
    MicDevice,
    LocalWhisperModel,
    LiveGeminiModel,
    LiveGroqModel,
    LiveOpenAiModel,
    PersonaPlexVoice,
    KokoroPreset,
    RoleProvider(ModelRole),
    RoleModel(ModelRole),
}

/// All distinct vault slots — Live Voice APIs and Normal LLM APIs are strictly separate!
pub const LIVE_KEY_SLOTS: &[&str] = &["gemini_live", "groq_live", "openai_live"];
pub const LLM_KEY_SLOTS: &[&str] = &["openai", "anthropic", "gemini", "groq", "openrouter"];

/// Editable Rune `TextEdit` fields for entering secrets & URLs (all models/providers use Dropdowns!).
pub struct SettingsForm {
    // --- Live Voice / Realtime API Keys (Stored separately from normal LLM keys) ---
    pub gemini_live_key: TextEdit,
    pub groq_live_key: TextEdit,
    pub openai_live_key: TextEdit,
    pub personaplex_url: TextEdit,
    pub personaplex_persona: TextEdit,

    // --- Normal LLM / Vision API Keys ---
    pub openai_key: TextEdit,
    pub anthropic_key: TextEdit,
    pub gemini_llm_key: TextEdit,
    pub groq_llm_key: TextEdit,
    pub openrouter_key: TextEdit,
    pub ollama_url: TextEdit,

    // --- Direct Dashboard Command Input (Voice or Text) ---
    pub command_input: TextEdit,
}

impl SettingsForm {
    pub fn from_config(cfg: &AppConfig) -> Self {
        Self {
            gemini_live_key: TextEdit::new(""),
            groq_live_key: TextEdit::new(""),
            openai_live_key: TextEdit::new(""),
            personaplex_url: TextEdit::new(&cfg.personaplex.ws_url),
            personaplex_persona: TextEdit::new(&cfg.personaplex.text_prompt),

            openai_key: TextEdit::new(""),
            anthropic_key: TextEdit::new(""),
            gemini_llm_key: TextEdit::new(""),
            groq_llm_key: TextEdit::new(""),
            openrouter_key: TextEdit::new(""),
            ollama_url: TextEdit::new(&cfg.ollama_url),
            command_input: TextEdit::new(""),
        }
    }
}

pub struct SharedApp {
    pub config: AppConfig,
    pub config_path: PathBuf,
    pub hw: HardwareReport,
    pub mic_devices: Vec<String>,
    pub selected_mic_idx: usize,
    pub mic_active: bool,
    pub pending_tab: Option<(std::time::Instant, isize, String)>,
    pub pending_approval: Option<crate::engine::PendingActionApproval>,
    pub speaker_filter: crate::speaker_filter::SpeakerFilter,
    pub streaming_mic: bool,
    pub neural: bool,
    pub guide_stream: bool,
    pub mic_level: f32,
    pub mic_bands: [f32; 8],
    pub speech_active: bool,
    pub overlay_visible: bool,
    pub overlay_reply: Option<String>,
    pub overlay_reply_until: Option<std::time::Instant>,
    pub overlay_hovered: bool,
    pub overlay_chat_pinned: bool,
    pub overlay_dragging: bool,
    pub chat_feed: Vec<(bool, String)>,
    pub overlay_anchor: (f32, f32),
    pub overlay_drag_offset: (f32, f32),
    pub screen_logical_size: (f32, f32),
    pub agent_cursor: Option<AgentCursorState>,
    pub diagram_popup_until: Option<std::time::Instant>,
    pub startup_started_at: std::time::Instant,
    pub startup_stage: u8,
    pub startup_seq: u64,
    pub startup_dismissed: bool,
    pub status_banner: String,
    pub logs: Vec<LogEntry>,
    pub scene: DiagramScene,
    pub mic_telemetry: Arc<MicTelemetry>,
    pub mic_stop: Arc<AtomicBool>,
    pub mic_handle: Option<std::thread::JoinHandle<()>>,
    pub overlay_rev: Arc<AtomicU64>,
    pub diagram_rev: Arc<AtomicU64>,
    pub live_diagram_url: Option<String>,
    pub noca: NocaOrchestrator,
    pub undo: Option<UndoManager>,
    pub memory_store: Option<TaskStore>,
    pub memory_turns: usize,
    pub vault: Arc<KeyVault>,
    pub key_health: HashMap<String, KeyHealth>,
    pub discovered_models: HashMap<String, Vec<String>>,
}

impl SharedApp {
    pub fn new() -> Arc<Mutex<Self>> {
        let config_path = AppConfig::default_data_dir().join("config.toml");
        let mut optimizer = PcOptimizer::new();
        let hw = optimizer.detect_hardware();
        let config = AppConfig::load_or_default(&config_path)
            .unwrap_or_else(|_| AppConfig::for_profile(hw.recommended_profile));

        // Keep first window creation <5ms: defer heavy process-table `diagnose()` scan until after startup intro!
        let scene = DiagramScene::default();

        let vault = Arc::new(KeyVault::new());
        let mut key_health = HashMap::new();
        let mut discovered_models = HashMap::new();

        for &slot in LIVE_KEY_SLOTS
            .iter()
            .chain(LLM_KEY_SLOTS.iter())
            .chain(&["ollama", "antigravity", "opencode", "kokoro_cpu"])
        {
            discovered_models.insert(slot.to_string(), default_models_for(slot));
            let has_key = matches!(slot, "ollama" | "antigravity" | "opencode")
                || vault.load_provider_keys(slot).is_ok();
            key_health.insert(
                slot.to_string(),
                if has_key {
                    KeyHealth::Checking
                } else {
                    KeyHealth::NotSet
                },
            );
        }

        discovered_models.insert(
            "personaplex".into(),
            PERSONAPLEX_VOICES.iter().map(|s| s.to_string()).collect(),
        );
        key_health.insert("personaplex".into(), KeyHealth::NotSet);

        let mic_devices = list_input_devices();
        let status_banner =
            "R.A.V.E.N ready. Live Voice APIs and Normal LLM APIs are managed independently."
                .into();

        let noca = NocaOrchestrator::new(config.execution_mode, 64);
        let undo = UndoManager::new(config.data_dir.join("undo_backups")).ok();
        let memory_path = config.data_dir.join("memory.sqlite");
        let memory_store = TaskStore::open(&memory_path).ok();
        let memory_turns = memory_store
            .as_ref()
            .and_then(|s| s.memory_count().ok())
            .unwrap_or(0);
        let chat_feed: Vec<(bool, String)> = memory_store
            .as_ref()
            .and_then(|s| s.recent_memory(10).ok())
            .map(|entries| {
                entries
                    .into_iter()
                    .map(|e| (e.role == "user", e.content))
                    .collect()
            })
            .unwrap_or_default();

        let shared = Arc::new(Mutex::new(Self {
            config,
            config_path,
            hw,
            mic_devices,
            selected_mic_idx: 0,
            mic_active: false,
            pending_tab: None,
            pending_approval: None,
            speaker_filter: Default::default(),
            streaming_mic: false,
            neural: false,
            guide_stream: false,
            mic_level: 0.0,
            mic_bands: [0.0; 8],
            speech_active: false,
            overlay_visible: true,
            overlay_reply: None,
            overlay_reply_until: None,
            overlay_hovered: false,
            overlay_chat_pinned: false,
            overlay_dragging: false,
            chat_feed,
            overlay_anchor: (640.0, 10.0),
            overlay_drag_offset: (0.0, 0.0),
            screen_logical_size: (1280.0, 720.0),
            agent_cursor: None,
            diagram_popup_until: None,
            startup_started_at: std::time::Instant::now(),
            startup_stage: 0,
            startup_seq: 1,
            startup_dismissed: false,
            status_banner,
            logs: vec![LogEntry {
                timestamp: chrono::Local::now().format("%H:%M:%S").to_string(),
                level: LogLevel::Info,
                source: "system".into(),
                message: "R.A.V.E.N initialized. Click the bottom status bar anytime to inspect live logs, warnings, and errors.".into(),
            }],
            scene,
            mic_telemetry: Arc::new(MicTelemetry::default()),
            mic_stop: Arc::new(AtomicBool::new(false)),
            mic_handle: None,
            overlay_rev: Arc::new(AtomicU64::new(1)),
            diagram_rev: Arc::new(AtomicU64::new(1)),
            live_diagram_url: None,
            noca,
            undo,
            memory_store,
            memory_turns,
            vault,
            key_health,
            discovered_models,
        }));

        // Start the local cathrynlavery/diagram-design Live SVG + SSE server & write initial HTML
        if let Some(url) = crate::live_canvas::start_live_diagram_server(shared.clone()) {
            let mut app = shared.lock().unwrap();
            app.live_diagram_url = Some(url);
            crate::live_canvas::write_standalone_diagram_file(&app);
        }

        shared
    }

    /// Runs heavy background startup tasks (process-table diagnostics, OpenBLAS Whisper model load,
    /// and CLI/HTTP provider verification) AFTER the 1.4s GPU startup animation completes so first
    /// window launch and intro motion run at 100% VSync with zero CPU/disk contention.
    pub fn start_deferred_boot_services(shared: Arc<Mutex<Self>>) {
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(1500));
            let initial_whisper = {
                let mut opt = PcOptimizer::new();
                let diag = opt.diagnose();
                let ops = opt.diagnostics_to_draw_ops(&diag);
                let mut app = shared.lock().unwrap();
                if app.scene.nodes.is_empty() {
                    let mut scene = DiagramScene::default();
                    for op in ops {
                        scene.apply_op(op);
                    }
                    app.scene = scene;
                    crate::live_canvas::write_standalone_diagram_file(&app);
                }
                app.bump_rev();
                app.config.live_models.local_whisper_model.clone()
            };
            prewarm_local_whisper(initial_whisper);
            Self::verify_all_configured(shared, false);
        });
    }

    /// Speed-first NOCA role router:
    /// - `CachedMacroReplay`: 0-LLM deterministic replay from SQLite when a verified macro matches.
    /// - Diagram / explanation queries -> `Visualizer`
    /// - `FastReflex` (~90% of single-step commands) -> `Executor` (light/instant model!)
    /// - `DeepNocaPlanner` (complex multi-step requests) -> `Planner` on Step 1, then `Executor`/`Screen`
    pub fn select_noca_route(&self, utterance: &str) -> (RoutePath, ModelRole, String, String) {
        let has_macro = self
            .memory_store
            .as_ref()
            .and_then(|s| s.find_macro(utterance).ok().flatten())
            .is_some();
        let mut route = self.noca.classify_route(utterance, has_macro);
        let lower = utterance.trim().to_lowercase();
        let is_multi_step = lower.contains(" and then ")
            || lower.contains(" after that ")
            || (lower.contains(" and ") && lower.split_whitespace().count() > 6);
        if is_multi_step && route == RoutePath::FastReflex {
            route = RoutePath::DeepNocaPlanner;
        }
        let wants_explanation = [
            "explain",
            "diagram",
            "architecture",
            "flowchart",
            "how does",
            "compare",
            "timeline",
            "sequence",
        ]
        .iter()
        .any(|k| lower.contains(k));

        let preferred_role = if wants_explanation {
            ModelRole::Visualizer
        } else if route == RoutePath::FastReflex {
            ModelRole::Executor
        } else {
            ModelRole::Planner
        };

        let assignment = self
            .config
            .roles
            .get(&preferred_role)
            .or_else(|| self.config.roles.get(&ModelRole::Executor))
            .or_else(|| self.config.roles.get(&ModelRole::Visualizer))
            .or_else(|| self.config.roles.get(&ModelRole::Planner))
            .cloned();
        let (prov, model) = assignment
            .map(|a| (a.provider_id, a.model))
            .unwrap_or_else(|| ("opencode".into(), "opencode/deepseek-v4.1-flash-free".into()));
        (route, preferred_role, prov, model)
    }

    pub fn try_undo_last_file(&mut self) -> Result<Option<String>, String> {
        let Some(mgr) = self.undo.as_mut() else {
            return Ok(None);
        };
        match mgr.undo_last() {
            Ok(Some(cp)) => Ok(Some(format!(
                "Restored '{}' ({}).",
                cp.original_path.display(),
                cp.label
            ))),
            Ok(None) => Ok(None),
            Err(e) => Err(format!("File undo failed: {e}")),
        }
    }

    pub fn startup_elapsed_secs(&self) -> f32 {
        self.startup_started_at.elapsed().as_secs_f32()
    }

    pub fn is_startup_intro_active(&self) -> bool {
        !self.startup_dismissed && self.startup_stage < 4
    }

    pub fn replay_startup_intro(&mut self) {
        self.startup_started_at = std::time::Instant::now();
        self.startup_stage = 0;
        self.startup_seq = self.startup_seq.wrapping_add(1);
        self.startup_dismissed = false;
        self.bump_rev();
    }

    pub fn dismiss_startup_intro(&mut self) {
        self.startup_stage = 4;
        self.startup_dismissed = true;
        self.bump_rev();
    }

    pub fn set_overlay_reply(&mut self, msg: impl Into<String>, ttl_secs: u64) {
        let trimmed = msg.into().trim().to_string();
        if trimmed.is_empty() {
            self.overlay_reply = None;
            self.overlay_reply_until = None;
        } else {
            self.overlay_reply = Some(trimmed);
            self.overlay_reply_until =
                Some(std::time::Instant::now() + std::time::Duration::from_secs(ttl_secs));
        }
        self.bump_rev();
    }

    pub fn clear_overlay_reply(&mut self) {
        if self.overlay_reply.is_some() || self.overlay_reply_until.is_some() {
            self.overlay_reply = None;
            self.overlay_reply_until = None;
            self.bump_rev();
        }
    }

    pub fn bump_rev(&self) {
        self.overlay_rev.fetch_add(1, Ordering::Release);
    }

    /// Shows the Freefall-style glowing AI virtual mouse cursor on the screen overlay.
    pub fn show_agent_cursor(&mut self, nx: f32, ny: f32, label: impl Into<String>, clicking: bool, ms: u64) {
        self.agent_cursor = Some(AgentCursorState {
            nx: nx.clamp(0.01, 0.99),
            ny: ny.clamp(0.01, 0.99),
            label: label.into(),
            clicking,
            visible_until: std::time::Instant::now() + std::time::Duration::from_millis(ms),
        });
        self.bump_rev();
    }

    /// Appends a timestamped entry to the live in-app log viewer (capped at 150 entries)
    /// and updates `status_banner`.
    pub fn push_log(
        &mut self,
        level: LogLevel,
        source: impl Into<String>,
        message: impl Into<String>,
    ) {
        let msg = message.into();
        self.status_banner = msg.clone();
        self.logs.push(LogEntry {
            timestamp: chrono::Local::now().format("%H:%M:%S").to_string(),
            level,
            source: source.into(),
            message: msg,
        });
        if self.logs.len() > 150 {
            let drain = self.logs.len() - 150;
            self.logs.drain(0..drain);
        }
        self.bump_rev();
    }

    pub fn clear_logs(&mut self) {
        self.logs.clear();
        self.push_log(LogLevel::Info, "logs", "Cleared log history.");
    }

    pub fn error_warn_counts(&self) -> (usize, usize) {
        let errs = self.logs.iter().filter(|l| l.level == LogLevel::Error).count();
        let warns = self.logs.iter().filter(|l| l.level == LogLevel::Warn).count();
        (errs, warns)
    }

    pub fn bump_diagram_rev(&self) {
        crate::live_canvas::write_standalone_diagram_file(self);
        self.diagram_rev.fetch_add(1, Ordering::Release);
        self.bump_rev();
    }

    pub fn open_live_svg_canvas(&mut self) {
        crate::live_canvas::write_standalone_diagram_file(self);
        if let Some(ref url) = self.live_diagram_url {
            crate::live_canvas::open_live_canvas_window(url);
            self.status_banner = format!(
                "Opened Live diagram-design SVG Canvas ({url}) — updates live as you speak!"
            );
        } else {
            let file_url = self.config.data_dir.join("live_diagram.html");
            let s = file_url.to_string_lossy().to_string();
            crate::live_canvas::open_live_canvas_window(&s);
            self.status_banner = format!("Opened diagram-design SVG file ({s}).");
        }
        self.bump_rev();
    }

    /// Streams a new `DiagramScene` onto the Live SVG Canvas (`cathrynlavery/diagram-design`) when
    /// explaining a topic: automatically launches the chromeless Live SVG Canvas window if not already
    /// open, or hot-swaps and animates step-by-step in-place via SSE if already open.
    pub fn start_progressive_live_diagram(
        shared: Arc<Mutex<Self>>,
        mut new_scene: DiagramScene,
        banner_msg: String,
    ) {
        let total = new_scene.nodes.len();
        let launch_target: Option<String>;
        {
            let mut app = shared.lock().unwrap();
            new_scene.live_reveal_count = if total > 1 { Some(1) } else { None };
            app.scene = new_scene;
            app.status_banner = banner_msg;
            app.diagram_popup_until = None;
            crate::live_canvas::write_standalone_diagram_file(&app);
            app.diagram_rev.fetch_add(1, Ordering::AcqRel);
            app.bump_rev();

            // Automatically open the Live SVG Canvas window when explaining a topic if no SSE canvas is currently connected!
            if crate::live_canvas::active_sse_clients() == 0 {
                launch_target = app.live_diagram_url.clone().or_else(|| {
                    Some(
                        app.config
                            .data_dir
                            .join("live_diagram.html")
                            .to_string_lossy()
                            .to_string(),
                    )
                });
            } else {
                launch_target = None;
            }
        }

        if let Some(url) = launch_target {
            crate::live_canvas::open_live_canvas_window(&url);
        }

        if total > 1 {
            let expected_rev = {
                let app = shared.lock().unwrap();
                app.diagram_rev.load(Ordering::Acquire)
            };
            std::thread::spawn(move || {
                for step in 2..=total {
                    std::thread::sleep(std::time::Duration::from_millis(650));
                    let mut app = shared.lock().unwrap();
                    // Abort if a newer diagram started building
                    if app.diagram_rev.load(Ordering::Acquire) != expected_rev {
                        return;
                    }
                    app.scene.live_reveal_count = if step < total { Some(step) } else { None };
                    app.bump_rev();
                }
            });
        }
    }

    pub fn show_diagram_popup(&mut self, secs: u64) {
        self.diagram_popup_until =
            Some(std::time::Instant::now() + std::time::Duration::from_secs(secs));
        self.bump_rev();
    }

    pub fn is_diagram_popup_active(&self) -> bool {
        self.diagram_popup_until
            .map(|until| std::time::Instant::now() < until)
            .unwrap_or(false)
    }

    pub fn active_mic_name(&self) -> String {
        self.mic_devices
            .get(self.selected_mic_idx)
            .cloned()
            .unwrap_or_else(|| "System Default".into())
    }

    pub fn health_for(&self, slot_id: &str) -> KeyHealth {
        self.key_health
            .get(slot_id)
            .cloned()
            .unwrap_or(KeyHealth::NotSet)
    }

    pub fn models_for(&self, slot_id: &str) -> Vec<String> {
        let mut models = self.discovered_models.get(slot_id).cloned()
            .unwrap_or_else(|| default_models_for(slot_id));
        if slot_id == "gemini" {
            for id in ["gemini-2.5-flash", "gemini-2.5-flash-lite"] {
                models.retain(|m| m != id);
                models.insert(0, id.into());
            }
        }
        models
    }

    pub fn save_config(&mut self) {
        if let Err(e) = self.config.save(&self.config_path) {
            self.status_banner = format!("Config save error: {e}");
        }
        self.bump_rev();
    }

    pub fn record_memory(&mut self, role: &str, content: &str, provider_id: &str, model: &str) {
        let trimmed = content.trim();
        if !trimmed.is_empty() {
            self.chat_feed.push((role == "user", trimmed.to_string()));
            if self.chat_feed.len() > 16 {
                let excess = self.chat_feed.len() - 16;
                self.chat_feed.drain(0..excess);
            }
        }
        if let Some(ref store) = self.memory_store {
            if store.append_memory(role, content, provider_id, model).is_ok() {
                self.memory_turns = store.memory_count().unwrap_or(self.memory_turns);
                self.bump_rev();
            }
        }
        self.bump_rev();
    }

    /// Formats the recent cross-model conversation history so ANY provider/model sees the same memory.
    pub fn build_memory_context(&self, limit: usize) -> String {
        let Some(ref store) = self.memory_store else {
            return String::new();
        };
        let Ok(entries) = store.recent_memory(limit) else {
            return String::new();
        };
        if entries.is_empty() {
            return String::new();
        }
        let mut buf = String::from("Shared conversation memory from earlier turns (persists across model switches):\n");
        for e in entries {
            let role_tag = if e.role == "user" { "User" } else { "Assistant" };
            buf.push_str(&format!("- {role_tag}: {}\n", e.content));
        }
        buf
    }

    pub fn clear_shared_memory(&mut self) {
        if let Some(ref store) = self.memory_store {
            let _ = store.clear_memory();
        }
        self.memory_turns = 0;
        self.chat_feed.clear();
        self.status_banner = "Cleared shared cross-model memory.".into();
        self.bump_rev();
    }

    pub fn toggle_live_voice_enabled(&mut self) {
        self.config.routing.live_voice_enabled = !self.config.routing.live_voice_enabled;
        let state = if self.config.routing.live_voice_enabled {
            "ENABLED"
        } else {
            "DISABLED (routing directly via Local Whisper -> Normal LLM)"
        };
        self.status_banner = format!("Live voice models {state}.");
        self.save_config();
    }

    pub fn toggle_normal_llm_enabled(&mut self) {
        self.config.routing.normal_llm_enabled = !self.config.routing.normal_llm_enabled;
        self.status_banner = format!(
            "Normal LLM routing {}.",
            if self.config.routing.normal_llm_enabled {
                "ENABLED"
            } else {
                "DISABLED"
            }
        );
        self.save_config();
    }

    pub fn toggle_local_whisper_enabled(&mut self) {
        self.config.routing.local_whisper_enabled = !self.config.routing.local_whisper_enabled;
        if self.config.routing.local_whisper_enabled {
            prewarm_local_whisper(self.config.live_models.local_whisper_model.clone());
        } else {
            shutdown_local_whisper();
        }
        self.status_banner = format!(
            "Local CPU Whisper STT {}.",
            if self.config.routing.local_whisper_enabled {
                "ENABLED"
            } else {
                "DISABLED"
            }
        );
        self.save_config();
    }

    pub fn toggle_auto_diagram(&mut self) {
        self.config.routing.auto_diagram_analysis = !self.config.routing.auto_diagram_analysis;
        self.status_banner = format!(
            "Smart diagram analysis {}.",
            if self.config.routing.auto_diagram_analysis {
                "ENABLED (draws diagram only when helpful)"
            } else {
                "DISABLED (voice/text only)"
            }
        );
        self.save_config();
    }

    pub fn toggle_isolation(&mut self) {
        let on = !self.config.routing.voice_isolation;
        self.config.routing.voice_isolation = on;
        self.mic_telemetry.isolation.store(on && !self.neural, Ordering::Release);
        self.save_config();
    }

    pub fn toggle_barge_in(&mut self) {
        self.config.routing.voice_barge_in = !self.config.routing.voice_barge_in;
        self.status_banner = if self.config.routing.voice_barge_in {
            "Voice barge-in ENABLED — deliberate speech interrupts TTS playback.".into()
        } else {
            "Voice barge-in DISABLED — mic muted during TTS (use Mute TTS or Esc to interrupt)."
                .into()
        };
        self.save_config();
    }

    pub fn toggle_speaker_filter(&mut self) {
        if self.mic_active && self.streaming_mic {
            self.status_banner = "Stop live streaming before learning your voice.".into();
        } else if self.speaker_filter.enabled {
            self.speaker_filter = Default::default();
            self.status_banner = "Voice samples cleared. All speakers accepted.".into();
        } else {
            self.speaker_filter.enabled = true;
            self.status_banner = "Start listening and say three short sentences with pauses.".into();
        }
        self.bump_rev();
    }

    pub fn toggle_screen_vision(&mut self) {
        self.guide_stream = false;
        self.config.routing.screen_vision_enabled = !self.config.routing.screen_vision_enabled;
        self.push_log(
            LogLevel::Info,
            "vision",
            format!(
                "Screen Vision & mouse/keyboard control {}.",
                if self.config.routing.screen_vision_enabled {
                    "ENABLED"
                } else {
                    "DISABLED"
                }
            ),
        );
        self.save_config();
    }

    pub fn set_profile(&mut self, profile: InstallProfile) {
        let prev_live = self.config.live_models.clone();
        let prev_ollama = self.config.ollama_url.clone();
        let prev_routing = self.config.routing.clone();
        self.config = AppConfig::for_profile(profile);
        self.config.live_models = prev_live;
        self.config.ollama_url = prev_ollama;
        self.config.routing = prev_routing;
        self.save_config();
        self.status_banner = format!("Switched profile to {:?}.", profile);
    }

    pub fn set_voice_mode(&mut self, mode: VoiceMode) {
        self.config.voice_mode = mode;
        self.save_config();
        self.status_banner = format!("Active voice engine: {}", self.active_voice_label());
    }

    pub fn set_execution_mode(&mut self, mode: ExecutionMode) {
        self.config.execution_mode = mode;
        self.save_config();
        self.status_banner = format!("Autonomy mode set to {:?}", mode);
    }

    /// Saves a comma-separated key pool into the given isolated slot (e.g. `gemini_live` vs `gemini`).
    fn store_slot_key(&mut self, slot_id: &str, raw_csv: &str) -> Option<String> {
        let keys: Vec<String> = raw_csv
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        if keys.is_empty() {
            return None;
        }
        let first = keys[0].clone();
        match self.vault.set_provider_keys(slot_id, keys) {
            Ok(_) => {
                self.key_health.insert(slot_id.to_string(), KeyHealth::Checking);
                self.bump_rev();
                Some(first)
            }
            Err(e) => {
                self.status_banner = format!("Vault save failed for '{slot_id}': {e}");
                self.bump_rev();
                None
            }
        }
    }

    /// Spawns a background live HTTP check that verifies the key & fetches all live models!
    pub fn spawn_verify_slot(shared: Arc<Mutex<Self>>, slot_id: String, secret_or_url: String) {
        {
            let mut app = shared.lock().unwrap();
            app.key_health.insert(slot_id.clone(), KeyHealth::Checking);
            app.status_banner = format!("Checking live API & fetching models for '{slot_id}'...");
            app.bump_rev();
        }

        std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build();
            let result = match rt {
                Ok(rt) => rt.block_on(verify_and_fetch_models(&slot_id, &secret_or_url)),
                Err(e) => Err(anyhow::anyhow!("Tokio init error: {e}")),
            };

            let mut app = shared.lock().unwrap();
            match result {
                Ok(models) => {
                    let count = models.len();
                    // Auto-snap selected model to a valid live model if current selection isn't in list
                    if let Some(first_model) = models.first().cloned() {
                        match slot_id.as_str() {
                            "gemini_live" => {
                                if !models.contains(&app.config.live_models.gemini_live_model) {
                                    app.config.live_models.gemini_live_model = first_model;
                                }
                            }
                            "groq_live" => {
                                if !models.contains(&app.config.live_models.groq_live_model) {
                                    app.config.live_models.groq_live_model = first_model;
                                }
                            }
                            "openai_live" => {
                                if !models.contains(&app.config.live_models.openai_live_model) {
                                    app.config.live_models.openai_live_model = first_model;
                                }
                            }
                            normal_prov => {
                                // Preserve user's saved model choice! Only auto-fill if empty.
                                for assignment in app.config.roles.values_mut() {
                                    if assignment.provider_id == normal_prov
                                        && assignment.model.trim().is_empty()
                                    {
                                        assignment.model = first_model.clone();
                                    }
                                }
                            }
                        }
                    }
                    app.discovered_models.insert(slot_id.clone(), models);
                    app.key_health
                        .insert(slot_id.clone(), KeyHealth::Live { model_count: count });
                    let _ = app.config.save(&app.config_path);
                    app.push_log(
                        LogLevel::Info,
                        &slot_id,
                        format!("Verified '{slot_id}' LIVE — discovered {count} models."),
                    );
                }
                Err(err) => {
                    let reason = err.to_string();
                    app.key_health.insert(
                        slot_id.clone(),
                        KeyHealth::Invalid {
                            reason: reason.clone(),
                        },
                    );
                    app.push_log(
                        LogLevel::Warn,
                        &slot_id,
                        format!("'{slot_id}' check failed: {reason}"),
                    );
                }
            }
            app.bump_rev();
        });
    }

    pub fn verify_all_configured(shared: Arc<Mutex<Self>>, only_live: bool) {
        let to_check: Vec<(String, String)> = {
            let app = shared.lock().unwrap();
            let mut list = Vec::new();
            let slots: Vec<&str> = if only_live {
                LIVE_KEY_SLOTS.to_vec()
            } else {
                LIVE_KEY_SLOTS
                    .iter()
                    .chain(LLM_KEY_SLOTS.iter())
                    .copied()
                    .collect()
            };
            for slot in slots {
                if let Ok(keys) = app.vault.load_provider_keys(slot) {
                    if let Some(k) = keys.first() {
                        list.push((slot.to_string(), k.clone()));
                    }
                }
            }
            if !only_live {
                list.push(("ollama".into(), app.config.ollama_url.clone()));
                list.push(("antigravity".into(), String::new()));
                list.push(("opencode".into(), String::new()));
            }
            list
        };

        for (slot, secret) in to_check {
            Self::spawn_verify_slot(shared.clone(), slot, secret);
        }
    }

    /// Checks if the configured PersonaPlex WebSocket tunnel (Colab Cloudflare or WSL2) is live.
    pub fn spawn_verify_personaplex(shared: Arc<Mutex<Self>>, ws_url: String) {
        {
            let mut app = shared.lock().unwrap();
            app.key_health
                .insert("personaplex".into(), KeyHealth::Checking);
            app.status_banner = format!("Checking PersonaPlex tunnel ({ws_url})...");
            app.bump_rev();
        }
        std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build();
            let res = match rt {
                Ok(rt) => rt.block_on(PersonaPlexBackend::check_tunnel_live(&ws_url)),
                Err(e) => Err(anyhow::anyhow!("Tokio error: {e}")),
            };
            let mut app = shared.lock().unwrap();
            match res {
                Ok(msg) => {
                    app.key_health.insert(
                        "personaplex".into(),
                        KeyHealth::Live {
                            model_count: PERSONAPLEX_VOICES.len(),
                        },
                    );
                    app.status_banner = msg;
                }
                Err(e) => {
                    let reason = e.to_string();
                    app.key_health.insert(
                        "personaplex".into(),
                        KeyHealth::Invalid {
                            reason: reason.clone(),
                        },
                    );
                    app.status_banner = format!("PersonaPlex offline: {reason}");
                }
            }
            app.bump_rev();
        });
    }

    /// Saves Live Voice API keys (kept 100% separate from normal LLM keys) and immediately verifies them live.
    pub fn save_and_verify_live_keys(shared: Arc<Mutex<Self>>, form: &mut SettingsForm) {
        let mut to_verify: Vec<(String, String)> = Vec::new();
        let pp_url_to_check: Option<String>;
        {
            let mut app = shared.lock().unwrap();
            if let Some(k) = app.store_slot_key("gemini_live", &form.gemini_live_key.text) {
                form.gemini_live_key = TextEdit::new("");
                to_verify.push(("gemini_live".into(), k));
            } else if let Ok(existing) = app.vault.next_key("gemini_live") {
                to_verify.push(("gemini_live".into(), existing));
            }

            if let Some(k) = app.store_slot_key("groq_live", &form.groq_live_key.text) {
                form.groq_live_key = TextEdit::new("");
                to_verify.push(("groq_live".into(), k));
            } else if let Ok(existing) = app.vault.next_key("groq_live") {
                to_verify.push(("groq_live".into(), existing));
            }

            if let Some(k) = app.store_slot_key("openai_live", &form.openai_live_key.text) {
                form.openai_live_key = TextEdit::new("");
                to_verify.push(("openai_live".into(), k));
            } else if let Ok(existing) = app.vault.next_key("openai_live") {
                to_verify.push(("openai_live".into(), existing));
            }

            if !form.personaplex_url.text.trim().is_empty() {
                // Clean any accidental ?voice_prompt=... suffix if user pasted the full link
                let raw = form.personaplex_url.text.trim();
                let cleaned = raw.split('?').next().unwrap_or(raw).to_string();
                app.config.personaplex.ws_url = cleaned.clone();
                form.personaplex_url = TextEdit::new(&cleaned);
            }
            if !form.personaplex_persona.text.trim().is_empty() {
                app.config.personaplex.text_prompt =
                    form.personaplex_persona.text.trim().to_string();
            }
            pp_url_to_check = Some(app.config.personaplex.ws_url.clone());
            app.save_config();
            app.status_banner = "Saved Live Voice config. Verifying active endpoints...".into();
        }

        for (slot, key) in to_verify {
            Self::spawn_verify_slot(shared.clone(), slot, key);
        }
        if let Some(pp_url) = pp_url_to_check {
            Self::spawn_verify_personaplex(shared, pp_url);
        }
    }

    /// Saves Normal LLM / Vision API keys and immediately verifies them & fetches all live models.
    pub fn save_and_verify_llm_keys(shared: Arc<Mutex<Self>>, form: &mut SettingsForm) {
        let mut to_verify: Vec<(String, String)> = Vec::new();
        {
            let mut app = shared.lock().unwrap();
            let entries = [
                ("openai", &mut form.openai_key),
                ("anthropic", &mut form.anthropic_key),
                ("gemini", &mut form.gemini_llm_key),
                ("groq", &mut form.groq_llm_key),
                ("openrouter", &mut form.openrouter_key),
            ];
            for (slot, edit) in entries {
                if let Some(k) = app.store_slot_key(slot, &edit.text) {
                    *edit = TextEdit::new("");
                    to_verify.push((slot.into(), k));
                } else if let Ok(existing) = app.vault.next_key(slot) {
                    to_verify.push((slot.into(), existing));
                }
            }

            if !form.ollama_url.text.trim().is_empty() {
                app.config.ollama_url = form.ollama_url.text.trim().to_string();
            }
            to_verify.push(("ollama".into(), app.config.ollama_url.clone()));
            to_verify.push(("antigravity".into(), String::new()));
            to_verify.push(("opencode".into(), String::new()));

            app.save_config();
            app.status_banner = "Saved LLM keys & routing. Checking live endpoints & models...".into();
        }

        for (slot, key) in to_verify {
            Self::spawn_verify_slot(shared.clone(), slot, key);
        }
    }

    /// Dropdown option query + selection handler for both Live Models and Normal Role Providers/Models.
    pub fn dropdown_items(&self, target: DropdownTarget) -> (String, String, Vec<String>) {
        match target {
            DropdownTarget::MicDevice => {
                let list = if self.mic_devices.is_empty() {
                    vec!["System Default".into()]
                } else {
                    self.mic_devices.clone()
                };
                (
                    format!("Select Microphone Input ({} detected)", list.len()),
                    self.active_mic_name(),
                    list,
                )
            }
            DropdownTarget::LocalWhisperModel => (
                "Select Local CPU Whisper STT Model (0 API key · 0 Gemini)".into(),
                self.config.live_models.local_whisper_model.clone(),
                LOCAL_WHISPER_MODELS.iter().map(|s| s.to_string()).collect(),
            ),
            DropdownTarget::LiveGeminiModel => (
                "Select Gemini Live Audio Model".into(),
                self.config.live_models.gemini_live_model.clone(),
                self.models_for("gemini_live"),
            ),
            DropdownTarget::LiveGroqModel => (
                "Select Groq Live Audio / STT Model".into(),
                self.config.live_models.groq_live_model.clone(),
                self.models_for("groq_live"),
            ),
            DropdownTarget::LiveOpenAiModel => (
                "Select OpenAI Realtime Audio Model".into(),
                self.config.live_models.openai_live_model.clone(),
                self.models_for("openai_live"),
            ),
            DropdownTarget::PersonaPlexVoice => (
                "Select PersonaPlex Voice Preset (18 official .pt voices)".into(),
                self.config.personaplex.voice_prompt.clone(),
                PERSONAPLEX_VOICES.iter().map(|s| s.to_string()).collect(),
            ),
            DropdownTarget::KokoroPreset => (
                "Select Kokoro CPU Voice Preset".into(),
                self.config.live_models.kokoro_preset.clone(),
                self.models_for("kokoro_cpu"),
            ),
            DropdownTarget::RoleProvider(role) => {
                let current = self
                    .config
                    .roles
                    .get(&role)
                    .map(|r| r.provider_id.clone())
                    .unwrap_or_else(|| "gemini".into());
                (
                    format!("Select Provider for {:?}", role),
                    current,
                    if role == ModelRole::Screen {
                        ["gemini", "openai", "anthropic", "openrouter"].into_iter().map(String::from).collect()
                    } else { llm_provider_options() },
                )
            }
            DropdownTarget::RoleModel(role) => {
                let (prov, current_model) = self
                    .config
                    .roles
                    .get(&role)
                    .map(|r| (r.provider_id.clone(), r.model.clone()))
                    .unwrap_or_else(|| ("gemini".into(), "gemini-2.5-flash-lite".into()));
                let list = self.models_for(&prov);
                (
                    format!("Select Model for {:?} ({} · {} models)", role, prov, list.len()),
                    current_model,
                    list,
                )
            }
        }
    }

    pub fn apply_dropdown_choice(&mut self, target: DropdownTarget, value: String) {
        match target {
            DropdownTarget::MicDevice => {
                if let Some(idx) = self.mic_devices.iter().position(|m| m == &value) {
                    self.selected_mic_idx = idx;
                }
                self.status_banner = format!("Microphone switched to '{value}'. Re-click Start listening if already active.");
            }
            DropdownTarget::LocalWhisperModel => {
                self.config.live_models.local_whisper_model = value.clone();
                prewarm_local_whisper(value.clone());
                self.status_banner = format!("Local Whisper STT switched to {value} (warming in RAM...).");
            }
            DropdownTarget::LiveGeminiModel => {
                self.config.live_models.gemini_live_model = value.clone();
                self.status_banner = format!("Gemini Live model set to {value}");
            }
            DropdownTarget::LiveGroqModel => {
                self.config.live_models.groq_live_model = value.clone();
                self.status_banner = format!("Groq Live STT model set to {value}");
            }
            DropdownTarget::LiveOpenAiModel => {
                self.config.live_models.openai_live_model = value.clone();
                self.status_banner = format!("OpenAI Realtime model set to {value}");
            }
            DropdownTarget::PersonaPlexVoice => {
                self.config.personaplex.voice_prompt = value.clone();
                self.status_banner = format!("PersonaPlex voice set to {value}");
            }
            DropdownTarget::KokoroPreset => {
                self.config.live_models.kokoro_preset = value.clone();
                self.status_banner = format!("Kokoro CPU voice set to {value}");
            }
            DropdownTarget::RoleProvider(role) => {
                let first_model = self
                    .models_for(&value)
                    .into_iter()
                    .next()
                    .unwrap_or_else(|| "default".into());
                self.config.roles.insert(
                    role,
                    RoleAssignment {
                        provider_id: value.clone(),
                        model: first_model.clone(),
                    },
                );
                self.status_banner =
                    format!("{:?} switched to {} / {}", role, value, first_model);
            }
            DropdownTarget::RoleModel(role) => {
                let prov = self
                    .config
                    .roles
                    .get(&role)
                    .map(|r| r.provider_id.clone())
                    .unwrap_or_else(|| "gemini".into());
                self.config.roles.insert(
                    role,
                    RoleAssignment {
                        provider_id: prov.clone(),
                        model: value.clone(),
                    },
                );
                self.status_banner = format!("{:?} model set to {} / {}", role, prov, value);
            }
        }
        self.save_config();
    }

    pub fn submit_text_command(shared: Arc<Mutex<Self>>, form: &mut SettingsForm) {
        let cmd = form.command_input.text.trim().to_string();
        if cmd.is_empty() {
            return;
        }
        form.command_input = TextEdit::new("");
        {
            let mut app = shared.lock().unwrap();
            app.overlay_chat_pinned = false;
            app.bump_rev();
        }
        crate::fallback::spawn_text_command(shared, cmd);
    }

    pub fn toggle_mic(shared: Arc<Mutex<Self>>) {
        let mut app = shared.lock().unwrap();
        app.pending_tab = None;
        if app.mic_active {
            app.guide_stream = false;
            app.mic_stop.store(true, Ordering::Relaxed);
            app.mic_handle = None;
            app.mic_active = false;
            app.mic_level = 0.0;
            app.mic_bands = [0.0; 8];
            app.speech_active = false;
            app.status_banner = "Live voice session stopped (0-idle-burn active).".into();
            app.bump_rev();
            return;
        }

        // Allocate fresh isolated stop flag & telemetry per session so any exiting prior stream
        // cannot race and overwrite the new session's telemetry.
        app.mic_stop.store(true, Ordering::Relaxed);
        let new_stop = Arc::new(AtomicBool::new(false));
        let new_telemetry = Arc::new(MicTelemetry::default());
        new_telemetry.isolation.store(app.config.routing.voice_isolation && !app.neural, Ordering::Release);
        let mic_label = app
            .mic_devices
            .get(app.selected_mic_idx)
            .cloned()
            .unwrap_or_else(|| "System Default".into());
        let preferred = if app.selected_mic_idx == 0 {
            None
        } else {
            app.mic_devices.get(app.selected_mic_idx).cloned()
        };
        let voice_mode = app.config.voice_mode;
        let live_voice_enabled = app.config.routing.live_voice_enabled;
        let pp_cfg = app.config.personaplex.clone();

        let (mic_tx, mic_rx) = mpsc::channel::<MicAudioChunk>(48);
        match start_live_mic(
            preferred,
            new_telemetry.clone(),
            new_stop.clone(),
            mic_tx,
        ) {
            Ok(handle) => {
                app.mic_stop = new_stop.clone();
                app.mic_telemetry = new_telemetry;
                app.mic_handle = Some(handle);
                app.mic_active = true;

                app.streaming_mic = live_voice_enabled && voice_mode == VoiceMode::PersonaPlexWs
                    && !app.speaker_filter.enabled && !app.neural;
                if app.guide_stream && app.config.routing.screen_vision_enabled && !app.neural && !app.speaker_filter.enabled {
                    app.streaming_mic = true;
                    let backend = GeminiLiveBackend::new(app.vault.clone(),app.config.live_models.gemini_live_model.clone());
                    let state = shared.clone();
                    std::thread::spawn(move || {
                        if let Ok(rt) = tokio::runtime::Builder::new_current_thread().enable_all().build() {
                            rt.block_on(crate::engine::guide(state, backend, mic_rx, new_stop));
                        }
                    });
                    app.status_banner = "Connecting Gemini Live guidance. Sharing mic and primary screen until stopped.".into();
                } else if app.streaming_mic {
                    let (spk_tx, spk_rx) = mpsc::channel::<Vec<f32>>(64);
                    let spk_ok = start_live_speaker(new_stop.clone(), spk_rx).is_ok();
                    let (ev_tx, mut ev_rx) = mpsc::channel::<VoiceEvent>(64);
                    let shared_ws = shared.clone();
                    let shared_ev = shared.clone();
                    let stop_ws = new_stop.clone();

                    // Try PersonaPlex 24 kHz Ogg-Opus; if tunnel is offline, automatically hand `mic_rx`
                    // straight to the Normal LLM Fallback loop (Gemini / Groq -> Diagrams + Control + TTS)!
                    std::thread::spawn(move || {
                        let rt = tokio::runtime::Builder::new_current_thread()
                            .enable_all()
                            .build();
                        let tunnel_live = match &rt {
                            Ok(rt) => rt
                                .block_on(PersonaPlexBackend::check_tunnel_live(&pp_cfg.ws_url))
                                .is_ok(),
                            Err(_) => false,
                        };

                        if tunnel_live {
                            if let Ok(rt) = rt {
                                let backend = PersonaPlexBackend::new(pp_cfg);
                                if let Err(e) = rt.block_on(backend.run_full_duplex_bridge(
                                    mic_rx,
                                    spk_tx,
                                    ev_tx.clone(),
                                    stop_ws,
                                )) {
                                    let _ = ev_tx.blocking_send(VoiceEvent::Error(e.to_string()));
                                }
                            }
                        } else {
                            {
                                let mut a = shared_ws.lock().unwrap();
                                a.status_banner =
                                    "PersonaPlex offline — auto-switched to Normal LLM fallback (speak now!)."
                                        .into();
                                a.bump_rev();
                            }
                            crate::fallback::run_llm_fallback_loop(shared_ws, mic_rx, stop_ws);
                        }
                    });

                    // Pump live PersonaPlex text tokens & status straight into the Rune UI & Overlay
                    std::thread::spawn(move || {
                        let mut transcript = String::new();
                        while let Some(ev) = ev_rx.blocking_recv() {
                            let mut a = shared_ev.lock().unwrap();
                            match ev {
                                VoiceEvent::Ready => {
                                    a.key_health.insert(
                                        "personaplex".into(),
                                        KeyHealth::Live {
                                            model_count: PERSONAPLEX_VOICES.len(),
                                        },
                                    );
                                    a.status_banner =
                                        "PersonaPlex LIVE — speak now! Full-duplex 24kHz Ogg-Opus active."
                                            .into();
                                }
                                VoiceEvent::AssistantMonologue(tok) => {
                                    transcript.push_str(&tok);
                                    if transcript.len() > 140 {
                                        let cut = transcript.len() - 120;
                                        let boundary = transcript
                                            .char_indices()
                                            .find(|(i, _)| *i >= cut)
                                            .map(|(i, _)| i)
                                            .unwrap_or(0);
                                        transcript = transcript[boundary..].to_string();
                                    }
                                    let line = format!("PersonaPlex: {}", transcript.trim());
                                    a.scene.active_spoken_cue = Some(line.clone());
                                    a.set_overlay_reply(transcript.trim().to_string(), 18);
                                    a.status_banner = line;
                                }
                                VoiceEvent::Error(err) => {
                                    a.status_banner = format!("PersonaPlex error: {err}");
                                }
                                _ => {}
                            }
                            a.bump_rev();
                        }
                    });

                    app.status_banner = format!(
                        "Connecting PersonaPlex (auto-fallback to Normal LLM if offline, speaker={})...",
                        if spk_ok { "ready" } else { "unavailable" }
                    );
                } else {
                    let shared_fb = shared.clone();
                    let stop_fb = new_stop.clone();
                    std::thread::spawn(move || {
                        crate::fallback::run_llm_fallback_loop(shared_fb, mic_rx, stop_fb);
                    });
                    app.status_banner = format!(
                        "Listening on {} — speak now (routes to Normal LLM + Live Diagrams + TTS).",
                        mic_label
                    );
                }
            }
            Err(e) => {
                app.status_banner = format!("Mic start failed: {e}");
            }
        }
        app.bump_rev();
    }

    pub fn run_live_diagnostics(&mut self) {
        let mut opt = PcOptimizer::new();
        let diag = opt.diagnose();
        self.scene = DiagramScene::default();
        for op in opt.diagnostics_to_draw_ops(&diag) {
            self.scene.apply_op(op);
        }
        self.status_banner = format!(
            "Live PC Diagnostics updated — CPU {:.0}%, RAM {:.0}%.",
            diag.cpu_usage_percent, diag.ram_usage_percent
        );
        self.bump_diagram_rev();
    }

    pub fn shutdown_all(&mut self) {
        self.emergency_stop();
        shutdown_local_whisper();
    }

    pub fn emergency_stop(&mut self) {
        self.guide_stream = false;
        voice_os_voice::tts::interrupt();
        self.pending_tab = None;
        self.pending_approval = None;
        self.overlay_reply = None;
        self.overlay_reply_until = None;
        self.mic_stop.store(true, Ordering::Relaxed);
        self.mic_active = false;
        self.config.execution_mode = ExecutionMode::ExplainOnly;
        self.status_banner =
            "Stop triggered: Mic muted & autonomy locked to Explain only.".into();
        self.bump_rev();
    }

    pub fn active_voice_label(&self) -> String {
        let backend: Box<dyn VoiceBackend> = match self.config.voice_mode {
            VoiceMode::GeminiLiveFree => Box::new(GeminiLiveBackend::new(
                self.vault.clone(),
                self.config.live_models.gemini_live_model.clone(),
            )),
            VoiceMode::CpuHybridKokoro => Box::new(CpuHybridVoiceBackend::new(
                self.config.live_models.kokoro_preset.clone(),
                true,
            )),
            VoiceMode::PersonaPlexWs => {
                Box::new(PersonaPlexBackend::new(self.config.personaplex.clone()))
            }
        };
        backend.name().to_string()
    }
}

pub struct WindowState {
    pub is_overlay: bool,
    pub page: Page,
    pub open_dropdown: Option<DropdownTarget>,
    pub show_logs_modal: bool,
    pub last_seen_rev: u64,
    pub shared: Arc<Mutex<SharedApp>>,
    pub form: SettingsForm,
    pub overlays: Arc<Mutex<Vec<rune::WindowHandle>>>,
}
