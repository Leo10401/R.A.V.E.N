use crate::config::ExecutionMode;
use crate::events::{ActionProposal, ControllerKind, SystemEvent};
use tokio::sync::broadcast;
use uuid::Uuid;

/// Fast Reflex Path vs. Deep NOCA Planner Path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoutePath {
    /// Deterministic 0-token replay from SQLite learned macro cache.
    CachedMacroReplay,
    /// 1-hop fast reflex for simple commands ("click X", "scroll down", "mute", "explain this").
    FastReflex,
    /// Full NOCA Planner -> Executor -> Assessor loop for multi-step or risky goals.
    DeepNocaPlanner,
}

pub struct NocaOrchestrator {
    pub execution_mode: ExecutionMode,
    tx: broadcast::Sender<SystemEvent>,
}

impl NocaOrchestrator {
    pub fn new(execution_mode: ExecutionMode, channel_capacity: usize) -> Self {
        let (tx, _) = broadcast::channel(channel_capacity);
        Self { execution_mode, tx }
    }

    pub fn subscribe(&self) -> broadcast::Receiver<SystemEvent> {
        self.tx.subscribe()
    }

    pub fn emit(&self, event: SystemEvent) {
        let _ = self.tx.send(event);
    }

    /// Classifies an utterance into CachedMacroReplay, FastReflex, or DeepNocaPlanner.
    pub fn classify_route(&self, utterance: &str, has_cached_macro: bool) -> RoutePath {
        if has_cached_macro {
            return RoutePath::CachedMacroReplay;
        }
        let lower = utterance.trim().to_lowercase();
        let word_count = lower.split_whitespace().count();
        let simple_prefixes = [
            "click ",
            "scroll ",
            "open ",
            "close ",
            "mute",
            "unmute",
            "stop",
            "undo",
            "explain ",
            "show me ",
            "highlight ",
        ];
        if word_count <= 7 && simple_prefixes.iter().any(|p| lower.starts_with(p)) {
            RoutePath::FastReflex
        } else {
            RoutePath::DeepNocaPlanner
        }
    }

    /// Picks the fastest NOCA controller eligible for an action category.
    pub fn fastest_controller_for(action_name: &str) -> ControllerKind {
        match action_name {
            a if a.starts_with("mcp.") => ControllerKind::McpTool,
            "run_shell" | "read_file" | "write_file" | "launch_app" | "kill_process" => {
                ControllerKind::Terminal
            }
            "navigate" | "dom_click" | "dom_type" | "read_dom" => ControllerKind::BrowserCdp,
            "uia_click" | "uia_focus" | "uia_tree" => ControllerKind::WindowsUia,
            "pc_diagnose" | "pc_optimize" => ControllerKind::PcOptimizer,
            _ => ControllerKind::PixelVision,
        }
    }

    pub fn trigger_kill_switch(&self, trigger: impl Into<String>) {
        self.emit(SystemEvent::EmergencyKillSwitch {
            trigger: trigger.into(),
        });
    }

    pub fn propose_action(&self, proposal: ActionProposal) -> Uuid {
        let id = proposal.id;
        self.emit(SystemEvent::ActionProposed(proposal));
        id
    }
}
