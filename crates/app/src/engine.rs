use crate::fallback::foreground_id;
use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use voice_os_controllers::{virtual_screen_rect, ScreenRect};

fn default_ctrl_w() -> i32 {
    48
}
fn default_ctrl_h() -> i32 {
    28
}

#[derive(Deserialize, Serialize, Clone, PartialEq, Eq, Debug)]
pub struct Control {
    pub name: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub aid: String,
    #[serde(default)]
    pub cls: String,
    pub x: i32,
    pub y: i32,
    #[serde(default = "default_ctrl_w")]
    pub w: i32,
    #[serde(default = "default_ctrl_h")]
    pub h: i32,
    #[serde(default)]
    pub focus: bool,
}

impl Control {
    /// Checks whether physical desktop point `(px, py)` falls inside this control's bounding box expanded by `margin` px.
    pub fn contains_with_margin(&self, px: i32, py: i32, margin: i32) -> bool {
        let half_w = (self.w.max(2) / 2).saturating_add(margin.max(0));
        let half_h = (self.h.max(2) / 2).saturating_add(margin.max(0));
        (px - self.x).abs() <= half_w && (py - self.y).abs() <= half_h
    }
}

#[derive(Deserialize, Clone, Debug)]
pub struct Snapshot {
    pub warning: bool,
    pub controls: Vec<Control>,
    #[serde(skip)]
    pub window: isize,
}

fn normalized(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// Splits camelCase, PascalCase, snake_case, and kebab-case identifiers (e.g. `btnConfirmPurchase`)
/// into space-separated lowercase words so `AutomationId` and `ClassName` semantics can be inspected.
fn split_identifier_tokens(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 8);
    let mut prev_lower = false;
    for ch in raw.chars() {
        if ch.is_alphanumeric() {
            if ch.is_uppercase() && prev_lower {
                out.push(' ');
            }
            for lc in ch.to_lowercase() {
                out.push(lc);
            }
            prev_lower = ch.is_lowercase();
        } else {
            out.push(' ');
            prev_lower = false;
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlRisk {
    Safe,
    AmbiguousBlank,
    Destructive,
    FinancialOrPurchase,
    ExternalSendOrPublish,
    PrivilegeOrConsent,
}

impl ControlRisk {
    pub fn effect_tag(self) -> &'static str {
        match self {
            Self::Safe => "harmless_navigation",
            Self::AmbiguousBlank => "unlabeled_ambiguous_control",
            Self::Destructive => "destructive_delete_or_discard",
            Self::FinancialOrPurchase => "financial_or_purchase",
            Self::ExternalSendOrPublish => "external_send_or_publish",
            Self::PrivilegeOrConsent => "privilege_or_permission_grant",
        }
    }

    pub fn human_consequence(self) -> &'static str {
        match self {
            Self::Safe => "harmless UI interaction",
            Self::AmbiguousBlank => "activating an unlabeled or icon-only control with unknown effect",
            Self::Destructive => "deleting, discarding, or permanently closing data",
            Self::FinancialOrPurchase => "submitting a payment, purchase, or order",
            Self::ExternalSendOrPublish => "sending, submitting, or publishing external data",
            Self::PrivilegeOrConsent => "granting permissions or system access",
        }
    }
}

const DESTRUCTIVE_PHRASES: &[&str] = &[
    "delete",
    "remove",
    "discard",
    "erase",
    "wipe",
    "format",
    "uninstall",
    "reset all",
    "clear all",
    "close all",
    "close window",
    "don't save",
    "dont save",
    "terminate",
    "deactivate",
    "revoke",
    // Localized (ES / FR / DE / PT / ZH / JA / RU)
    "eliminar",
    "borrar",
    "descartar",
    "supprimer",
    "effacer",
    "abandonner",
    "löschen",
    "loschen",
    "verwerfen",
    "entfernen",
    "excluir",
    "apagar",
    "删除",
    "清除",
    "卸载",
    "削除",
    "破棄",
    "消去",
    "удалить",
];

const FINANCIAL_PHRASES: &[&str] = &[
    "purchase",
    "buy now",
    "buy",
    "pay now",
    "pay",
    "checkout",
    "check out",
    "place order",
    "complete order",
    "confirm order",
    "subscribe",
    "transfer funds",
    "wire",
    // Localized
    "pagar",
    "comprar",
    "finalizar compra",
    "acheter",
    "payer",
    "commander",
    "kaufen",
    "bezahlen",
    "jetzt kaufen",
    "支付",
    "付款",
    "购买",
    "结账",
    "購入",
    "支払",
    "決済",
    "注文を確定",
    "оплатить",
    "купить",
];

const EXTERNAL_SEND_PHRASES: &[&str] = &[
    "submit",
    "send message",
    "send email",
    "send",
    "publish",
    "post now",
    "deploy",
    "broadcast",
    "share publicly",
    // Localized
    "enviar",
    "publicar",
    "envoyer",
    "publier",
    "soumettre",
    "senden",
    "absenden",
    "veröffentlichen",
    "发送",
    "提交",
    "发布",
    "送信",
    "投稿",
    "公開",
    "отправить",
    "опубликовать",
];

const PRIVILEGE_PHRASES: &[&str] = &[
    "allow access",
    "allow",
    "authorize",
    "grant permission",
    "grant access",
    "trust this",
    "enable admin",
    "confirm",
    // Localized
    "permitir",
    "autorizar",
    "autoriser",
    "accepter",
    "erlauben",
    "zulassen",
    "允许",
    "授权",
    "許可",
    "承認",
    "разрешить",
];

const HIGH_RISK_AID_TOKENS: &[(&str, ControlRisk)] = &[
    ("delete", ControlRisk::Destructive),
    ("remove", ControlRisk::Destructive),
    ("destroy", ControlRisk::Destructive),
    ("destructive", ControlRisk::Destructive),
    ("danger", ControlRisk::Destructive),
    ("discard", ControlRisk::Destructive),
    ("wipe", ControlRisk::Destructive),
    ("uninstall", ControlRisk::Destructive),
    ("purchase", ControlRisk::FinancialOrPurchase),
    ("checkout", ControlRisk::FinancialOrPurchase),
    ("payment", ControlRisk::FinancialOrPurchase),
    ("pay", ControlRisk::FinancialOrPurchase),
    ("buy", ControlRisk::FinancialOrPurchase),
    ("billing", ControlRisk::FinancialOrPurchase),
    ("order", ControlRisk::FinancialOrPurchase),
    ("send", ControlRisk::ExternalSendOrPublish),
    ("submit", ControlRisk::ExternalSendOrPublish),
    ("publish", ControlRisk::ExternalSendOrPublish),
    ("deploy", ControlRisk::ExternalSendOrPublish),
    ("authorize", ControlRisk::PrivilegeOrConsent),
    ("grant", ControlRisk::PrivilegeOrConsent),
    ("permission", ControlRisk::PrivilegeOrConsent),
    ("confirm", ControlRisk::PrivilegeOrConsent),
];

fn contains_term(haystack: &str, needle: &str) -> bool {
    if haystack.is_empty() || needle.is_empty() {
        return false;
    }
    // Non-ASCII scripts (CJK / Japanese) do not use whitespace word boundaries.
    if !needle.is_ascii() {
        return haystack.contains(needle);
    }
    if needle.contains(' ') {
        return haystack.contains(needle);
    }
    haystack
        .split(|c: char| !c.is_alphanumeric())
        .any(|tok| tok == needle)
}

fn classify_text_risk(raw: &str) -> ControlRisk {
    let text = normalized(raw);
    if text.is_empty() {
        return ControlRisk::Safe;
    }
    if FINANCIAL_PHRASES.iter().any(|p| contains_term(&text, p)) {
        return ControlRisk::FinancialOrPurchase;
    }
    if DESTRUCTIVE_PHRASES.iter().any(|p| contains_term(&text, p)) {
        return ControlRisk::Destructive;
    }
    if EXTERNAL_SEND_PHRASES.iter().any(|p| contains_term(&text, p)) {
        return ControlRisk::ExternalSendOrPublish;
    }
    if PRIVILEGE_PHRASES.iter().any(|p| contains_term(&text, p)) {
        return ControlRisk::PrivilegeOrConsent;
    }
    ControlRisk::Safe
}

fn is_blank_or_symbol_only(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return true;
    }
    !trimmed.chars().any(|c| c.is_alphanumeric())
}

