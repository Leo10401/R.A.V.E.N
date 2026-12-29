use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::VecDeque;
use voice_os_core::{ActionProposal, ControllerKind, ExecutionMode, TrustSource};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum FirewallDecision {
    Allow,
    RequireUserApproval { reason: String },
    Deny { reason: String },
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct RedactRect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindowRegion {
    pub title: String,
    pub process_name: String,
    pub rect: RedactRect,
}

/// NOCA "Model Proposes, Code Decides" Firewall:
/// - Prompt-Injection guard (Untrusted screen/DOM cannot trigger shell/destructive ops)
/// - Stale-screen guard (rejects clicks if screen hash changed since proposal)
/// - Loop breaker (halts after 2 identical no-op action+screen pairs)
/// - Zero-Frame RAM privacy redactor (blacks out password managers/banking/.env before encoding)
pub struct SafetyFirewall {
    execution_mode: ExecutionMode,
    redacted_patterns: Vec<String>,
    recent_hashes: VecDeque<String>,
}

impl SafetyFirewall {
    pub fn new(execution_mode: ExecutionMode, redacted_patterns: Vec<String>) -> Self {
        Self {
            execution_mode,
            redacted_patterns,
            recent_hashes: VecDeque::with_capacity(8),
        }
    }

    pub fn set_mode(&mut self, mode: ExecutionMode) {
        self.execution_mode = mode;
    }

    pub fn evaluate(
        &mut self,
        proposal: &ActionProposal,
        current_screen_hash: Option<&str>,
    ) -> FirewallDecision {
        // 1. Read-only / tutor / dry-run modes never execute OS mutations.
        match self.execution_mode {
            ExecutionMode::ExplainOnly | ExecutionMode::GuideMe | ExecutionMode::DryRun => {
                return FirewallDecision::Deny {
                    reason: format!(
                        "Execution mode is {:?}; OS actions are disabled (visual outline only).",
                        self.execution_mode
                    ),
                };
            }
            ExecutionMode::DoAndExplain => {}
        }

        // 2. Prompt-Injection Firewall:
        //    - Hard-deny Terminal or destructive actions from untrusted screen/DOM content.
        //    - Require explicit user approval for ANY other untrusted-origin action (never auto-allow!).
        if proposal.source == TrustSource::UntrustedScreenOrDom {
            if proposal.destructive || proposal.controller == ControllerKind::Terminal {
                return FirewallDecision::Deny {
                    reason: "Blocked potential indirect prompt injection from untrusted screen/DOM content.".into(),
                };
            }
            return FirewallDecision::RequireUserApproval {
                reason: "Action originated from untrusted screen/DOM content; explicit user approval required.".into(),
            };
        }

        // 3. NOCA Stale-Screen Guard: block clicks/UI actions if screen changed since model saw it.
        if let (Some(expected), Some(actual)) =
            (proposal.expected_screen_hash.as_deref(), current_screen_hash)
        {
            if expected != actual {
                return FirewallDecision::Deny {
                    reason: "Stale screen detected: display changed after action was proposed.".into(),
                };
            }
        }

        // 4. Loop Breaker: halt if identical action + screen hash repeats twice in a row.
        let sig = self.compute_action_sig(proposal, current_screen_hash);
        let repeat_count = self.recent_hashes.iter().filter(|h| **h == sig).count();
        if repeat_count >= 2 {
            return FirewallDecision::RequireUserApproval {
                reason: "Loop breaker triggered: identical action repeated without state change.".into(),
            };
        }
        if self.recent_hashes.len() >= 6 {
            self.recent_hashes.pop_front();
        }
        self.recent_hashes.push_back(sig);

        // 5. Hardcoded sensitive action confirmations (Pay / Buy / Delete / Password / Shell).
        let action_lower = proposal.action_name.to_lowercase();
        let params_lower = proposal.params.to_string().to_lowercase();
        let sensitive_keywords = [
            "delete",
            "remove",
            "format",
            "pay",
            "checkout",
            "purchase",
            "password",
            "submit",
            "send_email",
        ];
        if proposal.destructive
            || sensitive_keywords
                .iter()
                .any(|k| action_lower.contains(k) || params_lower.contains(k))
        {
            return FirewallDecision::RequireUserApproval {
                reason: format!("Sensitive or destructive action: {}", proposal.action_name),
            };
        }

        FirewallDecision::Allow
    }

    fn compute_action_sig(&self, proposal: &ActionProposal, screen_hash: Option<&str>) -> String {
        let mut hasher = Sha256::new();
        hasher.update(proposal.action_name.as_bytes());
        hasher.update(proposal.params.to_string().as_bytes());
        if let Some(h) = screen_hash {
            hasher.update(h.as_bytes());
        }
        format!("{:x}", hasher.finalize())
    }

    /// Computes rectangles to black out in raw RGBA frame memory before any cloud encoding (0-frame leak).
    pub fn find_sensitive_rects(&self, windows: &[WindowRegion]) -> Vec<RedactRect> {
        windows
            .iter()
            .filter(|w| {
                let t = w.title.to_lowercase();
                let p = w.process_name.to_lowercase();
                self.redacted_patterns.iter().any(|pat| {
                    let pat_l = pat.to_lowercase();
                    t.contains(&pat_l) || p.contains(&pat_l)
                })
            })
            .map(|w| w.rect)
            .collect()
    }

    /// Blanks sensitive rectangles directly in an RGBA8 pixel buffer in-place.
    pub fn redact_rgba_in_place(
        &self,
        rgba: &mut [u8],
        frame_width: u32,
        frame_height: u32,
        rects: &[RedactRect],
    ) {
        let w = frame_width as i32;
        let h = frame_height as i32;
        for r in rects {
            let x0 = r.x.clamp(0, w);
            let y0 = r.y.clamp(0, h);
            let x1 = (r.x + r.width).clamp(0, w);
            let y1 = (r.y + r.height).clamp(0, h);
            for y in y0..y1 {
                for x in x0..x1 {
                    let idx = ((y as u32 * frame_width + x as u32) * 4) as usize;
                    if idx + 3 < rgba.len() {
                        rgba[idx] = 0;
                        rgba[idx + 1] = 0;
                        rgba[idx + 2] = 0;
                        rgba[idx + 3] = 255;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn sample_proposal(source: TrustSource, destructive: bool, hash: Option<&str>) -> ActionProposal {
        ActionProposal {
            id: Uuid::new_v4(),
            task_id: Uuid::new_v4(),
            controller: ControllerKind::Terminal,
            action_name: "run_shell".into(),
            params: serde_json::json!({"cmd": "echo hi"}),
            rationale: "test".into(),
            source,
            expected_screen_hash: hash.map(String::from),
            destructive,
        }
    }

    #[test]
    fn blocks_prompt_injection_from_untrusted_screen() {
        let mut fw = SafetyFirewall::new(ExecutionMode::DoAndExplain, vec!["1Password".into()]);
        let p = sample_proposal(TrustSource::UntrustedScreenOrDom, false, None);
        assert!(matches!(fw.evaluate(&p, None), FirewallDecision::Deny { .. }));

        // Non-destructive browser navigation from untrusted DOM must STILL require approval.
        let mut browser_p = sample_proposal(TrustSource::UntrustedScreenOrDom, false, None);
        browser_p.controller = ControllerKind::BrowserCdp;
        browser_p.action_name = "navigate".into();
        assert!(matches!(
            fw.evaluate(&browser_p, None),
            FirewallDecision::RequireUserApproval { .. }
        ));
    }

    #[test]
    fn blocks_stale_screen_click() {
        let mut fw = SafetyFirewall::new(ExecutionMode::DoAndExplain, vec![]);
        let p = sample_proposal(TrustSource::SignedUserVoice, false, Some("hash_old"));
        assert!(matches!(
            fw.evaluate(&p, Some("hash_new")),
            FirewallDecision::Deny { .. }
        ));
    }

    #[test]
    fn redacts_password_manager_pixels_in_ram() {
        let fw = SafetyFirewall::new(ExecutionMode::DoAndExplain, vec!["Bitwarden".into()]);
        let rects = fw.find_sensitive_rects(&[WindowRegion {
            title: "Bitwarden Vault".into(),
            process_name: "bitwarden.exe".into(),
            rect: RedactRect {
                x: 0,
                y: 0,
                width: 2,
                height: 2,
            },
        }]);
        assert_eq!(rects.len(), 1);
        let mut buf = vec![255u8; 4 * 4 * 4];
        fw.redact_rgba_in_place(&mut buf, 4, 4, &rects);
        assert_eq!(&buf[0..4], &[0, 0, 0, 255]);
        assert_eq!(&buf[8..12], &[255, 255, 255, 255]);
    }
}
