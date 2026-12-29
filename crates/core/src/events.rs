use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Provenance tag used by the Prompt-Injection Firewall.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrustSource {
    /// Direct user microphone speech or keyboard command.
    SignedUserVoice,
    /// Extracted from a webpage, email, document, or screen OCR (untrusted!).
    UntrustedScreenOrDom,
    /// Deterministic local macro replay previously approved by user.
    VerifiedLocalMacro,
}

/// NOCA's Fastest-Path Escalation Ladder (ordered fastest -> slowest).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ControllerKind {
    McpTool,
    Terminal,
    BrowserCdp,
    WindowsUia,
    PixelVision,
    PcOptimizer,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActionProposal {
    pub id: Uuid,
    pub task_id: Uuid,
    pub controller: ControllerKind,
    pub action_name: String,
    pub params: serde_json::Value,
    pub rationale: String,
    pub source: TrustSource,
    /// Optional SHA-256 hash of screen state when this action was proposed (NOCA stale-screen guard).
    pub expected_screen_hash: Option<String>,
    pub destructive: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SystemEvent {
    VoiceUtterance {
        id: Uuid,
        text: String,
        timestamp: DateTime<Utc>,
    },
    BargeInInterrupt {
        reason: String,
    },
    EmergencyKillSwitch {
        trigger: String,
    },
    DiagramOpStreamed {
        raw_ndjson_line: String,
    },
    ActionProposed(ActionProposal),
    ActionApproved {
        proposal_id: Uuid,
    },
    ActionRejected {
        proposal_id: Uuid,
        reason: String,
    },
    ActionExecuted {
        proposal_id: Uuid,
        ok: bool,
        summary: String,
    },
    ResourceThrottleChanged {
        throttled: bool,
        reason: String,
    },
}