pub fn classify_control_risk(ctrl: &Control) -> ControlRisk {
    // 1. Check semantic AutomationId & ClassName tokens first so renamed or misleading labels
    //    (e.g. visible name="Continue", aid="btn_confirm_purchase") are caught reliably.
    let semantic_tokens = format!(
        "{} {}",
        split_identifier_tokens(&ctrl.aid),
        split_identifier_tokens(&ctrl.cls)
    );
    for &(tok, risk) in HIGH_RISK_AID_TOKENS {
        if contains_term(&semantic_tokens, tok) {
            return risk;
        }
    }

    // 2. Blank or symbol-only ("", "...", "?", "×") controls without a clear label are ambiguous.
    if is_blank_or_symbol_only(&ctrl.name) {
        return ControlRisk::AmbiguousBlank;
    }

    // 3. Check English + localized visible label text (stripping optional VO badge prefix).
    let cleaned_name = strip_vo_prefix(&ctrl.name);
    classify_text_risk(cleaned_name)
}

fn strip_vo_prefix(raw: &str) -> &str {
    let trimmed = raw.trim();
    if let Some((head, rest)) = trimmed.split_once(char::is_whitespace) {
        if head
            .to_ascii_lowercase()
            .strip_prefix("vo")
            .is_some_and(|n| !n.is_empty() && n.parse::<u32>().is_ok())
        {
            return rest.trim();
        }
    }
    trimmed
}

pub fn is_dangerous_label(raw: &str) -> bool {
    classify_text_risk(strip_vo_prefix(raw)) != ControlRisk::Safe
}

pub fn is_vo_badge_target(raw: &str) -> bool {
    let key = normalized(raw);
    let head = key.split_whitespace().next().unwrap_or("");
    head.strip_prefix("vo")
        .is_some_and(|n| !n.is_empty() && n.parse::<u32>().is_ok())
}

fn control_matches_label(ctrl: &Control, normalized_key: &str) -> bool {
    if normalized_key.is_empty() || is_blank_or_symbol_only(&ctrl.name) {
        return false;
    }
    let name = normalized(&ctrl.name);
    name == normalized_key
        || name.split_once(' ').is_some_and(|(id, rest)| {
            id.strip_prefix("vo")
                .is_some_and(|n| !n.is_empty() && n.parse::<u32>().is_ok())
                && (id == normalized_key || rest == normalized_key)
        })
}

#[derive(Debug, PartialEq, Eq)]
pub enum ControlLookup<'a> {
    Unique(&'a Control),
    Ambiguous(usize),
    OutOfBounds,
    NotFound,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApprovalBinding {
    pub window: isize,
    pub window_title: String,
    pub action_name: String,
    pub control_name: String,
    pub control_kind: String,
    pub control_aid: String,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub effect: String,
}

impl ApprovalBinding {
    pub fn from_control(
        window: isize,
        window_title: impl Into<String>,
        action_name: impl Into<String>,
        ctrl: &Control,
        risk: ControlRisk,
    ) -> Self {
        Self {
            window,
            window_title: window_title.into(),
            action_name: action_name.into(),
            control_name: ctrl.name.clone(),
            control_kind: ctrl.kind.clone(),
            control_aid: ctrl.aid.clone(),
            x: ctrl.x,
            y: ctrl.y,
            w: ctrl.w,
            h: ctrl.h,
            effect: risk.effect_tag().to_string(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct PendingActionApproval {
    pub binding: ApprovalBinding,
    pub created_at: Instant,
}

impl PendingActionApproval {
    pub const TTL: Duration = Duration::from_secs(30);

    pub fn new(binding: ApprovalBinding) -> Self {
        Self {
            binding,
            created_at: Instant::now(),
        }
    }

    pub fn is_expired(&self) -> bool {
        self.created_at.elapsed() > Self::TTL
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SafetyVerdict {
    Allow {
        resolved_xy: Option<(i32, i32)>,
        matched_control: Option<Control>,
    },
    RequireApproval {
        reason: String,
        effect: String,
        binding: ApprovalBinding,
    },
    Deny {
        reason: String,
    },
}

const KNOWN_UI_ACTIONS: &[&str] = &[
    "click",
    "double_click",
    "right_click",
    "move_mouse",
    "drag",
    "scroll",
    "type_text",
    "hotkey",
    "run_shell",
];

fn goal_expresses_risk_intent(goal: &str, risk: ControlRisk) -> bool {
    let g = classify_text_risk(goal);
    g == risk
}

/// Multi-signal contextual action safety evaluator combining user intent, target semantics
/// (`name`, `AutomationId`, `ClassName`, control role), bounding-box proximity, and dialog state.
pub fn evaluate_action_safety(
    goal: &str,
    action_name: &str,
    target_label: Option<&str>,
    fallback_px_py: Option<(i32, i32)>,
    snapshot: &Snapshot,
    window_title: &str,
    bounds: ScreenRect,
) -> SafetyVerdict {
    if !KNOWN_UI_ACTIONS.contains(&action_name) {
        return SafetyVerdict::Deny {
            reason: format!("Unsupported action '{action_name}' blocked by safety policy."),
        };
    }

    if snapshot.warning {
        return SafetyVerdict::Deny {
            reason: "An active warning or confirmation dialog is open on screen. Please review it directly.".into(),
        };
    }

    if !matches!(action_name, "click" | "double_click" | "right_click") {
        if let Some((px, py)) = fallback_px_py {
            if matches!(action_name, "move_mouse" | "drag") && !bounds.contains(px, py) {
                return SafetyVerdict::Deny {
                    reason: "Target pointer coordinates fall outside virtual desktop bounds.".into(),
                };
            }
        }
        return SafetyVerdict::Allow {
            resolved_xy: fallback_px_py,
            matched_control: None,
        };
    }

    let raw_target = target_label.unwrap_or("").trim();
    if !raw_target.is_empty() && is_blank_or_symbol_only(raw_target) {
        return SafetyVerdict::Deny {
            reason: "Refusing to click an unlabeled or symbol-only target. Name the button explicitly.".into(),
        };
    }

    if !raw_target.is_empty() {
        match snapshot.lookup_control_in(raw_target, bounds) {
            ControlLookup::Ambiguous(count) => {
                return SafetyVerdict::Deny {
                    reason: format!(
                        "Found {count} controls matching '{raw_target}'. Ambiguous target blocked; specify which one."
                    ),
                };
            }
            ControlLookup::OutOfBounds => {
                return SafetyVerdict::Deny {
                    reason: format!(
                        "Control '{raw_target}' lies outside valid desktop monitor bounds."
                    ),
                };
            }
            ControlLookup::Unique(ctrl) => {
                let risk = classify_control_risk(ctrl);
                if risk == ControlRisk::AmbiguousBlank {
                    return SafetyVerdict::Deny {
                        reason: "Matched control has no accessible label. Blocked for safety.".into(),
                    };
                }
                if risk != ControlRisk::Safe {
                    let label_risk = classify_text_risk(strip_vo_prefix(&ctrl.name));
                    let misleading_note = if label_risk == ControlRisk::Safe {
                        " (control metadata indicates a high-impact action despite its harmless-looking label)"
                    } else if !goal_expresses_risk_intent(goal, risk) {
                        " (this exceeds your stated navigation/read intent)"
                    } else {
                        ""
                    };
                    let binding = ApprovalBinding::from_control(
                        snapshot.window,
                        window_title,
                        action_name,
                        ctrl,
                        risk,
                    );
                    return SafetyVerdict::RequireApproval {
                        reason: format!(
                            "Paused before '{}' — this may trigger {}{}. Say 'approve action' within 30 seconds to confirm, or 'deny action' to cancel.",
                            ctrl.name,
                            risk.human_consequence(),
                            misleading_note
                        ),
                        effect: risk.effect_tag().to_string(),
                        binding,
                    };
                }
                // Check if this control's click center literally overlaps another risky control's rectangle.
                if let Some((other, other_risk)) =
                    snapshot.risky_or_blank_control_at(ctrl.x, ctrl.y, 0, Some(ctrl))
                {
                    if other_risk == ControlRisk::AmbiguousBlank {
                        return SafetyVerdict::Deny {
                            reason: "Target overlaps an unlabeled control. Blocked for safety.".into(),
                        };
                    }
                    let binding = ApprovalBinding::from_control(
                        snapshot.window,
                        window_title,
                        action_name,
                        other,
                        other_risk,
                    );
                    return SafetyVerdict::RequireApproval {
                        reason: format!(
                            "Target '{}' overlaps high-impact control '{}' ({}). Say 'approve action' within 30 seconds or 'deny action'.",
                            ctrl.name,
                            other.name,
                            other_risk.human_consequence()
                        ),
                        effect: other_risk.effect_tag().to_string(),
                        binding,
                    };
                }
                return SafetyVerdict::Allow {
                    resolved_xy: Some((ctrl.x, ctrl.y)),
                    matched_control: Some(ctrl.clone()),
                };
            }
            ControlLookup::NotFound => {
                if is_vo_badge_target(raw_target) {
                    return SafetyVerdict::Deny {
                        reason: "VO badge not found in active browser tab. Refresh VO badges or name the button.".into(),
                    };
                }
                if classify_text_risk(raw_target) != ControlRisk::Safe {
                    return SafetyVerdict::Deny {
                        reason: format!(
                            "High-impact target '{raw_target}' could not be uniquely verified in accessibility controls. Please click it manually."
                        ),
                    };
                }
            }
        }
    }

    // Coordinate fallback path (when UIA didn't expose a matching named control):
    let Some((px, py)) = fallback_px_py else {
        return SafetyVerdict::Deny {
            reason: "Could not verify a matching accessible control or valid screen coordinates.".into(),
        };
    };
    if !bounds.contains(px, py) {
        return SafetyVerdict::Deny {
            reason: "Target coordinates fall outside active desktop monitor bounds.".into(),
        };
    }

    // Full bounding-box + 18px halo check against all risky and blank controls!
    if let Some((hit, risk)) = snapshot.risky_or_blank_control_at(px, py, 18, None) {
        if risk == ControlRisk::AmbiguousBlank {
            return SafetyVerdict::Deny {
                reason: "Coordinates land on or adjacent to an unlabeled control. Please name a labeled button or click manually.".into(),
            };
        }
        let binding = ApprovalBinding::from_control(
            snapshot.window,
            window_title,
            action_name,
            hit,
            risk,
        );
        return SafetyVerdict::RequireApproval {
            reason: format!(
                "Coordinates land near '{}' ({}). Say 'approve action' within 30 seconds to confirm, or 'deny action' to cancel.",
                if hit.name.is_empty() { "unnamed control" } else { &hit.name },
                risk.human_consequence()
            ),
            effect: risk.effect_tag().to_string(),
            binding,
        };
    }

    SafetyVerdict::Allow {
        resolved_xy: Some((px, py)),
        matched_control: None,
    }
}

/// Re-validates a previously bound user approval against a freshly captured UIA snapshot.
/// Fails closed if expired (>30s), warning appeared, active window changed, or target control moved/vanished/duplicated.
pub fn revalidate_approval(
    pending: &PendingActionApproval,
    fresh: &Snapshot,
    current_window_title: &str,
    bounds: ScreenRect,
) -> Result<(i32, i32), &'static str> {
    if pending.is_expired() {
        return Err("Approval expired after 30 seconds.");
    }
    if fresh.warning {
        return Err("A warning dialog appeared on screen.");
    }
    if fresh.window == 0 || fresh.window != pending.binding.window {
        return Err("Foreground window changed since approval was requested.");
    }
    if current_window_title != pending.binding.window_title {
        return Err("Window title changed since approval was requested.");
    }

    let wanted_name = normalized(&pending.binding.control_name);
    let matches: Vec<&Control> = fresh
        .controls
        .iter()
        .filter(|c| {
            normalized(&c.name) == wanted_name
                && c.kind == pending.binding.control_kind
                && c.aid == pending.binding.control_aid
        })
        .collect();
    if matches.len() != 1 {
        return Err("Approved target control is no longer uniquely present.");
    }
    let c = matches[0];
    if !bounds.contains(c.x, c.y) {
        return Err("Approved target moved outside valid monitor bounds.");
    }
    if (c.x - pending.binding.x).abs() > 16
        || (c.y - pending.binding.y).abs() > 16
        || (c.w - pending.binding.w).abs() > 24
        || (c.h - pending.binding.h).abs() > 24
    {
        return Err("Approved target moved or resized before execution.");
    }
    Ok((c.x, c.y))
}

/// Re-validates a normal pre-click matched UIA control right before cursor click execution
/// so moved windows, stale badges, duplicate names, or focus steals abort cleanly.
pub fn revalidate_fresh_target(
    expected_window: isize,
    expected: &Control,
    fresh: &Snapshot,
    bounds: ScreenRect,
) -> Result<(i32, i32), &'static str> {
    if fresh.warning {
        return Err("A warning dialog appeared before click execution.");
    }
    if expected_window != 0 && fresh.window != expected_window {
        return Err("Foreground window changed before click execution.");
    }
    let key = normalized(&expected.name);
    let matches: Vec<&Control> = fresh
        .controls
        .iter()
        .filter(|c| control_matches_label(c, &key) && c.kind == expected.kind)
        .collect();
    if matches.len() != 1 {
        return Err("Target control disappeared or became ambiguous before click.");
    }
    let c = matches[0];
    if !bounds.contains(c.x, c.y) {
        return Err("Target control moved outside valid desktop bounds.");
    }
    if (c.x - expected.x).abs() > 20 || (c.y - expected.y).abs() > 20 {
        return Err("Target control moved while preparing click.");
    }
    if classify_control_risk(c) != ControlRisk::Safe {
        return Err("Target control changed into a high-risk state before click.");
    }
    Ok((c.x, c.y))
}

impl Snapshot {
    pub fn lookup_control_in<'a>(&'a self, label: &str, bounds: ScreenRect) -> ControlLookup<'a> {
        let key = normalized(label);
        if key.is_empty() || self.warning {
            return ControlLookup::NotFound;
        }
        let matches: Vec<&'a Control> = self
            .controls
            .iter()
            .filter(|c| control_matches_label(c, &key))
            .collect();
        match matches.len() {
            0 => ControlLookup::NotFound,
            1 => {
                let c = matches[0];
                if bounds.contains(c.x, c.y) {
                    ControlLookup::Unique(c)
                } else {
                    ControlLookup::OutOfBounds
                }
            }
            n => ControlLookup::Ambiguous(n),
        }
    }

    pub fn resolve_in(&self, label: &str, bounds: ScreenRect) -> Option<(f32, f32)> {
        match self.lookup_control_in(label, bounds) {
            ControlLookup::Unique(c) if classify_control_risk(c) == ControlRisk::Safe => {
                Some(bounds.to_normalized(c.x, c.y))
            }
            _ => None,
        }
    }

    pub fn resolve(&self, label: &str) -> Option<(f32, f32)> {
        self.resolve_in(label, virtual_screen_rect())
    }

    pub fn risky_or_blank_control_at<'a>(
        &'a self,
        px: i32,
        py: i32,
        margin: i32,
        skip: Option<&Control>,
    ) -> Option<(&'a Control, ControlRisk)> {
        for c in &self.controls {
            if skip.is_some_and(|s| std::ptr::eq(s, c)) {
                continue;
            }
            let risk = classify_control_risk(c);
            if risk != ControlRisk::Safe && c.contains_with_margin(px, py, margin) {
                return Some((c, risk));
            }
        }
        None
    }

    /// Formats up to 36 visible labeled UIA controls (`name` + normalized center) across the virtual desktop.
    pub fn format_for_prompt(&self) -> String {
        if self.controls.is_empty() {
            return String::new();
        }
        let bounds = virtual_screen_rect();
        let mut items = Vec::new();
        for c in self.controls.iter().filter(|c| !is_blank_or_symbol_only(&c.name)).take(36) {
            if !bounds.contains(c.x, c.y) {
                continue;
            }
            let (nx, ny) = bounds.to_normalized(c.x, c.y);
            let short_kind = c.kind.rsplit('.').next().unwrap_or(&c.kind);
            items.push(format!("{short_kind} \"{}\" @({nx:.3},{ny:.3})", c.name));
        }
        if items.is_empty() {
            String::new()
        } else {
            format!(
                "Accessible foreground UI controls (use exact name or VO badge in \"target\" when clicking one of these):\n{}",
                items.join("\n")
            )
        }
    }

    pub fn changed(&self, other: &Self) -> bool {
        self.window != other.window || self.controls != other.controls
    }
}

// ============================================================================
// Persistent Warm UIA Worker (bounded request/response, stale-ID filtering,
// 1,200 ms timeout, automatic crash/hang restart, zero UI-text logging)
// ============================================================================

const UIA_WORKER_TIMEOUT: Duration = Duration::from_millis(1200);
static NEXT_UIA_REQ_ID: AtomicU64 = AtomicU64::new(1);

struct WarmUiaProcess {
    child: Child,
    stdin: ChildStdin,
    lines_rx: mpsc::Receiver<String>,
}

impl WarmUiaProcess {
    fn spawn_powershell() -> Option<Self> {
        Self::spawn_custom("powershell.exe", &[
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            include_str!("uia_worker.ps1"),
        ])
    }

    fn spawn_custom(program: &str, args: &[&str]) -> Option<Self> {
        let mut cmd = Command::new(program);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        cmd.args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut child = cmd.spawn().ok()?;
        let stdin = child.stdin.take()?;
        let stdout = child.stdout.take()?;
        let (tx, rx) = mpsc::channel::<String>();
        std::thread::spawn(move || {
            let reader = BufReader::new(stdout);
            for line in reader.lines() {
                match line {
                    Ok(l) => {
                        if tx.send(l).is_err() {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
        });
        Some(Self {
            child,
            stdin,
            lines_rx: rx,
        })
    }

    fn kill_now(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for WarmUiaProcess {
    fn drop(&mut self) {
        self.kill_now();
    }
}

fn parse_worker_response_line(expected_req_id: u64, line: &str) -> WorkerLineOutcome {
    let Some((id_str, payload)) = line.trim().split_once('\t') else {
        return WorkerLineOutcome::Malformed;
    };
    let Ok(got_id) = id_str.parse::<u64>() else {
        return WorkerLineOutcome::Malformed;
    };
    if got_id < expected_req_id {
        return WorkerLineOutcome::Stale;
    }
    if got_id > expected_req_id || payload == "ERROR" {
        return WorkerLineOutcome::WorkerError;
    }
    match serde_json::from_str::<Snapshot>(payload) {
        Ok(snap) => WorkerLineOutcome::Matched(snap),
        Err(_) => WorkerLineOutcome::Malformed,
    }
}

enum WorkerLineOutcome {
    Stale,
    Matched(Snapshot),
    WorkerError,
    Malformed,
}

fn query_worker_with_timeout(
    slot: &mut Option<WarmUiaProcess>,
    hwnd: isize,
    timeout: Duration,
    spawner: impl FnOnce() -> Option<WarmUiaProcess>,
) -> Option<Snapshot> {
    if slot.is_none() {
        *slot = spawner();
    }
    let req_id = NEXT_UIA_REQ_ID.fetch_add(1, Ordering::Relaxed);
    let proc = slot.as_mut()?;
    if writeln!(proc.stdin, "{req_id}\t{hwnd}").is_err() || proc.stdin.flush().is_err() {
        proc.kill_now();
        *slot = None;
        return None;
    }
    let deadline = Instant::now() + timeout;
    loop {
        let now = Instant::now();
        if now >= deadline {
            proc.kill_now();
            *slot = None;
            return None;
        }
        match proc.lines_rx.recv_timeout(deadline - now) {
            Ok(line) => match parse_worker_response_line(req_id, &line) {
                WorkerLineOutcome::Stale => continue,
                WorkerLineOutcome::Matched(mut snap) => {
                    snap.window = hwnd;
                    return Some(snap);
                }
                WorkerLineOutcome::WorkerError => return None,
                WorkerLineOutcome::Malformed => {
                    proc.kill_now();
                    *slot = None;
                    return None;
                }
            },
            Err(_) => {
                proc.kill_now();
                *slot = None;
                return None;
            }
        }
    }
}

static WARM_UIA_WORKER: OnceLock<Mutex<Option<WarmUiaProcess>>> = OnceLock::new();

fn inspect_blocking(id: isize) -> Option<Snapshot> {
    let lock = WARM_UIA_WORKER.get_or_init(|| Mutex::new(None));
    let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
    let was_already_warm = guard.is_some();
    if let Some(snap) =
        query_worker_with_timeout(&mut guard, id, UIA_WORKER_TIMEOUT, WarmUiaProcess::spawn_powershell)
    {
        return Some(snap);
    }
    // If a warm worker crashed mid-call (was_already_warm && guard is now None), retry once on a fresh worker.
    if was_already_warm && guard.is_none() {
        return query_worker_with_timeout(
            &mut guard,
            id,
            Duration::from_millis(2500),
            WarmUiaProcess::spawn_powershell,
        );
    }
    None
}

pub async fn inspect() -> Option<Snapshot> {
    let id = foreground_id();
    if id == 0 {
        return None;
    }
    let first_try = tokio::task::spawn_blocking(move || inspect_blocking(id))
        .await
        .ok()
        .flatten();
    if let Some(state) = first_try {
        if foreground_id() == id {
            return Some(state);
        }
        return None;
    }
    // Cold-start fallback (e.g. very first CLR boot > 1.2s on loaded CPU): run bounded one-shot inspect.ps1.
    if foreground_id() != id {
        return None;
    }
    let mut cmd = tokio::process::Command::new("powershell.exe");
    #[cfg(windows)]
    cmd.creation_flags(0x08000000);
    cmd.kill_on_drop(true)
        .env("VOICE_WINDOW", id.to_string())
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            include_str!("inspect.ps1"),
        ]);
    let out = tokio::time::timeout(Duration::from_millis(3500), cmd.output())
        .await
        .ok()?
        .ok()?;
    if !out.status.success() || foreground_id() != id {
        return None;
    }
    let mut state: Snapshot = serde_json::from_slice(&out.stdout).ok()?;
    state.window = id;
    Some(state)
}

// No automatic replay. Persist the intent and action type, never screenshots or typed payloads.
#[derive(Serialize, Deserialize)]
struct Checkpoint {
    goal: String,
    step: usize,
    action: String,
    status: String,
}

fn path() -> PathBuf {
    voice_os_core::AppConfig::default_data_dir().join("pending-task.json")
}

pub fn save(goal: &str, step: usize, action: &str, status: &str) -> anyhow::Result<()> {
    let dest = path();
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let record = Checkpoint {
        goal: goal.into(),
        step,
        action: action.into(),
        status: status.into(),
    };
    let tmp = dest.with_extension("tmp");
    std::fs::write(&tmp, serde_json::to_vec(&record)?)?;
    std::fs::rename(tmp, dest)?;
    Ok(())
}

pub fn recovery() -> Option<String> {
    let task: Checkpoint = serde_json::from_slice(&std::fs::read(path()).ok()?).ok()?;
    if task.status == "finished" {
        return None;
    }
    Some(format!(
        "Inspect the current screen. Previous goal: {}. Last step {} ({}) status: {}. Explain what remains and ask before continuing. Do not perform any actions.",
        task.goal, task.step, task.action, task.status
    ))
}

pub fn finish() {
    let _ = save("", 0, "", "finished");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_bounds() -> ScreenRect {
        ScreenRect {
            x: -1920,
            y: 0,
            width: 5760,
            height: 2160,
        }
    }

    fn ctrl(name: &str, aid: &str, cls: &str, x: i32, y: i32, w: i32, h: i32) -> Control {
        Control {
            name: name.into(),
            kind: "ControlType.Button".into(),
            aid: aid.into(),
            cls: cls.into(),
            x,
            y,
            w,
            h,
            focus: false,
        }
    }

    #[test]
    fn control_lookup_and_multi_monitor_negative_origins() {
        let mut view: Snapshot = serde_json::from_str(
            r#"{"warning":false,"controls":[{"name":"VO12 Next page","kind":"Button","x":50,"y":40,"focus":false}]}"#,
        )
        .unwrap();
        assert!(view.resolve("VO12").is_some());
        assert_eq!(view.resolve("Next page"), view.resolve("vo12"));
        assert!(view.resolve("Next").is_none());

        // Secondary left monitor (negative X) & right 4K monitor coordinates resolve cleanly:
        view.controls
            .push(ctrl("Left Monitor Tab", "tab_left", "Button", -960, 540, 120, 36));
        view.controls
            .push(ctrl("Right Monitor Open", "btn_open", "Button", 3200, 1200, 140, 40));
        let b = test_bounds();
        assert!(view.resolve_in("Left Monitor Tab", b).is_some());
        assert!(view.resolve_in("Right Monitor Open", b).is_some());

        // Duplicate names fail closed:
        view.controls.push(Control {
            name: "Next page".into(),
            kind: "Button".into(),
            aid: String::new(),
            cls: String::new(),
            x: 20,
            y: 20,
            w: 48,
            h: 28,
            focus: true,
        });
        assert!(view.resolve_in("Next page", b).is_none());
        assert!(is_vo_badge_target("VO12"));
        assert!(is_vo_badge_target("vo7 Submit"));
        assert!(!is_vo_badge_target("Volume up"));
        assert!(is_dangerous_label("Delete permanently"));
        assert!(!is_dangerous_label("Next page"));
        view.warning = true;
        assert!(view.resolve_in("VO12", b).is_none());
    }

    #[test]
    fn contextual_safety_covers_blank_renamed_localized_misleading_adjacent_and_unknown() {
        let bounds = test_bounds();
        let snap = Snapshot {
            warning: false,
            window: 42,
            controls: vec![
                // Harmless button
                ctrl("Preview Draft", "btn_preview", "Button", 200, 200, 110, 36),
                // Blank unlabeled icon button right next to y=200
                ctrl("", "", "IconButton", 360, 200, 44, 44),
                // Misleading harmless label ("Continue") whose AutomationId reveals purchase!
                ctrl("Continue", "btnConfirmPurchase", "PrimaryButton", 600, 200, 140, 44),
                // Localized destructive & send labels (Spanish, French, German, Chinese, Japanese)
                ctrl("Eliminar cuenta", "acc_action", "Button", 600, 320, 160, 40),
                ctrl("Supprimer", "item_act", "Button", 820, 320, 120, 40),
                ctrl("Löschen", "item_de", "Button", 980, 320, 120, 40),
                ctrl("支付", "cn_act", "Button", 600, 420, 120, 40),
                ctrl("送信", "jp_act", "Button", 780, 420, 120, 40),
                // Wide 360x70 destructive button (old fixed 48x28 check missed x=750!)
                ctrl("Delete Repository", "repo_del", "Button", 600, 560, 360, 70),
            ],
        };

        // 1. Harmless button works without approval:
        assert!(matches!(
            evaluate_action_safety("preview draft", "click", Some("Preview Draft"), None, &snap, "Editor", bounds),
            SafetyVerdict::Allow { resolved_xy: Some((200, 200)), .. }
        ));

        // 2. Unknown action is denied:
        assert!(matches!(
            evaluate_action_safety("do magic", "teleport_mouse", Some("Preview Draft"), None, &snap, "Editor", bounds),
            SafetyVerdict::Deny { .. }
        ));

        // 3. Blank / symbol-only target or pixel click overlapping blank button is denied:
        assert!(matches!(
            evaluate_action_safety("click icon", "click", Some("..."), None, &snap, "Editor", bounds),
            SafetyVerdict::Deny { .. }
        ));
        assert!(matches!(
            evaluate_action_safety("click icon", "click", None, Some((372, 205)), &snap, "Editor", bounds),
            SafetyVerdict::Deny { .. }
        ));

        // 4. Misleading label ("Continue" with aid="btnConfirmPurchase") requires approval:
        match evaluate_action_safety("go to next step", "click", Some("Continue"), None, &snap, "Checkout", bounds) {
            SafetyVerdict::RequireApproval { effect, reason, binding } => {
                assert_eq!(effect, "financial_or_purchase");
                assert!(reason.contains("Continue"));
                assert_eq!(binding.control_aid, "btnConfirmPurchase");
            }
            other => panic!("Expected RequireApproval for misleading Continue button, got {other:?}"),
        }

        // 5. Localized labels all require approval:
        for (lbl, expected_effect) in [
            ("Eliminar cuenta", "destructive_delete_or_discard"),
            ("Supprimer", "destructive_delete_or_discard"),
            ("Löschen", "destructive_delete_or_discard"),
            ("支付", "financial_or_purchase"),
            ("送信", "external_send_or_publish"),
        ] {
            match evaluate_action_safety("click button", "click", Some(lbl), None, &snap, "App", bounds) {
                SafetyVerdict::RequireApproval { effect, .. } => assert_eq!(effect, expected_effect, "for {lbl}"),
                other => panic!("Expected RequireApproval for localized '{lbl}', got {other:?}"),
            }
        }

        // 6. Wide 360x70 control edge + 18px halo (x = 600 + 180 + 12 = 792, 192px away from center!) is caught:
        assert!(matches!(
            evaluate_action_safety("click near bottom", "click", None, Some((792, 560)), &snap, "Repo", bounds),
            SafetyVerdict::RequireApproval { .. }
        ));
    }

    #[test]
    fn approval_revalidation_rejects_changed_window_moved_control_and_duplicates() {
        let bounds = test_bounds();
        let risky = ctrl("Delete Draft", "btn_del_draft", "Button", 400, 300, 120, 38);
        let snap = Snapshot {
            warning: false,
            window: 1001,
            controls: vec![risky.clone()],
        };
        let SafetyVerdict::RequireApproval { binding, .. } = evaluate_action_safety(
            "delete draft",
            "click",
            Some("Delete Draft"),
            None,
            &snap,
            "Mail - Draft",
            bounds,
        ) else {
            panic!("Expected approval requirement");
        };
        let pending = PendingActionApproval::new(binding);

        // Unchanged context passes and returns fresh (400, 300):
        assert_eq!(
            revalidate_approval(&pending, &snap, "Mail - Draft", bounds),
            Ok((400, 300))
        );

        // Changed foreground HWND fails:
        let mut wrong_hwnd = snap.clone();
        wrong_hwnd.window = 2002;
        assert!(revalidate_approval(&pending, &wrong_hwnd, "Mail - Draft", bounds).is_err());

        // Changed window title fails:
        assert!(revalidate_approval(&pending, &snap, "Bank Transfer", bounds).is_err());

        // Moved target (>16px shift) fails:
        let moved_snap = Snapshot {
            warning: false,
            window: 1001,
            controls: vec![ctrl("Delete Draft", "btn_del_draft", "Button", 480, 300, 120, 38)],
        };
        assert!(revalidate_approval(&pending, &moved_snap, "Mail - Draft", bounds).is_err());

        // Duplicate target fails:
        let dup_snap = Snapshot {
            warning: false,
            window: 1001,
            controls: vec![risky.clone(), risky],
        };
        assert!(revalidate_approval(&pending, &dup_snap, "Mail - Draft", bounds).is_err());
    }

    #[test]
    fn uia_worker_filters_stale_responses_and_recovers_from_hang_or_crash() {
        // 1. Stale response ID is ignored until matching req_id arrives:
        assert!(matches!(
            parse_worker_response_line(10, "9\t{\"warning\":false,\"controls\":[]}"),
            WorkerLineOutcome::Stale
        ));
        assert!(matches!(
            parse_worker_response_line(10, "10\t{\"warning\":false,\"controls\":[]}"),
            WorkerLineOutcome::Matched(_)
        ));

        // 2. Simulated hanging worker via node.exe gets killed on timeout and slot resets to None:
        let mut slot = WarmUiaProcess::spawn_custom(
            "node.exe",
            &["-e", "setInterval(() => {}, 10000);"],
        );
        if slot.is_some() {
            let res = query_worker_with_timeout(
                &mut slot,
                123,
                Duration::from_millis(120),
                || None,
            );
            assert!(res.is_none(), "Hanging worker must time out cleanly");
            assert!(slot.is_none(), "Timed-out worker must be killed and evicted");

            // 3. Subsequent request spawns a fresh healthy worker (simulated with stale line + valid line):
            let script = "const rl=require('readline').createInterface({input:process.stdin});\
                          rl.on('line',l=>{const id=Number(l.split('\\t')[0]);\
                          if(id>1){process.stdout.write((id-1)+'\\t{\"warning\":false,\"controls\":[]}\\n');}\
                          process.stdout.write(id+'\\t{\"warning\":false,\"controls\":[{\"name\":\"OK\",\"kind\":\"Button\",\"x\":12,\"y\":34,\"focus\":false}]}\\n');});";
            let recovered = query_worker_with_timeout(
                &mut slot,
                555,
                Duration::from_millis(800),
                || WarmUiaProcess::spawn_custom("node.exe", &["-e", script]),
            );
            let snap = recovered.expect("Fresh worker should recover and filter stale ID");
            assert_eq!(snap.window, 555);
            assert_eq!(snap.controls.len(), 1);
            assert_eq!(snap.controls[0].name, "OK");
        }
    }
}

pub async fn guide(
    shared: std::sync::Arc<std::sync::Mutex<crate::state::SharedApp>>,
    backend: voice_os_voice::GeminiLiveBackend,
    mic: tokio::sync::mpsc::Receiver<voice_os_voice::MicAudioChunk>,
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
) {
    use std::sync::atomic::Ordering;
    use voice_os_voice::VoiceEvent;
    let (tx, rx) = tokio::sync::watch::channel(None);
    let (events, mut replies) = tokio::sync::mpsc::channel(8);
    let mut frames = tokio::time::interval(Duration::from_secs(1));
    let session = backend.guide(mic, rx, events);
    tokio::pin!(session);
    let mut watchdog = tokio::time::interval(Duration::from_millis(80));
    loop {
        tokio::select! {
            biased;
            _ = watchdog.tick() => {
                let app = shared.lock().unwrap();
                if stop.load(Ordering::Acquire) || !app.guide_stream || !app.config.routing.screen_vision_enabled { break; }
            }
            _ = &mut session => break,
            event = replies.recv() => match event {
                Some(VoiceEvent::AssistantMonologue(text)) => {
                    if stop.load(Ordering::Acquire) { break; }
                    let mut app = shared.lock().unwrap();
                    app.status_banner = text.clone();
                    app.set_overlay_reply(text.clone(), 18);
                    app.bump_rev();
                    voice_os_voice::speak_text_nonblocking(text, stop.clone(), Default::default());
                }
                Some(VoiceEvent::Ready) => {
                    let mut app = shared.lock().unwrap();
                    app.status_banner = "Gemini Live · sharing mic and primary screen · guidance only".into();
                    app.bump_rev();
                }
                None => break,
                _ => {}
            },
            _ = frames.tick() => {
                let redacted = shared.lock().unwrap().config.privacy.redacted_windows.clone();
                let Ok(frame) = voice_os_controllers::capture_screen_redacted_jpeg_base64(redacted).await else { break };
                if stop.load(Ordering::Acquire) || !shared.lock().unwrap().config.routing.screen_vision_enabled { break; }
                tx.send_replace(Some(frame));
            }
        }
    }
    stop.store(true, Ordering::Release);
    let mut app = shared.lock().unwrap();
    if std::sync::Arc::ptr_eq(&stop, &app.mic_stop) {
        app.guide_stream = false;
        app.mic_active = false;
        app.status_banner =
            "Live sharing ended. Check Gemini Live key and audio model if unexpected.".into();
        app.bump_rev();
    }
}
