use crate::state::{DropdownTarget, LogLevel, Page, SharedApp, WindowState};
use rune::tok::{motion, type_};
use rune::{
    Color, Curve, Cx, Easing, El, Icon, ScrollSpec, TextEdit, TextStyle, col, el, icon, row, text,
    text_input,
};
use voice_os_core::{ExecutionMode, InstallProfile, ModelRole, VoiceMode};
use voice_os_providers::KeyHealth;

const fn rgb(hex: u32) -> Color {
    Color {
        r: ((hex >> 16) & 0xFF) as f32 / 255.0,
        g: ((hex >> 8) & 0xFF) as f32 / 255.0,
        b: (hex & 0xFF) as f32 / 255.0,
        a: 1.0,
    }
}

const CANVAS: Color = rgb(0x0A0B0D);
const SIDEBAR_BG: Color = rgb(0x0E1013);
const SURFACE: Color = rgb(0x14171B);
const TRACK_BG: Color = rgb(0x0C0E11);
const ELEVATED: Color = rgb(0x1C2026);
const HOVER_BG: Color = rgb(0x242932);
const BORDER_SUBTLE: Color = rgb(0x20242C);
const BORDER_STRONG: Color = rgb(0x343A46);

const INK_PRIMARY: Color = rgb(0xF2EFE9);
const INK_SECONDARY: Color = rgb(0x9CA1AB);
const INK_MUTED: Color = rgb(0x636975);

const AMBER: Color = rgb(0xE0A82E);
const COPPER: Color = rgb(0xC4633E);
const BONE_IVORY: Color = rgb(0xF2EFE9);
const EMERALD: Color = rgb(0x34D399);
const CRIMSON: Color = rgb(0xEF4444);

/// Multi-colour Acoustic Beak-Cursor SVG frames (zero runtime allocation, GPU-compiled via `rune-svg`).
const RAVEN_MARK_OPEN: Icon = Icon::svg(
    "raven-mark-open",
    r##"<svg viewBox="110 130 310 250">
      <path d="M 273 240 Q 282 260 279 286 C 293 255 306 230 326 216 C 305 221 288 229 273 240 Z" fill="#C4633E"/>
      <path d="M 144 240 L 254 181 C 278 168 304 169 322 184 C 346 188 363 198 374 212 C 355 211 338 212 323 217 C 304 222 288 230 274 240 Q 282 260 279 285 L 248 346 L 224 291 L 180 336 L 152 308 L 197 263 Z" fill="#F2EFE9"/>
      <ellipse cx="318" cy="193" rx="6.5" ry="4.5" fill="#17191C"/>
      <circle cx="319.5" cy="192.8" r="2.6" fill="#E0A82E"/>
      <circle cx="320.5" cy="191.8" r="1.0" fill="#F2EFE9"/>
      <path d="M 275 201 Q 290 190 305 198 Q 292 209 275 201 Z" fill="#17191C"/>
      <circle cx="291" cy="199.5" r="4.8" fill="#C4633E"/>
      <circle cx="291.5" cy="199.5" r="2.4" fill="#E0A82E"/>
      <circle cx="293.2" cy="197.8" r="1.4" fill="#F2EFE9"/>
    </svg>"##,
);

const RAVEN_MARK_BLINK: Icon = Icon::svg(
    "raven-mark-blink",
    r##"<svg viewBox="110 130 310 250">
      <path d="M 273 240 Q 282 260 279 286 C 293 255 306 230 326 216 C 305 221 288 229 273 240 Z" fill="#C4633E"/>
      <path d="M 144 240 L 254 181 C 278 168 304 169 322 184 C 346 188 363 198 374 212 C 355 211 338 212 323 217 C 304 222 288 230 274 240 Q 282 260 279 285 L 248 346 L 224 291 L 180 336 L 152 308 L 197 263 Z" fill="#F2EFE9"/>
      <line x1="312" y1="193" x2="324" y2="192" stroke="#17191C" stroke-width="3.2" stroke-linecap="round"/>
      <line x1="277" y1="201" x2="304" y2="198" stroke="#17191C" stroke-width="3.8" stroke-linecap="round"/>
    </svg>"##,
);

const RAVEN_MARK_SCAN: Icon = Icon::svg(
    "raven-mark-scan",
    r##"<svg viewBox="110 130 310 250">
      <path d="M 273 240 Q 282 260 279 286 C 293 255 306 230 326 216 C 305 221 288 229 273 240 Z" fill="#E0A82E"/>
      <path d="M 144 240 L 254 181 C 278 168 304 169 322 184 C 346 188 363 198 374 212 C 355 211 338 212 323 217 C 304 222 288 230 274 240 Q 282 260 279 285 L 248 346 L 224 291 L 180 336 L 152 308 L 197 263 Z" fill="#F2EFE9"/>
      <ellipse cx="318" cy="193" rx="6.5" ry="4.5" fill="#17191C"/>
      <circle cx="322.0" cy="192.2" r="2.6" fill="#E0A82E"/>
      <path d="M 275 201 Q 290 190 305 198 Q 292 209 275 201 Z" fill="#17191C"/>
      <circle cx="295.5" cy="198.2" r="4.8" fill="#C4633E"/>
      <circle cx="296.2" cy="198.2" r="2.5" fill="#E0A82E"/>
      <circle cx="297.6" cy="196.8" r="1.4" fill="#F2EFE9"/>
    </svg>"##,
);

const RAVEN_MARK_WAVE: Icon = Icon::svg(
    "raven-mark-wave",
    r##"<svg viewBox="110 130 310 250">
      <path d="M 386 188 A 34 34 0 0 1 392 232" fill="none" stroke="#C4633E" stroke-width="8" stroke-linecap="round"/>
      <path d="M 403 176 A 54 54 0 0 1 411 246" fill="none" stroke="#E0A82E" stroke-width="6" stroke-linecap="round"/>
      <path d="M 273 240 Q 282 260 279 286 C 293 255 306 230 326 216 C 305 221 288 229 273 240 Z" fill="#E0A82E"/>
      <path d="M 144 240 L 254 181 C 278 168 304 169 322 184 C 346 188 363 198 374 212 C 355 211 338 212 323 217 C 304 222 288 230 274 240 Q 282 260 279 285 L 248 346 L 224 291 L 180 336 L 152 308 L 197 263 Z" fill="#F2EFE9"/>
      <ellipse cx="318" cy="193" rx="6.5" ry="4.5" fill="#17191C"/>
      <circle cx="319.5" cy="192.8" r="2.6" fill="#E0A82E"/>
      <path d="M 275 201 Q 290 190 305 198 Q 292 209 275 201 Z" fill="#17191C"/>
      <circle cx="291.5" cy="199.5" r="4.8" fill="#E0A82E"/>
      <circle cx="293.2" cy="197.8" r="1.5" fill="#F2EFE9"/>
    </svg>"##,
);

fn active_raven_icon(app: &SharedApp) -> &'static Icon {
    if app.speech_active {
        &RAVEN_MARK_WAVE
    } else if app.mic_active {
        // Periodic subtle natural blink every ~4.6 seconds while actively watching
        let phase = (app.startup_elapsed_secs() * 10.0) as u32 % 46;
        if phase == 21 || phase == 35 {
            &RAVEN_MARK_BLINK
        } else {
            &RAVEN_MARK_OPEN
        }
    } else {
        &RAVEN_MARK_OPEN
    }
}

/// Zero-Lag Hardware-Accelerated Kinetic Startup Intro (`4 discrete commits`, 100% GPU VSync tweens):
/// - Stage 0 (`0ms`): Initial off-axis pose (`offset(-68, 56)`), zero offscreen FBO blur/rotate/clip layers.
/// - Stage 1 (`36ms`): Diagonal 45° Beak-Cursor glide-in + Cinetic staircase-settle born-tint `R.A.V.E.N` letters + expanding copper bar.
/// - Stage 2 (`456ms`): Optic eyes fire acoustic wave pulse + readiness telemetry chips glide in.
/// - Stage 3 (`1116ms`): Smooth 0.24s GPU crossfade into the live Control Deck (`Stage 4` unmounts completely).
fn render_kinetic_startup_overlay(app: &SharedApp) -> Option<El> {
    if !app.is_startup_intro_active() {
        return None;
    }
    let stage = app.startup_stage;
    let landed = stage >= 1;
    let awake = stage >= 2;
    let exiting = stage >= 3;

    let mark_icon: &'static Icon = match stage {
        0 => &RAVEN_MARK_BLINK,
        1 => &RAVEN_MARK_SCAN,
        2 => &RAVEN_MARK_WAVE,
        _ => &RAVEN_MARK_OPEN,
    };

    let fly_x = if landed { 0.0 } else { -72.0 };
    let fly_y = if landed { 0.0 } else { 64.0 };
    let ring_size = if awake { 172.0 } else if landed { 144.0 } else { 116.0 };
    let ring_border_c = if awake {
        COPPER.alpha(0.0)
    } else if landed {
        AMBER.alpha(0.42)
    } else {
        COPPER.alpha(0.0)
    };

    let hero_tile = el()
        .key("startup-hero-stage")
        .size(176.0, 176.0)
        .center()
        .child(
            el().key("startup-shock-ring")
                .size(ring_size, ring_size)
                .pin(
                    Some((176.0 - ring_size) * 0.5),
                    Some((176.0 - ring_size) * 0.5),
                    None,
                    None,
                )
                .radius(42.0)
                .continuous_corners()
                .border(1.5, ring_border_c)
                .frame_motion(Curve::tween(0.46, Easing::EASE_OUT))
                .motion(motion::SNAPPY),
        )
        .child(
            el().key("startup-raven-tile")
                .size(122.0, 122.0)
                .radius(28.0)
                .continuous_corners()
                .fill(rgb(0x17191C))
                .border(
                    1.5,
                    if awake {
                        COPPER.alpha(0.85)
                    } else {
                        BORDER_STRONG
                    },
                )
                .center()
                .offset(fly_x, fly_y)
                .offset_motion(Curve::tween(0.42, Easing::EASE_OUT))
                .motion(motion::SNAPPY)
                .child(icon(mark_icon, 92.0)),
        );

    // Cinetic Staircase Settle + Born-Tint Letters (zero `.clip_soft` or `.rotate` FBO layers!)
    let glyphs: [(&str, bool, f32, f32); 9] = [
        ("R", false, 16.0, 0.28),
        (".", true, 20.0, 0.31),
        ("A", false, 24.0, 0.34),
        (".", true, 28.0, 0.37),
        ("V", false, 32.0, 0.40),
        (".", true, 36.0, 0.43),
        ("E", false, 40.0, 0.46),
        (".", true, 44.0, 0.49),
        ("N", false, 48.0, 0.52),
    ];
    let mut title_row = row().center_y().gap(3.5);
    for (i, (ch, is_dot, start_dy, dur_s)) in glyphs.iter().enumerate() {
        let dy = if landed { 0.0 } else { *start_dy };
        let color = if *is_dot {
            COPPER
        } else if awake {
            BONE_IVORY
        } else {
            AMBER
        };
        title_row = title_row.child(
            el().key(format!("startup-glyph-{i}"))
                .offset(0.0, dy)
                .offset_motion(Curve::tween(*dur_s, Easing::EASE_OUT))
                .motion(motion::SNAPPY)
                .child(text(*ch).font(TextStyle::new(34.0, 700.0)).color(color)),
        );
    }

    let bar_w = if landed { 340.0 } else { 4.0 };
    let sub_dy = if awake { 0.0 } else { 10.0 };
    let sub_color = if awake { INK_SECONDARY } else { Color::TRANSPARENT };

    let badges = [
        ("WHISPER AVX2 · WARM", EMERALD),
        ("NOCA FIREWALL · ARMED", AMBER),
        ("WDA SHIELD · ACTIVE", COPPER),
    ];
    let mut badge_row = row().center_y().gap(8.0);
    for (i, (lbl, dot_c)) in badges.iter().enumerate() {
        badge_row = badge_row.child(
            row()
                .key(format!("startup-chip-{i}"))
                .center_y()
                .gap(6.0)
                .px(10.0)
                .py(5.0)
                .radius(7.0)
                .continuous_corners()
                .fill(if awake { SURFACE } else { Color::TRANSPARENT })
                .border(1.0, if awake { BORDER_STRONG } else { Color::TRANSPARENT })
                .offset(0.0, if awake { 0.0 } else { 12.0 + (i as f32) * 4.0 })
                .offset_motion(Curve::tween(0.28 + (i as f32) * 0.05, Easing::EASE_OUT))
                .motion(motion::SNAPPY)
                .child(
                    el().size(6.0, 6.0)
                        .radius(3.0)
                        .fill(if awake { *dot_c } else { Color::TRANSPARENT }),
                )
                .child(
                    text(*lbl)
                        .font(type_::LABEL)
                        .color(if awake { INK_PRIMARY } else { Color::TRANSPARENT }),
                ),
        );
    }

    let center_lockup = col()
        .center()
        .gap(13.0)
        .child(hero_tile)
        .child(title_row)
        .child(
            el().size(340.0, 2.0)
                .radius(1.0)
                .fill(BORDER_SUBTLE)
                .child(
                    el().key("startup-calib-bar")
                        .size(bar_w, 2.0)
                        .radius(1.0)
                        .fill(COPPER)
                        .frame_motion(Curve::tween(0.46, Easing::EASE_OUT)),
                ),
        )
        .child(
            el().key("startup-subtitle")
                .offset(0.0, sub_dy)
                .offset_motion(Curve::tween(0.30, Easing::EASE_OUT))
                .motion(motion::SNAPPY)
                .child(
                    text("RUST AGENT FOR VOICE EXECUTION & NAVIGATION")
                        .font(type_::LABEL)
                        .color(sub_color),
                ),
        )
        .child(badge_row);

    Some(
        el().key("kinetic-startup-backdrop")
            .role("button")
            .label("Skip startup animation")
            .w_full()
            .h_full()
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .fill(CANVAS)
            .opacity(if exiting { 0.0 } else { 1.0 })
            .opacity_motion(Curve::tween(0.24, Easing::EASE_OUT))
            .center()
            .on_press(|ws: &mut WindowState| {
                ws.shared.lock().unwrap().dismiss_startup_intro();
            })
            .child(center_lockup),
    )
}

fn press_curve_in() -> Curve {
    Curve::tween(0.08, Easing::EASE_OUT)
}

fn press_curve_out() -> Curve {
    Curve::tween(0.14, Easing::EASE_OUT)
}

fn profile_label(p: InstallProfile) -> &'static str {
    match p {
        InstallProfile::ZeroGpuFree => "0-GPU Free",
        InstallProfile::ProGpuPersonaPlex => "Pro GPU",
        InstallProfile::Custom => "Custom",
    }
}

fn segment_btn(
    key: &'static str,
    label: &str,
    selected: bool,
    on_click: impl Fn(&mut WindowState) + 'static,
) -> El {
    el().key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .px(13.0)
        .py(6.5)
        .radius(6.0)
        .continuous_corners()
        .fill(if selected { ELEVATED } else { Color::TRANSPARENT })
        .border(
            1.0,
            if selected {
                COPPER.alpha(0.65)
            } else {
                Color::TRANSPARENT
            },
        )
        .hover_fill(if selected { ELEVATED } else { HOVER_BG.alpha(0.55) })
        .press_scale(0.97)
        .press_motion(press_curve_in(), press_curve_out())
        .press_scale_snap_reduced_motion(true)
        .motion(motion::SNAPPY)
        .on_press(on_click)
        .child(
            text(label)
                .font(type_::LABEL)
                .color(if selected { INK_PRIMARY } else { INK_SECONDARY }),
        )
}

fn segmented_track(children: Vec<El>) -> El {
    let mut r = row()
        .padding(3.0)
        .gap(3.0)
        .radius(8.0)
        .continuous_corners()
        .fill(TRACK_BG)
        .border(1.0, BORDER_SUBTLE);
    for c in children {
        r = r.child(c);
    }
    r
}

fn action_btn(
    key: &'static str,
    label: &str,
    primary: bool,
    danger: bool,
    on_click: impl Fn(&mut WindowState) + 'static,
) -> El {
    let (bg, border, hover_bg, fg) = if danger {
        (
            CRIMSON.alpha(0.13),
            CRIMSON.alpha(0.48),
            CRIMSON.alpha(0.24),
            Color { r: 0.99, g: 0.68, b: 0.68, a: 1.0 },
        )
    } else if primary {
        (
            AMBER,
            COPPER,
            Color { r: 0.93, g: 0.72, b: 0.22, a: 1.0 },
            rgb(0x0A0B0D),
        )
    } else {
        (ELEVATED, BORDER_STRONG, HOVER_BG, INK_PRIMARY)
    };

    el().key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .px(14.0)
        .py(8.0)
        .radius(8.0)
        .continuous_corners()
        .fill(bg)
        .border(1.0, border)
        .hover_fill(hover_bg)
        .press_scale(0.97)
        .press_motion(press_curve_in(), press_curve_out())
        .press_scale_snap_reduced_motion(true)
        .motion(motion::SNAPPY)
        .on_press(on_click)
        .child(text(label).font(type_::LABEL).color(fg))
}

fn truncate_ui(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        format!(
            "{}…",
            s.chars()
                .take(max_chars.saturating_sub(1))
                .collect::<String>()
        )
    }
}

/// Deterministic word-boundary line wrapper for floating reply bubbles so long single-line or
/// multi-sentence replies never overflow horizontally or clip past the screen edge.
pub(crate) fn wrap_reply_lines(raw: &str, max_cols: usize, max_lines: usize) -> Vec<String> {
    let max_cols = max_cols.max(12);
    let max_lines = max_lines.max(1);
    let mut lines: Vec<String> = Vec::new();

    for para in raw.trim().lines() {
        let trimmed = para.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut current = String::new();
        for word in trimmed.split_whitespace() {
            let w_len = word.chars().count();
            if w_len > max_cols {
                if !current.is_empty() {
                    lines.push(std::mem::take(&mut current));
                    if lines.len() >= max_lines {
                        break;
                    }
                }
                let chars: Vec<char> = word.chars().collect();
                for chunk in chars.chunks(max_cols) {
                    let piece: String = chunk.iter().collect();
                    lines.push(piece);
                    if lines.len() >= max_lines {
                        break;
                    }
                }
            } else if current.is_empty() {
                current.push_str(word);
            } else if current.chars().count() + 1 + w_len <= max_cols {
                current.push(' ');
                current.push_str(word);
            } else {
                lines.push(std::mem::take(&mut current));
                if lines.len() >= max_lines {
                    break;
                }
                current.push_str(word);
            }
        }
        if lines.len() >= max_lines {
            break;
        }
        if !current.is_empty() {
            lines.push(current);
            if lines.len() >= max_lines {
                break;
            }
        }
    }

    let total_chars: usize = raw.trim().chars().count();
    let shown_chars: usize = lines.iter().map(|l| l.chars().count() + 1).sum();
    if lines.len() == max_lines && total_chars > shown_chars {
        if let Some(last) = lines.last_mut() {
            if last.chars().count() >= max_cols.saturating_sub(1) {
                *last = format!(
                    "{}…",
                    last.chars()
                        .take(max_cols.saturating_sub(1))
                        .collect::<String>()
                );
            } else if !last.ends_with('…') {
                last.push('…');
            }
        }
    }
    lines
}

/// Computes `(bubble_x, bubble_y, bubble_w)` for the collapsed reply bubble, avoiding off-screen
/// clipping and top-center composer overlap.
pub(crate) fn collapsed_reply_bubble_box(
    anchor_x: f32,
    top_y: f32,
    screen_logical: (f32, f32),
) -> (f32, f32, f32) {
    let sw = screen_logical.0.max(360.0);
    let sh = screen_logical.1.max(240.0);
    let bubble_w = 340.0_f32.min((sw - 20.0).max(180.0));
    // When the pill sits near top-center (where Spotlight/Skydive composers open), nudge the
    // compact reply bubble slightly to the right of center while staying inside screen margins.
    let near_top_center = top_y < 90.0 && (anchor_x - sw * 0.5).abs() < 140.0 && sw >= 900.0;
    let target_cx = if near_top_center {
        anchor_x + 170.0
    } else {
        anchor_x
    };
    let bubble_x = (target_cx - bubble_w * 0.5)
        .max(10.0)
        .min((sw - bubble_w - 10.0).max(10.0));
    let bubble_y = if top_y + 152.0 > sh {
        (top_y - 118.0).max(6.0)
    } else {
        top_y + 28.0
    };
    (bubble_x, bubble_y, bubble_w)
}

/// Tactile miniature hardware rocker switch (`[ ● ]`) inspired by Teenage Engineering / Nothing OS controls.
fn switch_thumb_visual(enabled: bool) -> El {
    let track_fill = if enabled {
        COPPER.alpha(0.32)
    } else {
        TRACK_BG
    };
    let track_border = if enabled {
        AMBER.alpha(0.75)
    } else {
        BORDER_STRONG
    };
    let thumb_fill = if enabled { BONE_IVORY } else { INK_MUTED };
    let thumb_x = if enabled { 13.0 } else { 2.0 };

    el().size(27.0, 15.0)
        .radius(8.0)
        .fill(track_fill)
        .border(1.0, track_border)
        .motion(motion::SNAPPY)
        .child(
            el().size(11.0, 11.0)
                .radius(5.5)
                .fill(thumb_fill)
                .pin(Some(thumb_x), Some(2.0), None, None)
                .motion(motion::SNAPPY),
        )
}

fn toggle_pill(
    key: &'static str,
    label: &str,
    enabled: bool,
    on_click: impl Fn(&mut WindowState) + 'static,
) -> El {
    let border_c = if enabled {
        COPPER.alpha(0.55)
    } else {
        BORDER_SUBTLE
    };
    let bg_c = if enabled {
        ELEVATED
    } else {
        TRACK_BG
    };
    row()
        .key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .center_y()
        .gap(8.0)
        .px(10.0)
        .py(6.0)
        .radius(8.0)
        .continuous_corners()
        .fill(bg_c)
        .border(1.0, border_c)
        .hover_fill(HOVER_BG)
        .press_scale(0.97)
        .press_motion(press_curve_in(), press_curve_out())
        .press_scale_snap_reduced_motion(true)
        .motion(motion::SNAPPY)
        .on_press(on_click)
        .child(switch_thumb_visual(enabled))
        .child(
            text(label)
                .font(type_::LABEL)
                .color(if enabled { INK_PRIMARY } else { INK_SECONDARY }),
        )
}

/// Full-width Bento switchboard row with label, crisp one-word status, and tactile sliding rocker.
fn hardware_switch_row(
    key: &'static str,
    label: &'static str,
    hint: &'static str,
    enabled: bool,
    on_click: impl Fn(&mut WindowState) + 'static,
) -> El {
    row()
        .key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .w_full()
        .justify_between()
        .center_y()
        .px(11.0)
        .py(7.5)
        .radius(8.0)
        .continuous_corners()
        .fill(if enabled { ELEVATED.alpha(0.75) } else { TRACK_BG })
        .border(
            1.0,
            if enabled {
                COPPER.alpha(0.45)
            } else {
                BORDER_SUBTLE
            },
        )
        .hover_fill(HOVER_BG)
        .press_scale(0.985)
        .press_motion(press_curve_in(), press_curve_out())
        .press_scale_snap_reduced_motion(true)
        .motion(motion::SNAPPY)
        .on_press(on_click)
        .child(
            row()
                .center_y()
                .gap(8.0)
                .child(
                    el().size(6.0, 6.0)
                        .radius(3.0)
                        .fill(if enabled { EMERALD } else { INK_MUTED.alpha(0.45) }),
                )
                .child(
                    text(label)
                        .font(type_::LABEL)
                        .color(if enabled { INK_PRIMARY } else { INK_SECONDARY }),
                )
                .child(text(hint).font(type_::LABEL).color(INK_MUTED)),
        )
        .child(switch_thumb_visual(enabled))
}

fn nav_item(key: &'static str, label: &str, subtitle: &str, active: bool, target: Page) -> El {
    row()
        .key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .w_full()
        .center_y()
        .gap(10.0)
        .px(10.0)
        .py(9.5)
        .radius(8.0)
        .continuous_corners()
        .fill(if active { SURFACE } else { Color::TRANSPARENT })
        .border(
            1.0,
            if active {
                COPPER.alpha(0.45)
            } else {
                Color::TRANSPARENT
            },
        )
        .hover_fill(if active { SURFACE } else { ELEVATED.alpha(0.6) })
        .press_scale(0.98)
        .press_motion(press_curve_in(), press_curve_out())
        .press_scale_snap_reduced_motion(true)
        .motion(motion::SNAPPY)
        .on_press(move |ws: &mut WindowState| {
            ws.page = target;
            ws.open_dropdown = None;
        })
        .child(
            el().size(3.0, 22.0)
                .radius(2.0)
                .fill(if active { COPPER } else { Color::TRANSPARENT })
                .motion(motion::SNAPPY),
        )
        .child(
            col()
                .gap(1.0)
                .child(
                    text(label)
                        .font(type_::BODY)
                        .color(if active { INK_PRIMARY } else { INK_SECONDARY }),
                )
                .child(
                    text(subtitle)
                        .font(type_::LABEL)
                        .color(if active { INK_SECONDARY } else { INK_MUTED }),
                ),
        )
}

fn status_pill(label: String, dot_color: Color) -> El {
    row()
        .center_y()
        .gap(6.0)
        .px(8.0)
        .py(3.0)
        .radius(999.0)
        .fill(TRACK_BG)
        .border(1.0, BORDER_SUBTLE)
        .child(el().size(6.0, 6.0).radius(3.0).fill(dot_color))
        .child(text(label).font(type_::LABEL).color(INK_SECONDARY))
}

fn health_badge(health: &KeyHealth) -> El {
    match health {
        KeyHealth::NotSet => status_pill("Not set".into(), INK_MUTED),
        KeyHealth::Checking => status_pill("Checking...".into(), AMBER),
        KeyHealth::Live { model_count } => {
            status_pill(format!("Live · {model_count} models"), EMERALD)
        }
        KeyHealth::Invalid { .. } => status_pill("Invalid / Offline".into(), CRIMSON),
    }
}

fn labeled_input(
    key: &'static str,
    title: &str,
    health: Option<KeyHealth>,
    edit: &TextEdit,
    width: f32,
    lens: impl Fn(&mut WindowState) -> &mut TextEdit + 'static,
) -> El {
    let mut header = row()
        .w_full()
        .justify_between()
        .center_y()
        .child(text(title).font(type_::LABEL).color(INK_SECONDARY));

    if let Some(h) = health {
        header = header.child(health_badge(&h));
    }

    col()
        .gap(6.0)
        .w(width)
        .child(header)
        .child(
            text_input(edit, TextStyle::new(13.0, 400.0))
                .key(key)
                .label(title)
                .size(width, 34.0)
                .px(11.0)
                .py(7.0)
                .radius(7.0)
                .fill(TRACK_BG)
                .border(1.0, BORDER_SUBTLE)
                .hover_border(BORDER_STRONG)
                .on_edit(lens),
        )
}

/// Interactive Select Dropdown field for picking Providers & Live Discovered Models!
fn select_dropdown_field(
    key: &'static str,
    title: &str,
    current_value: &str,
    badge: Option<String>,
    width: f32,
    is_open: bool,
    target: DropdownTarget,
) -> El {
    let mut header = row()
        .w_full()
        .justify_between()
        .center_y()
        .child(text(title).font(type_::LABEL).color(INK_SECONDARY));
    if let Some(b) = badge {
        header = header.child(text(b).font(type_::LABEL).color(INK_MUTED));
    }

    let max_chars = ((width - 36.0) / 7.2).max(10.0) as usize;
    let display_val: String = if current_value.chars().count() > max_chars {
        format!(
            "{}...",
            current_value
                .chars()
                .take(max_chars.saturating_sub(3))
                .collect::<String>()
        )
    } else {
        current_value.to_string()
    };

    col()
        .gap(6.0)
        .w(width)
        .child(header)
        .child(
            row()
                .key(key)
                .role("button")
                .label(title)
                .focusable(true)
                .size(width, 34.0)
                .px(11.0)
                .justify_between()
                .center_y()
                .radius(7.0)
                .fill(if is_open { ELEVATED } else { TRACK_BG })
                .border(1.0, if is_open { AMBER } else { BORDER_SUBTLE })
                .hover_border(BORDER_STRONG)
                .hover_fill(ELEVATED)
                .press_scale(0.98)
                .press_motion(press_curve_in(), press_curve_out())
                .press_scale_snap_reduced_motion(true)
                .on_press(move |ws: &mut WindowState| {
                    if ws.open_dropdown == Some(target) {
                        ws.open_dropdown = None;
                    } else {
                        ws.open_dropdown = Some(target);
                    }
                })
                .child(text(display_val).font(type_::LABEL).color(INK_PRIMARY))
                .child(
                    text(if is_open { "▲" } else { "▾" })
                        .font(type_::LABEL)
                        .color(if is_open { AMBER } else { INK_MUTED }),
                ),
        )
}

/// Floating modal dropdown menu with scrollable live model list (never clips or shifts cards!).
fn render_dropdown_modal(app: &SharedApp, target: DropdownTarget) -> El {
    let (title, current, options) = app.dropdown_items(target);

    let mut list_col = col().w_full().gap(4.0);
    for (idx, opt) in options.iter().enumerate() {
        let selected = *opt == current;
        let choice = opt.clone();
        list_col = list_col.child(
            row()
                .key(format!("dd-opt-{idx}"))
                .role("button")
                .label(opt.clone())
                .focusable(true)
                .w_full()
                .px(12.0)
                .py(9.0)
                .justify_between()
                .center_y()
                .radius(7.0)
                .fill(if selected { ELEVATED } else { TRACK_BG })
                .border(1.0, if selected { AMBER.alpha(0.75) } else { BORDER_SUBTLE })
                .hover_fill(HOVER_BG)
                .hover_border(BORDER_STRONG)
                .on_press(move |ws: &mut WindowState| {
                    ws.shared
                        .lock()
                        .unwrap()
                        .apply_dropdown_choice(target, choice.clone());
                    ws.open_dropdown = None;
                })
                .child(
                    text(opt.clone())
                        .font(type_::LABEL)
                        .color(if selected { INK_PRIMARY } else { INK_SECONDARY }),
                )
                .child(
                    text(if selected { "Active" } else { "" })
                        .font(type_::LABEL)
                        .color(AMBER),
                ),
        );
    }

    let modal_card = col()
        .key("dropdown-modal-card")
        .w(500.0)
        .h(370.0)
        .padding(16.0)
        .gap(12.0)
        .radius(12.0)
        .fill(SURFACE)
        .border(1.0, BORDER_STRONG)
        .on_press(|_: &mut WindowState| {}) // absorb inside clicks so backdrop doesn't dismiss
        .child(
            row()
                .w_full()
                .justify_between()
                .center_y()
                .child(text(title).font(type_::BODY).color(INK_PRIMARY))
                .child(action_btn("dd-close", "Close", false, false, |ws| {
                    ws.open_dropdown = None;
                })),
        )
        .child(el().w_full().h(1.0).fill(BORDER_SUBTLE))
        .child(
            list_col
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .grow(1.0)
                .min_h(0.0),
        );

    // Subtle darkened backdrop; clicking outside dismisses the dropdown cleanly
    col()
        .key("dropdown-backdrop")
        .w_full()
        .h_full()
        .center()
        .fill(Color {
            r: 0.02,
            g: 0.025,
            b: 0.035,
            a: 0.72,
        })
        .on_press(|ws: &mut WindowState| ws.open_dropdown = None)
        .child(modal_card)
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
}

/// Fluid-width dropdown selector for Bento modules (never overflows horizontally).
fn select_dropdown_fluid(
    key: &'static str,
    title: &str,
    current_value: &str,
    badge: Option<String>,
    is_open: bool,
    target: DropdownTarget,
) -> El {
    let mut header = row()
        .w_full()
        .justify_between()
        .center_y()
        .child(text(title).font(type_::LABEL).color(INK_SECONDARY));
    if let Some(b) = badge {
        header = header.child(text(b).font(type_::LABEL).color(INK_MUTED));
    }

    col()
        .gap(5.0)
        .w_full()
        .child(header)
        .child(
            row()
                .key(key)
                .role("button")
                .label(title)
                .focusable(true)
                .w_full()
                .h(34.0)
                .px(11.0)
                .justify_between()
                .center_y()
                .radius(8.0)
                .continuous_corners()
                .fill(if is_open { ELEVATED } else { TRACK_BG })
                .border(1.0, if is_open { AMBER } else { BORDER_SUBTLE })
                .hover_border(BORDER_STRONG)
                .hover_fill(ELEVATED)
                .press_scale(0.985)
                .press_motion(press_curve_in(), press_curve_out())
                .press_scale_snap_reduced_motion(true)
                .on_press(move |ws: &mut WindowState| {
                    if ws.open_dropdown == Some(target) {
                        ws.open_dropdown = None;
                    } else {
                        ws.open_dropdown = Some(target);
                    }
                })
                .child(
                    text(truncate_ui(current_value, 38))
                        .font(type_::LABEL)
                        .color(INK_PRIMARY),
                )
                .child(
                    text(if is_open { "▲" } else { "▾" })
                        .font(type_::LABEL)
                        .color(if is_open { AMBER } else { INK_MUTED }),
                ),
        )
}

/// Real-time 8-band FFT + RMS Hardware VU Spectrum Analyzer (OP-1 / Nothing OS style).
fn hardware_vu_spectrum(bands: &[f32; 8], level: f32, active: bool, speech: bool) -> El {
    let mut meter = row()
        .center_y()
        .gap(4.0)
        .h(36.0)
        .px(12.0)
        .radius(8.0)
        .continuous_corners()
        .fill(TRACK_BG)
        .border(
            1.0,
            if speech {
                AMBER.alpha(0.65)
            } else {
                BORDER_SUBTLE
            },
        );

    // 16 mirrored/interpolated precision bars from the 8 live frequency bands
    for i in 0..16 {
        let b_idx = i / 2;
        let neighbor = (b_idx + 1).min(7);
        let raw = if i % 2 == 0 {
            bands[b_idx]
        } else {
            (bands[b_idx] + bands[neighbor]) * 0.5
        };
        let amp = if active {
            (raw * 0.85 + level * 0.35).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let h = if active {
            (4.0 + amp * 22.0).clamp(4.0, 26.0)
        } else {
            4.0
        };
        let bar_c = if speech && amp > 0.62 {
            AMBER
        } else if speech {
            COPPER
        } else if active {
            INK_SECONDARY.alpha(0.85)
        } else {
            BORDER_STRONG.alpha(0.6)
        };
        meter = meter.child(
            el().key(format!("vu-band-{i}"))
                .size(3.5, h)
                .radius(1.75)
                .fill(bar_c)
                .motion(motion::SNAPPY),
        );
    }
    meter
}

/// Segmented 18-tick hardware telemetry bar (Nothing OS / Teenage Engineering mixer channel gauge).
fn segmented_hardware_gauge(key_prefix: &str, percent: f32, fill_color: Color) -> El {
    let active_ticks = ((percent.clamp(0.0, 100.0) / 100.0) * 18.0).round() as usize;
    let mut row_ticks = row().w_full().gap(3.0).center_y();
    for i in 0..18 {
        let lit = i < active_ticks;
        let tick_c = if lit {
            if i >= 15 {
                CRIMSON
            } else if i >= 12 {
                AMBER
            } else {
                fill_color
            }
        } else {
            BORDER_SUBTLE
        };
        row_ticks = row_ticks.child(
            el().key(format!("{key_prefix}-t-{i}"))
                .grow(1.0)
                .h(6.0)
                .radius(1.5)
                .fill(tick_c)
                .motion(motion::SNAPPY),
        );
    }
    row_ticks
}

fn surface_card(children: Vec<El>) -> El {
    let mut c = col()
        .w_full()
        .padding(16.0)
        .gap(12.0)
        .radius(12.0)
        .continuous_corners()
        .fill(SURFACE)
        .border(1.0, BORDER_SUBTLE);
    for child in children {
        c = c.child(child);
    }
    c
}

/// Renders a live progressive `cathrynlavery/diagram-design` editorial schematic inside Rune:
/// - Strict 3-tier editorial node typography (`01 · KIND` eyebrow, bold title, mono `SUBLABEL`)
/// - 1-2 focal Signal Amber nodes max (active live-building step takes the focal spotlight!)
/// - Orthogonal connectors with ALL-CAPS <=14-char masked arrow labels
fn render_flowchart_diagram(app: &SharedApp, max_nodes: usize, compact: bool) -> El {
    let mut ordered: Vec<&voice_os_diagram::LayoutNode> = app.scene.nodes.iter().collect();
    ordered.sort_by(|a, b| {
        a.y.partial_cmp(&b.y)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal))
    });
    let total_nodes = ordered.len().min(max_nodes);
    ordered.truncate(total_nodes);

    if ordered.is_empty() {
        return el()
            .w_full()
            .px(12.0)
            .py(10.0)
            .radius(8.0)
            .fill(TRACK_BG)
            .border(1.0, BORDER_SUBTLE)
            .child(
                text("Ask a question or run a command to build a live editorial schematic.")
                    .font(type_::LABEL)
                    .color(INK_MUTED),
            );
    }

    // Live progressive reveal count (advances every 650ms while Voice-OS narrates!)
    let visible_n = app
        .scene
        .live_reveal_count
        .map(|k| k.clamp(1, total_nodes))
        .unwrap_or(total_nodes);
    let is_building_live = app.scene.live_reveal_count.is_some();

    let mut flow = col().w_full().gap(if compact { 6.0 } else { 8.0 });

    if let Some(ref title) = app.scene.title {
        let raw_dtype = app
            .scene
            .diagram_type
            .as_deref()
            .unwrap_or("LIVE SCHEMATIC");
        let dtype = if compact {
            raw_dtype
                .strip_prefix("SYSTEM ")
                .unwrap_or(raw_dtype)
        } else {
            raw_dtype
        };
        let live_tag = if is_building_live {
            if compact {
                format!("{dtype} · {visible_n}/{total_nodes}")
            } else {
                format!("{dtype} · BUILDING STEP {visible_n}/{total_nodes}")
            }
        } else {
            format!("{dtype} · {total_nodes} STAGES")
        };
        let title_str = if compact {
            truncate_ui(title, 26)
        } else {
            truncate_ui(title, 48)
        };
        let tag_str = if compact {
            truncate_ui(&live_tag, 25)
        } else {
            live_tag
        };
        flow = flow.child(
            row()
                .w_full()
                .justify_between()
                .center_y()
                .gap(8.0)
                .child(
                    text(title_str)
                        .font(if compact { type_::LABEL } else { type_::BODY })
                        .color(INK_PRIMARY),
                )
                .child(text(tag_str).font(type_::LABEL).color(AMBER)),
        );
    }

    let per_row: usize = if compact && visible_n > 2 {
        2
    } else {
        visible_n.max(1)
    };
    let char_limit = if compact {
        if per_row == 1 { 34 } else { 20 }
    } else if visible_n >= 5 {
        16
    } else if visible_n == 4 {
        19
    } else {
        24
    };

    let mut focal_used = 0_usize;
    let visible_slice: Vec<_> = ordered.iter().take(visible_n).collect();

    for (row_idx, row_nodes) in visible_slice.chunks(per_row).enumerate() {
        let mut chain = row()
            .key(format!("flow-row-{row_idx}"))
            .w_full()
            .center_y()
            .gap(if compact { 5.0 } else { 6.0 });

        if compact && row_idx > 0 {
            let row_lead_active = is_building_live && (row_idx * per_row + 1 == visible_n);
            chain = chain.child(
                text("↳")
                    .font(type_::LABEL)
                    .color(if row_lead_active { AMBER } else { INK_MUTED }),
            );
        }

        for (col_idx, n) in row_nodes.iter().enumerate() {
            let idx = row_idx * per_row + col_idx;
            let is_focal = if is_building_live {
                // Spotlight ONLY the currently building step in Signal Amber!
                idx + 1 == visible_n
            } else if (n.focused || n.kind.eq_ignore_ascii_case("focal")) && focal_used < 2 {
                focal_used += 1;
                true
            } else {
                false
            };

            let eyebrow = format!("{:02} · {}", idx + 1, n.kind.to_uppercase());
            let short_eyebrow = truncate_ui(&eyebrow, char_limit.min(18));
            let short_lbl = truncate_ui(&n.label, char_limit);
            let sub_raw = n
                .sublabel
                .as_deref()
                .unwrap_or(if is_focal { "FOCAL STAGE" } else { "VERIFIED" })
                .to_uppercase();
            let short_sub = truncate_ui(&sub_raw, char_limit);

            let node_card = col()
                .key(format!("flow-node-{idx}-{}", n.id))
                .grow(1.0)
                .min_w(0.0)
                .clip_x()
                .px(if compact { 9.0 } else { 11.0 })
                .py(if compact { 7.0 } else { 10.0 })
                .gap(2.5)
                .radius(6.0)
                .fill(if is_focal {
                    AMBER.alpha(0.11)
                } else {
                    TRACK_BG
                })
                .border(
                    if is_focal { 1.5 } else { 1.0 },
                    if is_focal { AMBER } else { BORDER_STRONG },
                )
                .motion(motion::SNAPPY)
                .child(
                    text(short_eyebrow)
                        .font(type_::LABEL)
                        .color(if is_focal { AMBER } else { INK_MUTED }),
                )
                .child(text(short_lbl).font(type_::LABEL).color(INK_PRIMARY))
                .child(text(short_sub).font(type_::LABEL).color(INK_SECONDARY));

            chain = chain.child(node_card);

            // Orthogonal connector between cards in the same row
            if col_idx + 1 < row_nodes.len() {
                let next_id = &row_nodes[col_idx + 1].id;
                let edge_lbl = app
                    .scene
                    .edges
                    .iter()
                    .find(|e| e.from == n.id && e.to == *next_id)
                    .or_else(|| app.scene.edges.iter().find(|e| e.from == n.id))
                    .and_then(|e| e.label.clone())
                    .unwrap_or_default()
                    .to_uppercase();

                let conn_active = is_building_live && (idx + 2 == visible_n);
                let stroke_c = if conn_active { AMBER } else { INK_MUTED };

                let mut conn = col().center().gap(3.0);
                if !edge_lbl.is_empty() && !compact {
                    let lbl = truncate_ui(&edge_lbl, 12);
                    conn = conn.child(
                        el().px(5.0)
                            .py(1.0)
                            .radius(3.0)
                            .fill(CANVAS)
                            .child(text(lbl).font(type_::LABEL).color(stroke_c)),
                    );
                }
                conn = conn.child(
                    row()
                        .center_y()
                        .child(
                            el().size(if compact { 10.0 } else { 16.0 }, 1.5)
                                .fill(stroke_c),
                        )
                        .child(text("▶").font(type_::LABEL).color(stroke_c)),
                );
                chain = chain.child(conn);
            }
        }
        flow = flow.child(chain);
    }

    if !app.scene.edges.is_empty() && !compact {
        let mut edge_strip = row().w_full().min_w(0.0).clip_x().gap(6.0);
        for (i, e) in app.scene.edges.iter().take(visible_n.min(4)).enumerate() {
            let from_lbl = app
                .scene
                .nodes
                .iter()
                .find(|n| n.id == e.from)
                .map(|n| n.label.as_str())
                .unwrap_or(&e.from);
            let to_lbl = app
                .scene
                .nodes
                .iter()
                .find(|n| n.id == e.to)
                .map(|n| n.label.as_str())
                .unwrap_or(&e.to);
            let rel = e.label.as_deref().unwrap_or("→").to_uppercase();
            let tag = format!("{from_lbl} ─[{rel}]→ {to_lbl}");
            let short_tag: String = if tag.chars().count() > 38 {
                format!("{}…", tag.chars().take(37).collect::<String>())
            } else {
                tag
            };
            edge_strip = edge_strip.child(
                el().key(format!("edge-pill-{i}"))
                    .px(7.0)
                    .py(3.0)
                    .radius(5.0)
                    .fill(TRACK_BG)
                    .border(1.0, BORDER_SUBTLE)
                    .child(text(short_tag).font(type_::LABEL).color(INK_SECONDARY)),
            );
        }
        flow = flow.child(edge_strip);
    }

    flow
}

fn render_diagram_panel(app: &SharedApp) -> El {
    let mut panel = col()
        .w_full()
        .padding(16.0)
        .gap(14.0)
        .radius(12.0)
        .continuous_corners()
        .fill(SURFACE)
        .border(1.0, BORDER_SUBTLE)
        .child(
            row()
                .w_full()
                .justify_between()
                .center_y()
                .child(
                    col()
                        .gap(2.0)
                        .child(
                            text("Live schematic & system telemetry")
                                .font(type_::BODY)
                                .color(INK_PRIMARY),
                        )
                        .child(
                            text("Real-time editorial architecture canvas paired with local hardware vitals.")
                                .font(type_::LABEL)
                                .color(INK_MUTED),
                        ),
                )
                .child(
                    row()
                        .center_y()
                        .gap(8.0)
                        .child(status_pill(
                            format!(
                                "{} nodes · {} edges",
                                app.scene.nodes.len(),
                                app.scene.edges.len()
                            ),
                            COPPER,
                        ))
                        .child(action_btn(
                            "open-live-svg-btn",
                            "Open Live SVG Canvas",
                            false,
                            false,
                            |ws| ws.shared.lock().unwrap().open_live_svg_canvas(),
                        )),
                ),
        );

    if let Some(cue) = &app.scene.active_spoken_cue {
        panel = panel.child(
            el().w_full()
                .px(12.0)
                .py(8.0)
                .radius(8.0)
                .continuous_corners()
                .fill(TRACK_BG)
                .border(1.0, COPPER.alpha(0.35))
                .child(
                    text(truncate_ui(cue, 122))
                        .font(type_::LABEL)
                        .color(INK_PRIMARY),
                ),
        );
    }

    if !app.scene.metrics.is_empty() {
        let mut metrics_row = row().w_full().gap(12.0);
        for (idx, m) in app.scene.metrics.iter().enumerate() {
            let fill_c = if m.percent > 85.0 {
                CRIMSON
            } else if m.percent > 65.0 {
                AMBER
            } else {
                EMERALD
            };
            metrics_row = metrics_row.child(
                col()
                    .grow(1.0)
                    .gap(8.0)
                    .px(13.0)
                    .py(10.0)
                    .radius(9.0)
                    .continuous_corners()
                    .fill(TRACK_BG)
                    .border(1.0, BORDER_SUBTLE)
                    .child(
                        row()
                            .w_full()
                            .justify_between()
                            .center_y()
                            .child(text(&m.label).font(type_::LABEL).color(INK_SECONDARY))
                            .child(text(&m.detail).font(type_::LABEL).color(INK_PRIMARY)),
                    )
                    .child(segmented_hardware_gauge(
                        &format!("dash-metric-{idx}"),
                        m.percent,
                        fill_c,
                    )),
            );
        }
        panel = panel.child(metrics_row);
    }

    panel.child(render_flowchart_diagram(app, 5, false))
}

fn render_dashboard(ws: &WindowState, app: &SharedApp) -> El {
    // === 1. HERO BENTO MODULE: Acoustic Command Deck (OP-1 / Raycast Command Console) ===
    let tts_playing = voice_os_voice::tts::speech_active();
    let mic_state_text = if tts_playing && app.mic_active {
        if app.config.routing.voice_barge_in {
            "Speaking · Barge-in armed (speak or Esc to interrupt)".into()
        } else {
            "Speaking · Mic muted during reply (Esc to stop)".into()
        }
    } else if app.speech_active {
        format!("Voice locked · {:.0}% gain", (app.mic_level * 100.0).min(100.0))
    } else if app.mic_active {
        format!("Armed & listening · {:.0}%", (app.mic_level * 100.0).min(100.0))
    } else {
        "Standby · Press Start listening or type below".into()
    };

    let hero_deck = col()
        .w_full()
        .padding(18.0)
        .gap(14.0)
        .radius(14.0)
        .continuous_corners()
        .fill(SURFACE)
        .border(
            1.0,
            if app.speech_active {
                AMBER.alpha(0.65)
            } else if app.mic_active {
                COPPER.alpha(0.55)
            } else {
                BORDER_STRONG.alpha(0.75)
            },
        )
        // Top header bar: Hardware Profile + Memory Bank
        .child(
            row()
                .w_full()
                .justify_between()
                .center_y()
                .child(
                    row()
                        .center_y()
                        .gap(10.0)
                        .child(
                            el().size(8.0, 8.0)
                                .radius(4.0)
                                .fill(if app.speech_active {
                                    AMBER
                                } else if app.mic_active {
                                    EMERALD
                                } else {
                                    COPPER
                                }),
                        )
                        .child(
                            text("Acoustic command deck")
                                .font(type_::BODY)
                                .color(INK_PRIMARY),
                        )
                        .child(status_pill(
                            format!("{} turns in memory", app.memory_turns),
                            if app.memory_turns > 0 { EMERALD } else { INK_MUTED },
                        )),
                )
                .child(
                    row()
                        .center_y()
                        .gap(8.0)
                        .child(segmented_track(vec![
                            segment_btn(
                                "prof-0gpu",
                                "0-GPU Free",
                                app.config.profile == InstallProfile::ZeroGpuFree,
                                |ws| {
                                    ws.shared
                                        .lock()
                                        .unwrap()
                                        .set_profile(InstallProfile::ZeroGpuFree)
                                },
                            ),
                            segment_btn(
                                "prof-pro",
                                "Pro GPU",
                                app.config.profile == InstallProfile::ProGpuPersonaPlex,
                                |ws| {
                                    ws.shared
                                        .lock()
                                        .unwrap()
                                        .set_profile(InstallProfile::ProGpuPersonaPlex)
                                },
                            ),
                            segment_btn(
                                "prof-custom",
                                "Custom",
                                app.config.profile == InstallProfile::Custom,
                                |ws| ws.shared.lock().unwrap().set_profile(InstallProfile::Custom),
                            ),
                        ]))
                        .child(action_btn(
                            "clear-mem-btn",
                            "Clear memory",
                            false,
                            false,
                            |ws| ws.shared.lock().unwrap().clear_shared_memory(),
                        )),
                ),
        )
        // Center Instrument Strip: Physical Listen Trigger + 16-Bar Live FFT VU Meter + Quick Interrupts
        .child(
            row()
                .w_full()
                .justify_between()
                .center_y()
                .gap(12.0)
                .child(
                    row()
                        .center_y()
                        .gap(12.0)
                        .child(action_btn(
                            "mic-toggle",
                            if app.mic_active {
                                "Stop listening"
                            } else {
                                "Start listening"
                            },
                            !app.mic_active,
                            app.mic_active,
                            |ws| SharedApp::toggle_mic(ws.shared.clone()),
                        ))
                        .child(hardware_vu_spectrum(
                            &app.mic_bands,
                            app.mic_level,
                            app.mic_active,
                            app.speech_active,
                        ))
                        .child(
                            col()
                                .gap(2.0)
                                .child(
                                    text(mic_state_text)
                                        .font(type_::LABEL)
                                        .color(if app.speech_active {
                                            AMBER
                                        } else if app.mic_active {
                                            INK_PRIMARY
                                        } else {
                                            INK_SECONDARY
                                        }),
                                )
                                .child(
                                    text(if app.neural {
                                        "Engine: Streaming Neural Zipformer"
                                    } else if app.config.routing.local_whisper_enabled {
                                        "Engine: Warm Local Whisper AVX2"
                                    } else {
                                        "Engine: Cloud / Windows STT"
                                    })
                                    .font(type_::LABEL)
                                    .color(INK_MUTED),
                                ),
                        ),
                )
                .child(
                    row()
                        .center_y()
                        .gap(8.0)
                        .child(action_btn(
                            "mute-reply",
                            "Mute TTS",
                            false,
                            false,
                            |_| voice_os_voice::tts::interrupt(),
                        ))
                        .child(action_btn(
                            "review-prev",
                            "Review task",
                            false,
                            false,
                            |ws| {
                                crate::fallback::spawn_text_command(
                                    ws.shared.clone(),
                                    "review task".into(),
                                );
                            },
                        )),
                ),
        )
        // Docked Raycast-Style Command Bar (Fluid full-width!)
        .child(
            row()
                .w_full()
                .center_y()
                .gap(10.0)
                .px(12.0)
                .py(7.0)
                .radius(10.0)
                .continuous_corners()
                .fill(TRACK_BG)
                .border(1.0, BORDER_STRONG)
                .child(
                    el().px(7.0)
                        .py(2.0)
                        .radius(5.0)
                        .fill(COPPER.alpha(0.20))
                        .border(1.0, COPPER.alpha(0.50))
                        .child(text("CMD ›").font(type_::LABEL).color(AMBER)),
                )
                .child(
                    el().grow(1.0).child(
                        text_input(&ws.form.command_input, TextStyle::new(13.5, 400.0))
                            .key("in-direct-cmd")
                            .label("Ask R.A.V.E.N or run a desktop command")
                            .w_full()
                            .h(32.0)
                            .px(8.0)
                            .py(6.0)
                            .radius(6.0)
                            .fill(Color::TRANSPARENT)
                            .border(1.0, Color::TRANSPARENT)
                            .on_edit(|ws: &mut WindowState| &mut ws.form.command_input),
                    ),
                )
                .child(action_btn(
                    "run-direct-cmd",
                    "Execute",
                    true,
                    false,
                    |ws| SharedApp::submit_text_command(ws.shared.clone(), &mut ws.form),
                )),
        );

    // === 2. ASYMMETRIC BENTO GRID: Audio & Voiceprint (Left) | Autonomy & Subsystems (Right) ===
    // 3 enrollment progress LEDs for session voiceprint
    let mut voice_dots = row().center_y().gap(5.0);
    for idx in 0..3 {
        let filled = app.speaker_filter.enabled && app.speaker_filter.count > idx;
        voice_dots = voice_dots.child(
            el().size(7.0, 7.0)
                .radius(3.5)
                .fill(if filled {
                    EMERALD
                } else if app.speaker_filter.enabled {
                    AMBER.alpha(0.45)
                } else {
                    BORDER_STRONG
                }),
        );
    }

    let left_audio_bento = col()
        .grow(1.05)
        .padding(16.0)
        .gap(11.0)
        .radius(12.0)
        .continuous_corners()
        .fill(SURFACE)
        .border(1.0, BORDER_SUBTLE)
        .child(
            col()
                .gap(2.0)
                .child(
                    text("Audio hardware & voiceprint")
                        .font(type_::BODY)
                        .color(INK_PRIMARY),
                )
                .child(
                    text("Select physical input device, local STT model, and session speaker lock.")
                        .font(type_::LABEL)
                        .color(INK_MUTED),
                ),
        )
        .child(select_dropdown_fluid(
            "dd-mic-device",
            "Active microphone",
            &app.active_mic_name(),
            Some(format!("{} detected", app.mic_devices.len())),
            ws.open_dropdown == Some(DropdownTarget::MicDevice),
            DropdownTarget::MicDevice,
        ))
        .child(select_dropdown_fluid(
            "dd-whisper-model",
            "Local Whisper model (0 API key)",
            &app.config.live_models.local_whisper_model,
            Some(if app.config.routing.local_whisper_enabled {
                "Warm in RAM".into()
            } else {
                "Bypassed".into()
            }),
            ws.open_dropdown == Some(DropdownTarget::LocalWhisperModel),
            DropdownTarget::LocalWhisperModel,
        ))
        .child(hardware_switch_row(
            "voice-isolation",
            "Voice isolation",
            "GTCRN / high-pass denoise",
            app.config.routing.voice_isolation,
            |ws| ws.shared.lock().unwrap().toggle_isolation(),
        ))
        .child(hardware_switch_row(
            "voice-barge-in",
            "Voice barge-in",
            "Interrupt TTS by speaking",
            app.config.routing.voice_barge_in,
            |ws| ws.shared.lock().unwrap().toggle_barge_in(),
        ))
        .child(hardware_switch_row(
            "neural-asr",
            "Neural English",
            "Streaming Zipformer ONNX",
            app.neural,
            |ws| {
                let mut a = ws.shared.lock().unwrap();
                if a.mic_active || a.speaker_filter.enabled {
                    a.status_banner =
                        "Stop listening and forget any enrolled voice before switching speech engines."
                            .into();
                } else {
                    a.neural = !a.neural;
                    a.status_banner = "Speech engine changed for this session.".into();
                }
                a.bump_rev();
            },
        ))
        .child(hardware_switch_row(
            "stream-guide",
            "Gemini Live screen share",
            "Guidance-only stream",
            app.guide_stream,
            |ws| {
                let mut a = ws.shared.lock().unwrap();
                if a.guide_stream {
                    a.guide_stream = false;
                    a.status_banner = "Live sharing off.".into();
                } else if a.mic_active
                    || a.neural
                    || a.speaker_filter.enabled
                    || !a.config.routing.screen_vision_enabled
                {
                    a.status_banner =
                        "Stop listening, disable Neural English and speaker filtering, and enable Screen Vision first."
                            .into();
                } else {
                    a.guide_stream = !a.guide_stream;
                    a.status_banner =
                        "Live guidance uses your Gemini Live key. Start listening to share.".into();
                }
                a.bump_rev();
            },
        ))
        // Session Voiceprint Enrollment Well
        .child(
            row()
                .w_full()
                .justify_between()
                .center_y()
                .px(11.0)
                .py(8.0)
                .radius(8.0)
                .continuous_corners()
                .fill(TRACK_BG)
                .border(1.0, BORDER_SUBTLE)
                .child(
                    row()
                        .center_y()
                        .gap(8.0)
                        .child(voice_dots)
                        .child(
                            text(if !app.speaker_filter.enabled {
                                "All speakers accepted".to_string()
                            } else if app.speaker_filter.count < 3 {
                                format!("Enroll {}/3 · Speak a sentence", app.speaker_filter.count)
                            } else {
                                "Voiceprint locked (session)".to_string()
                            })
                            .font(type_::LABEL)
                            .color(if app.speaker_filter.count >= 3 {
                                EMERALD
                            } else {
                                INK_SECONDARY
                            }),
                        ),
                )
                .child(action_btn(
                    "learn-speaker",
                    if app.speaker_filter.enabled {
                        "Forget voice"
                    } else {
                        "Learn my voice"
                    },
                    false,
                    false,
                    |ws| ws.shared.lock().unwrap().toggle_speaker_filter(),
                )),
        );

    let autonomy_caption = match app.config.execution_mode {
        ExecutionMode::DoAndExplain => {
            "Armed: mouse & keyboard active under NOCA firewall. Move mouse or press Esc to take over."
        }
        ExecutionMode::GuideMe => {
            "Tutor mode: highlights targets visually without clicking or typing."
        }
        ExecutionMode::ExplainOnly | ExecutionMode::DryRun => {
            "Read-only: explains answers and builds diagrams; desktop actions are locked."
        }
    };

    let right_autonomy_bento = col()
        .grow(0.95)
        .padding(16.0)
        .gap(11.0)
        .radius(12.0)
        .continuous_corners()
        .fill(SURFACE)
        .border(1.0, BORDER_SUBTLE)
        .child(
            row()
                .w_full()
                .justify_between()
                .center_y()
                .child(
                    col()
                        .gap(2.0)
                        .child(
                            text("Autonomy & NOCA switchboard")
                                .font(type_::BODY)
                                .color(INK_PRIMARY),
                        )
                        .child(
                            text("Control execution permissions and active AI pipelines.")
                                .font(type_::LABEL)
                                .color(INK_MUTED),
                        ),
                )
                .child(status_pill(
                    if app.config.execution_mode == ExecutionMode::DoAndExplain {
                        "Armed".into()
                    } else {
                        "Locked".into()
                    },
                    if app.config.execution_mode == ExecutionMode::DoAndExplain {
                        AMBER
                    } else {
                        INK_MUTED
                    },
                )),
        )
        .child(
            col()
                .w_full()
                .gap(6.0)
                .child(segmented_track(vec![
                    segment_btn(
                        "mode-explain",
                        "Explain only",
                        app.config.execution_mode == ExecutionMode::ExplainOnly,
                        |ws| {
                            ws.shared
                                .lock()
                                .unwrap()
                                .set_execution_mode(ExecutionMode::ExplainOnly)
                        },
                    ),
                    segment_btn(
                        "mode-guide",
                        "Guide me",
                        app.config.execution_mode == ExecutionMode::GuideMe,
                        |ws| {
                            ws.shared
                                .lock()
                                .unwrap()
                                .set_execution_mode(ExecutionMode::GuideMe)
                        },
                    ),
                    segment_btn(
                        "mode-do",
                        "Do & explain",
                        app.config.execution_mode == ExecutionMode::DoAndExplain,
                        |ws| {
                            ws.shared
                                .lock()
                                .unwrap()
                                .set_execution_mode(ExecutionMode::DoAndExplain)
                        },
                    ),
                ]))
                .child(
                    text(autonomy_caption)
                        .font(type_::LABEL)
                        .color(INK_SECONDARY),
                ),
        )
        .child(hardware_switch_row(
            "tog-live-voice",
            "Live Voice WebSockets",
            "PersonaPlex / Gemini Live",
            app.config.routing.live_voice_enabled,
            |ws| ws.shared.lock().unwrap().toggle_live_voice_enabled(),
        ))
        .child(hardware_switch_row(
            "tog-normal-llm",
            "Normal LLM & NOCA router",
            "FastReflex / Planner",
            app.config.routing.normal_llm_enabled,
            |ws| ws.shared.lock().unwrap().toggle_normal_llm_enabled(),
        ))
        .child(hardware_switch_row(
            "tog-local-whisper",
            "Local Whisper STT",
            "Offline AVX2 daemon",
            app.config.routing.local_whisper_enabled,
            |ws| ws.shared.lock().unwrap().toggle_local_whisper_enabled(),
        ))
        .child(hardware_switch_row(
            "tog-auto-diagram",
            "Auto editorial diagrams",
            "Live SVG schematics",
            app.config.routing.auto_diagram_analysis,
            |ws| ws.shared.lock().unwrap().toggle_auto_diagram(),
        ))
        .child(hardware_switch_row(
            "tog-screen-vision",
            "Screen Vision & UIA",
            "RAM-redacted capture",
            app.config.routing.screen_vision_enabled,
            |ws| ws.shared.lock().unwrap().toggle_screen_vision(),
        ))
        .child(
            row()
                .w_full()
                .justify_between()
                .center_y()
                .pt(2.0)
                .child(action_btn(
                    "toggle-overlay",
                    if app.overlay_visible {
                        "Hide floating pill"
                    } else {
                        "Show floating pill"
                    },
                    false,
                    false,
                    |ws| {
                        let mut a = ws.shared.lock().unwrap();
                        a.overlay_visible = !a.overlay_visible;
                        a.bump_rev();
                    },
                ))
                .child(action_btn(
                    "run-diag",
                    "Refresh telemetry",
                    false,
                    false,
                    |ws| ws.shared.lock().unwrap().run_live_diagnostics(),
                )),
        );

    col()
        .w_full()
        .gap(14.0)
        .child(hero_deck)
        .child(
            row()
                .w_full()
                .gap(14.0)
                .child(left_audio_bento)
                .child(right_autonomy_bento),
        )
        .child(render_diagram_panel(app))
}

fn render_settings_live_keys(ws: &WindowState, app: &SharedApp) -> El {
    let gem_count = app.models_for("gemini_live").len();
    let groq_count = app.models_for("groq_live").len();
    let oai_count = app.models_for("openai_live").len();

    let mut page = col()
        .w_full()
        .gap(14.0)
        // Master On/Off Switch for Entire Live Voice Models Section
        .child(surface_card(vec![row()
            .w_full()
            .justify_between()
            .center_y()
            .child(
                col()
                    .gap(2.0)
                    .child(
                        text("Live voice models section (Master ON/OFF)")
                            .font(type_::BODY)
                            .color(INK_PRIMARY),
                    )
                    .child(
                        text(if app.config.routing.live_voice_enabled {
                            "Enabled — uses PersonaPlex / Gemini Live / Groq Live when listening."
                        } else {
                            "Disabled — entire Live Voice section skipped; voice routes directly via Local Whisper -> Normal LLM."
                        })
                        .font(type_::LABEL)
                        .color(INK_MUTED),
                    ),
            )
            .child(toggle_pill(
                "tog-live-section-master",
                "Live Voice Section",
                app.config.routing.live_voice_enabled,
                |ws| ws.shared.lock().unwrap().toggle_live_voice_enabled(),
            ))]));

    if !app.config.routing.live_voice_enabled {
        return page;
    }

    page = page
        // Voice Engine Switcher
        .child(surface_card(vec![row()
            .w_full()
            .justify_between()
            .center_y()
            .child(
                col()
                    .gap(2.0)
                    .child(text("Real-time voice engine").font(type_::BODY).color(INK_PRIMARY))
                    .child(
                        text("Dedicated real-time audio keys, isolated from normal LLM keys.")
                            .font(type_::LABEL)
                            .color(INK_MUTED),
                    ),
            )
            .child(segmented_track(vec![
                segment_btn(
                    "voice-cpu",
                    "Groq + Kokoro CPU",
                    app.config.voice_mode == VoiceMode::CpuHybridKokoro,
                    |ws| {
                        ws.shared
                            .lock()
                            .unwrap()
                            .set_voice_mode(VoiceMode::CpuHybridKokoro)
                    },
                ),
                segment_btn(
                    "voice-gemini",
                    "Gemini Live WS",
                    app.config.voice_mode == VoiceMode::GeminiLiveFree,
                    |ws| {
                        ws.shared
                            .lock()
                            .unwrap()
                            .set_voice_mode(VoiceMode::GeminiLiveFree)
                    },
                ),
                segment_btn(
                    "voice-pp",
                    "PersonaPlex WS",
                    app.config.voice_mode == VoiceMode::PersonaPlexWs,
                    |ws| {
                        ws.shared
                            .lock()
                            .unwrap()
                            .set_voice_mode(VoiceMode::PersonaPlexWs)
                    },
                ),
            ]))]))
        // Dedicated Live Voice API Keys + Live Discovered Model Dropdowns
        .child(surface_card(vec![
            text("Live audio API keys & live model dropdowns")
                .font(type_::BODY)
                .color(INK_PRIMARY),
            row()
                .gap(14.0)
                .child(labeled_input(
                    "in-gemini-live-key",
                    "Gemini Live WS key (Separate from normal Gemini)",
                    Some(app.health_for("gemini_live")),
                    &ws.form.gemini_live_key,
                    440.0,
                    |ws| &mut ws.form.gemini_live_key,
                ))
                .child(select_dropdown_field(
                    "dd-gemini-live-model",
                    "Gemini Live audio model",
                    &app.config.live_models.gemini_live_model,
                    Some(format!("{gem_count} models")),
                    330.0,
                    ws.open_dropdown == Some(DropdownTarget::LiveGeminiModel),
                    DropdownTarget::LiveGeminiModel,
                )),
            row()
                .gap(14.0)
                .child(labeled_input(
                    "in-groq-live-key",
                    "Groq Live audio key (Separate STT key)",
                    Some(app.health_for("groq_live")),
                    &ws.form.groq_live_key,
                    440.0,
                    |ws| &mut ws.form.groq_live_key,
                ))
                .child(select_dropdown_field(
                    "dd-groq-live-model",
                    "Groq Live STT model",
                    &app.config.live_models.groq_live_model,
                    Some(format!("{groq_count} models")),
                    330.0,
                    ws.open_dropdown == Some(DropdownTarget::LiveGroqModel),
                    DropdownTarget::LiveGroqModel,
                )),
            row()
                .gap(14.0)
                .child(labeled_input(
                    "in-openai-rt-key",
                    "OpenAI Realtime WS key (Separate audio key)",
                    Some(app.health_for("openai_live")),
                    &ws.form.openai_live_key,
                    440.0,
                    |ws| &mut ws.form.openai_live_key,
                ))
                .child(select_dropdown_field(
                    "dd-openai-live-model",
                    "OpenAI Realtime model",
                    &app.config.live_models.openai_live_model,
                    Some(format!("{oai_count} models")),
                    330.0,
                    ws.open_dropdown == Some(DropdownTarget::LiveOpenAiModel),
                    DropdownTarget::LiveOpenAiModel,
                )),
        ]))
        // PersonaPlex Server (with live tunnel check badge + 18-voice dropdown) & Kokoro Dropdown
        .child(surface_card(vec![
            row()
                .gap(14.0)
                .child(labeled_input(
                    "in-pp-url",
                    "PersonaPlex WebSocket URL (Colab Cloudflare or WSL2)",
                    Some(app.health_for("personaplex")),
                    &ws.form.personaplex_url,
                    380.0,
                    |ws| &mut ws.form.personaplex_url,
                ))
                .child(select_dropdown_field(
                    "dd-pp-voice",
                    "PersonaPlex voice (.pt)",
                    &app.config.personaplex.voice_prompt,
                    Some("18 voices".into()),
                    195.0,
                    ws.open_dropdown == Some(DropdownTarget::PersonaPlexVoice),
                    DropdownTarget::PersonaPlexVoice,
                ))
                .child(select_dropdown_field(
                    "dd-kokoro-preset",
                    "Kokoro CPU voice",
                    &app.config.live_models.kokoro_preset,
                    None,
                    181.0,
                    ws.open_dropdown == Some(DropdownTarget::KokoroPreset),
                    DropdownTarget::KokoroPreset,
                )),
            row()
                .gap(10.0)
                .child(action_btn(
                    "save-live-btn",
                    "Save & verify live keys",
                    true,
                    false,
                    |ws| SharedApp::save_and_verify_live_keys(ws.shared.clone(), &mut ws.form),
                ))
                .child(action_btn(
                    "recheck-live-btn",
                    "Re-check live endpoints",
                    false,
                    false,
                    |ws| {
                        SharedApp::verify_all_configured(ws.shared.clone(), true);
                        let pp = ws.shared.lock().unwrap().config.personaplex.ws_url.clone();
                        SharedApp::spawn_verify_personaplex(ws.shared.clone(), pp);
                    },
                )),
        ]));
    page
}

fn render_role_dropdown_pair(
    ws: &WindowState,
    app: &SharedApp,
    role: ModelRole,
    role_title: &'static str,
    prov_key: &'static str,
    model_key: &'static str,
) -> (El, El) {
    let (prov, model) = app
        .config
        .roles
        .get(&role)
        .map(|r| (r.provider_id.clone(), r.model.clone()))
        .unwrap_or_else(|| ("gemini".into(), "gemini-2.5-flash-lite".into()));
    let model_count = app.models_for(&prov).len();

    let p_dd = select_dropdown_field(
        prov_key,
        role_title,
        &prov,
        None,
        145.0,
        ws.open_dropdown == Some(DropdownTarget::RoleProvider(role)),
        DropdownTarget::RoleProvider(role),
    );
    let m_dd = select_dropdown_field(
        model_key,
        "Model",
        &model,
        Some(format!("{model_count} avail")),
        226.0,
        ws.open_dropdown == Some(DropdownTarget::RoleModel(role)),
        DropdownTarget::RoleModel(role),
    );
    (p_dd, m_dd)
}

fn render_settings_models(ws: &WindowState, app: &SharedApp) -> El {
    let (screen_p, screen_m) = render_role_dropdown_pair(
        ws, app, ModelRole::Screen, "Screen provider", "dd-screen-prov", "dd-screen-mod",
    );
    let (vis_p, vis_m) = render_role_dropdown_pair(
        ws,
        app,
        ModelRole::Visualizer,
        "Visualizer provider",
        "dd-vis-prov",
        "dd-vis-mod",
    );
    let (plan_p, plan_m) = render_role_dropdown_pair(
        ws,
        app,
        ModelRole::Planner,
        "Planner provider",
        "dd-plan-prov",
        "dd-plan-mod",
    );
    let (exec_p, exec_m) = render_role_dropdown_pair(
        ws,
        app,
        ModelRole::Executor,
        "Executor provider",
        "dd-exec-prov",
        "dd-exec-mod",
    );
    let (ass_p, ass_m) = render_role_dropdown_pair(
        ws,
        app,
        ModelRole::Assessor,
        "Assessor provider",
        "dd-ass-prov",
        "dd-ass-mod",
    );

    col()
        .w_full()
        .gap(14.0)
        // Normal LLM / Vision Provider API Keys (Separate from Live Voice Keys)
        .child(surface_card(vec![
            col()
                .gap(2.0)
                .child(
                    text("Normal LLM & vision API keys (Separate from Live Voice keys)")
                        .font(type_::BODY)
                        .color(INK_PRIMARY),
                )
                .child(
                    text("Model lists include discovered models and Gemini shortcuts. Access depends on your key.")
                        .font(type_::LABEL)
                        .color(INK_MUTED),
                ),
            row()
                .gap(14.0)
                .child(labeled_input(
                    "in-openai-key",
                    "OpenAI API key",
                    Some(app.health_for("openai")),
                    &ws.form.openai_key,
                    252.0,
                    |ws| &mut ws.form.openai_key,
                ))
                .child(labeled_input(
                    "in-anthropic-key",
                    "Anthropic Claude key",
                    Some(app.health_for("anthropic")),
                    &ws.form.anthropic_key,
                    252.0,
                    |ws| &mut ws.form.anthropic_key,
                ))
                .child(labeled_input(
                    "in-gemini-llm-key",
                    "Google Gemini LLM key",
                    Some(app.health_for("gemini")),
                    &ws.form.gemini_llm_key,
                    252.0,
                    |ws| &mut ws.form.gemini_llm_key,
                )),
            row()
                .gap(14.0)
                .child(labeled_input(
                    "in-groq-llm-key",
                    "Groq LLM key",
                    Some(app.health_for("groq")),
                    &ws.form.groq_llm_key,
                    252.0,
                    |ws| &mut ws.form.groq_llm_key,
                ))
                .child(labeled_input(
                    "in-openrouter-key",
                    "OpenRouter key (:free & paid)",
                    Some(app.health_for("openrouter")),
                    &ws.form.openrouter_key,
                    252.0,
                    |ws| &mut ws.form.openrouter_key,
                ))
                .child(labeled_input(
                    "in-ollama-url",
                    "Local Ollama / Qwen-Omni URL",
                    Some(app.health_for("ollama")),
                    &ws.form.ollama_url,
                    252.0,
                    |ws| &mut ws.form.ollama_url,
                )),
            row()
                .gap(14.0)
                .child(
                    row()
                        .w(385.0)
                        .px(12.0)
                        .py(9.0)
                        .radius(7.0)
                        .fill(TRACK_BG)
                        .border(1.0, BORDER_SUBTLE)
                        .justify_between()
                        .center_y()
                        .child(
                            col()
                                .gap(2.0)
                                .child(
                                    text("Antigravity CLI (agy) · Zero API key")
                                        .font(type_::LABEL)
                                        .color(INK_PRIMARY),
                                )
                                .child(
                                    text("Uses signed-in Gemini 4 Hydrogen / Carbon / Neon")
                                        .font(type_::LABEL)
                                        .color(INK_MUTED),
                                ),
                        )
                        .child(health_badge(&app.health_for("antigravity"))),
                )
                .child(
                    row()
                        .w(385.0)
                        .px(12.0)
                        .py(9.0)
                        .radius(7.0)
                        .fill(TRACK_BG)
                        .border(1.0, BORDER_SUBTLE)
                        .justify_between()
                        .center_y()
                        .child(
                            col()
                                .gap(2.0)
                                .child(
                                    text("OpenCode CLI (opencode) · Zero API key")
                                        .font(type_::LABEL)
                                        .color(INK_PRIMARY),
                                )
                                .child(
                                    text("Auto-discovers all `opencode models`")
                                        .font(type_::LABEL)
                                        .color(INK_MUTED),
                                ),
                        )
                        .child(health_badge(&app.health_for("opencode"))),
                ),
            row()
                .gap(10.0)
                .child(action_btn(
                    "save-models-btn",
                    "Save & verify API keys",
                    true,
                    false,
                    |ws| SharedApp::save_and_verify_llm_keys(ws.shared.clone(), &mut ws.form),
                ))
                .child(action_btn(
                    "refresh-models-btn",
                    "Refresh live models",
                    false,
                    false,
                    |ws| SharedApp::verify_all_configured(ws.shared.clone(), false),
                )),
        ]))
        // Role-Based Provider & Model Select Dropdowns
        .child(surface_card(vec![
            row()
                .w_full()
                .justify_between()
                .center_y()
                .child(
                    col()
                        .gap(2.0)
                        .child(
                            text("Role-based provider & model select dropdowns")
                                .font(type_::BODY)
                                .color(INK_PRIMARY),
                        )
                        .child(
                            text("Screen controls screenshots and follow-up checks. Choose a vision model. Changes auto-save.")
                                .font(type_::LABEL)
                                .color(INK_MUTED),
                        ),
                )
                .child(
                    row()
                        .gap(8.0)
                        .child(action_btn(
                            "save-roles-btn",
                            "Save choices",
                            true,
                            false,
                            |ws| {
                                let mut a = ws.shared.lock().unwrap();
                                a.save_config();
                                a.status_banner =
                                    "Saved role-based provider & model choices to config.toml."
                                        .into();
                            },
                        ))
                        .child(action_btn(
                            "preset-free-btn",
                            "Free preset",
                            false,
                            false,
                            |ws| ws.shared.lock().unwrap().set_profile(InstallProfile::ZeroGpuFree),
                        ))
                        .child(action_btn(
                            "preset-pro-btn",
                            "Pro preset",
                            false,
                            false,
                            |ws| {
                                ws.shared
                                    .lock()
                                    .unwrap()
                                    .set_profile(InstallProfile::ProGpuPersonaPlex)
                            },
                        )),
                ),
            row().gap(12.0).child(screen_p).child(screen_m),
            row()
                .gap(12.0)
                .child(vis_p)
                .child(vis_m)
                .child(plan_p)
                .child(plan_m),
            row()
                .gap(12.0)
                .child(exec_p)
                .child(exec_m)
                .child(ass_p)
                .child(ass_m),
        ]))
}

/// Draggable floating Dynamic-Island Chat & Voice HUD (smooth GPU VSync hover morph, zero diagram clutter;
/// visual topic explanations automatically launch/update the Live SVG Canvas window).
fn render_overlay_hud(ws: &WindowState, app: &SharedApp) -> El {
    let expanded = (app.overlay_hovered || app.overlay_chat_pinned) && !app.overlay_dragging;
    let show_spectrogram =
        !expanded && (app.speech_active || (app.mic_active && app.mic_level > 0.04));

    let dot_color = if app.speech_active || app.mic_active {
        EMERALD
    } else if app.overlay_dragging || app.overlay_chat_pinned {
        AMBER
    } else {
        AMBER.alpha(0.88)
    };

    let (shell_w, shell_h, shell_radius) = if expanded {
        (436.0, 304.0, 14.0)
    } else if show_spectrogram {
        (144.0, 30.0, 15.0)
    } else {
        (96.0, 28.0, 14.0)
    };

    let (ax, ay) = app.overlay_anchor;
    let sw = app.screen_logical_size.0.max(shell_w + 16.0);
    let left = (ax - shell_w * 0.5)
        .max(8.0)
        .min((sw - shell_w - 8.0).max(8.0));
    let top = ay.max(4.0);

    // 1. Collapsed Pill / Live Voice Spectrogram layer (stays mounted so opacity & glide animate smoothly)
    let pill_inner = if show_spectrogram {
        let mut spec = row().center().gap(4.0).px(10.0);
        spec = spec
            .child(icon(&RAVEN_MARK_WAVE, 16.0))
            .child(el().w(3.0));
        for (i, &band) in app.mic_bands.iter().enumerate() {
            let h = (4.0 + band * 15.0).clamp(4.0, 19.0);
            let bar_color = if band > 0.65 { AMBER } else { EMERALD };
            spec = spec.child(
                el().key(format!("spec-bar-{i}"))
                    .size(3.5, h)
                    .radius(2.0)
                    .fill(bar_color)
                    .frame_motion(Curve::tween(0.09, Easing::EASE_OUT))
                    .motion(motion::SNAPPY),
            );
        }
        spec
    } else {
        row()
            .center()
            .gap(6.0)
            .child(icon(active_raven_icon(app), 15.0))
            .child(
                el().size(26.0, 3.0)
                    .radius(1.5)
                    .fill(INK_SECONDARY.alpha(0.78)),
            )
            .child(el().size(6.0, 6.0).radius(3.0).fill(dot_color))
    };

    let pill_layer = el()
        .key("overlay-pill-layer")
        .size(
            if expanded { 0.0 } else { shell_w },
            if expanded { 0.0 } else { shell_h },
        )
        .pin(Some(0.0), Some(0.0), None, None)
        .center()
        .opacity(if expanded { 0.0 } else { 1.0 })
        .opacity_motion(Curve::tween(0.15, Easing::EASE_OUT))
        .offset(0.0, if expanded { -6.0 } else { 0.0 })
        .offset_motion(Curve::tween(0.18, Easing::EASE_OUT))
        .motion(motion::SNAPPY)
        .child(if expanded { el() } else { pill_inner });

    // 2. Expanded Chat & Voice HUD stage (stays mounted so hover-in smoothly fades & glides into place!)
    let mut chat_stage = col()
        .key("overlay-chat-stage")
        .w_full()
        .h_full()
        .clip_x()
        .padding(if expanded { 13.0 } else { 0.0 })
        .gap(8.0)
        .opacity(if expanded { 1.0 } else { 0.0 })
        .opacity_motion(Curve::tween(0.20, Easing::EASE_OUT))
        .offset(0.0, if expanded { 0.0 } else { -12.0 })
        .offset_motion(Curve::tween(0.22, Easing::EASE_OUT))
        .motion(motion::SNAPPY);

    if expanded {
        let overlay_chip_btn = |key: &'static str,
                                lbl: &'static str,
                                fg: Color,
                                bg: Color,
                                border_c: Color,
                                hover_bg: Color,
                                on_click: fn(&mut WindowState)| {
            el().key(key)
                .role("button")
                .label(lbl)
                .focusable(true)
                .px(8.0)
                .py(3.5)
                .radius(6.0)
                .continuous_corners()
                .fill(bg)
                .border(1.0, border_c)
                .hover_fill(hover_bg)
                .press_scale(0.95)
                .press_motion(press_curve_in(), press_curve_out())
                .press_scale_snap_reduced_motion(true)
                .motion(motion::SNAPPY)
                .on_press(on_click)
                .child(text(lbl).font(type_::LABEL).color(fg))
        };

        // Top Header Bar: Brand + Quick Mic + Live SVG + Clear + End task
        let header_row = row()
            .w_full()
            .justify_between()
            .center_y()
            .child(
                row()
                    .center_y()
                    .gap(7.0)
                    .child(icon(active_raven_icon(app), 17.0))
                    .child(text("R.A.V.E.N").font(type_::LABEL).color(INK_PRIMARY))
                    .child(el().size(6.0, 6.0).radius(3.0).fill(dot_color)),
            )
            .child(
                row()
                    .center_y()
                    .gap(5.0)
                    .child(overlay_chip_btn(
                        "overlay-toggle-mic",
                        if app.mic_active { "Mic ON" } else { "Mic" },
                        if app.mic_active { EMERALD } else { INK_SECONDARY },
                        if app.mic_active {
                            EMERALD.alpha(0.14)
                        } else {
                            TRACK_BG
                        },
                        if app.mic_active {
                            EMERALD.alpha(0.55)
                        } else {
                            BORDER_STRONG
                        },
                        if app.mic_active {
                            EMERALD.alpha(0.25)
                        } else {
                            ELEVATED
                        },
                        |ws: &mut WindowState| {
                            SharedApp::toggle_mic(ws.shared.clone());
                        },
                    ))
                    .child(overlay_chip_btn(
                        "overlay-open-svg",
                        "Live SVG",
                        AMBER,
                        AMBER.alpha(0.14),
                        AMBER.alpha(0.55),
                        AMBER.alpha(0.26),
                        |ws: &mut WindowState| {
                            ws.shared.lock().unwrap().open_live_svg_canvas();
                        },
                    ))
                    .child(overlay_chip_btn(
                        "overlay-clear-reply",
                        "Clear",
                        INK_SECONDARY,
                        TRACK_BG,
                        BORDER_STRONG,
                        ELEVATED,
                        |ws: &mut WindowState| {
                            let mut a = ws.shared.lock().unwrap();
                            a.chat_feed.clear();
                            a.clear_overlay_reply();
                        },
                    ))
                    .child(overlay_chip_btn(
                        "overlay-end-task",
                        "End task",
                        Color {
                            r: 0.99,
                            g: 0.65,
                            b: 0.65,
                            a: 1.0,
                        },
                        CRIMSON.alpha(0.14),
                        CRIMSON.alpha(0.45),
                        CRIMSON.alpha(0.28),
                        |ws: &mut WindowState| {
                            ws.shared.lock().unwrap().shutdown_all();
                            std::process::exit(0);
                        },
                    )),
            );

        // Compact single-row telemetry & mode strip (replaces tall metric boxes + diagram clutter)
        let mode_lbl = match app.config.execution_mode {
            ExecutionMode::ExplainOnly => "Explain",
            ExecutionMode::GuideMe => "Guide",
            ExecutionMode::DoAndExplain => "Do & explain",
            ExecutionMode::DryRun => "Dry run",
        };
        let mut telem_strip = row()
            .w_full()
            .justify_between()
            .center_y()
            .px(10.0)
            .py(5.0)
            .radius(7.0)
            .continuous_corners()
            .fill(TRACK_BG)
            .border(1.0, BORDER_SUBTLE);

        let mut left_stats = row().center_y().gap(10.0);
        for m in app.scene.metrics.iter().take(2) {
            let short_k = if m.label.to_lowercase().contains("cpu") {
                "CPU"
            } else {
                "RAM"
            };
            let fill_c = if m.percent > 85.0 {
                CRIMSON
            } else if m.percent > 65.0 {
                AMBER
            } else {
                EMERALD
            };
            let bar_w = (m.percent * 0.44).clamp(4.0, 44.0);
            left_stats = left_stats.child(
                row()
                    .center_y()
                    .gap(5.0)
                    .child(text(short_k).font(type_::LABEL).color(INK_MUTED))
                    .child(text(&m.detail).font(type_::LABEL).color(INK_PRIMARY))
                    .child(
                        el().size(44.0, 4.0)
                            .radius(2.0)
                            .clip_x()
                            .fill(BORDER_SUBTLE)
                            .child(el().size(bar_w, 4.0).radius(2.0).fill(fill_c)),
                    ),
            );
        }
        if app.scene.metrics.is_empty() {
            left_stats = left_stats.child(
                text(truncate_ui(&app.status_banner, 36))
                    .font(type_::LABEL)
                    .color(INK_SECONDARY),
            );
        }
        telem_strip = telem_strip.child(left_stats).child(
            text(format!("Mode · {mode_lbl}"))
                .font(type_::LABEL)
                .color(COPPER),
        );

        // Live Scrollable Chat Feed (recent User & R.A.V.E.N turns)
        let mut feed_col = col().w_full().min_w(0.0).clip_x().gap(6.0);
        if app.chat_feed.is_empty() {
            let hint_msg = app
                .overlay_reply
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("Chat below or toggle Mic. Topic explanations open automatically in the Live SVG Canvas.");
            let mut empty_card = col()
                .w_full()
                .min_w(0.0)
                .clip_x()
                .gap(3.0)
                .px(10.0)
                .py(8.0)
                .radius(8.0)
                .continuous_corners()
                .fill(TRACK_BG)
                .border(1.0, BORDER_SUBTLE);
            for line in wrap_reply_lines(hint_msg, 46, 4) {
                empty_card =
                    empty_card.child(text(line).font(type_::LABEL).color(INK_SECONDARY));
            }
            feed_col = feed_col.child(empty_card);
        } else {
            let start_idx = app.chat_feed.len().saturating_sub(6);
            for (i, (is_user, msg)) in app.chat_feed[start_idx..].iter().enumerate() {
                let wrapped = wrap_reply_lines(msg, 45, 5);
                if wrapped.is_empty() {
                    continue;
                }
                let mut bubble = col()
                    .key(format!("ov-chat-msg-{i}"))
                    .w_full()
                    .min_w(0.0)
                    .clip_x()
                    .gap(2.0)
                    .px(10.0)
                    .py(7.0)
                    .radius(8.0)
                    .continuous_corners()
                    .fill(if *is_user { ELEVATED } else { TRACK_BG })
                    .border(
                        1.0,
                        if *is_user {
                            BORDER_STRONG
                        } else {
                            COPPER.alpha(0.45)
                        },
                    )
                    .child(
                        text(if *is_user { "YOU" } else { "R.A.V.E.N" })
                            .font(type_::LABEL)
                            .color(if *is_user { AMBER } else { EMERALD }),
                    );
                for line in wrapped {
                    bubble = bubble.child(text(line).font(type_::LABEL).color(INK_PRIMARY));
                }
                feed_col = feed_col.child(bubble);
            }
        }

        let scroll_feed = feed_col
            .scroll(ScrollSpec { stick_bottom: true })
            .grow(1.0)
            .min_h(0.0);

        // Docked Interactive Chat Input Bar
        let chat_bar = row()
            .w_full()
            .center_y()
            .gap(7.0)
            .px(10.0)
            .py(5.0)
            .radius(9.0)
            .continuous_corners()
            .fill(TRACK_BG)
            .border(
                1.0,
                if app.overlay_chat_pinned {
                    AMBER.alpha(0.75)
                } else {
                    BORDER_STRONG
                },
            )
            .child(text("›").font(type_::BODY).color(AMBER))
            .child(
                el().grow(1.0).min_w(0.0).clip_x().child(
                    text_input(&ws.form.command_input, TextStyle::new(13.0, 400.0))
                        .key("overlay-chat-input")
                        .label("Chat with R.A.V.E.N or ask to explain a topic")
                        .w_full()
                        .h(28.0)
                        .px(4.0)
                        .py(4.0)
                        .radius(5.0)
                        .fill(Color::TRANSPARENT)
                        .border(1.0, Color::TRANSPARENT)
                        .on_edit(|ws: &mut WindowState| &mut ws.form.command_input),
                ),
            )
            .child(
                el().key("overlay-chat-send")
                    .role("button")
                    .label("Send chat message")
                    .focusable(true)
                    .px(11.0)
                    .py(5.5)
                    .radius(6.0)
                    .continuous_corners()
                    .fill(AMBER)
                    .border(1.0, COPPER)
                    .hover_fill(Color {
                        r: 0.93,
                        g: 0.72,
                        b: 0.22,
                        a: 1.0,
                    })
                    .press_scale(0.95)
                    .press_motion(press_curve_in(), press_curve_out())
                    .press_scale_snap_reduced_motion(true)
                    .motion(motion::SNAPPY)
                    .on_press(|ws: &mut WindowState| {
                        SharedApp::submit_text_command(ws.shared.clone(), &mut ws.form);
                    })
                    .child(text("Send").font(type_::LABEL).color(rgb(0x0A0B0D))),
            );

        chat_stage = chat_stage
            .child(header_row)
            .child(telem_strip)
            .child(scroll_feed)
            .child(chat_bar);
    }

    let hud_shell = el()
        .key("overlay-hud-shell")
        .size(shell_w, shell_h)
        .pin(Some(left), Some(top), None, None)
        .radius(shell_radius)
        .continuous_corners()
        .clip_x()
        .fill(if expanded {
            SURFACE.alpha(0.97)
        } else {
            SIDEBAR_BG.alpha(0.95)
        })
        .border(
            1.0,
            if app.overlay_chat_pinned || app.overlay_dragging {
                AMBER.alpha(0.82)
            } else if expanded {
                COPPER.alpha(0.58)
            } else if show_spectrogram {
                AMBER.alpha(0.75)
            } else {
                BORDER_STRONG
            },
        )
        .frame_motion(Curve::tween(0.22, Easing::EASE_OUT))
        .motion(motion::SNAPPY)
        .child(chat_stage)
        .child(pill_layer);

    let mut root = el().w_full().h_full().child(hud_shell);

    if !expanded {
        if let Some(reply) = app.overlay_reply.as_ref().filter(|s| !s.trim().is_empty()) {
            let wrapped = wrap_reply_lines(reply, 42, 4);
            if !wrapped.is_empty() {
                let (bubble_x, bubble_y, bubble_w) =
                    collapsed_reply_bubble_box(ax, top, app.screen_logical_size);
                let mut text_col = col().grow(1.0).gap(2.5);
                for line in wrapped {
                    text_col =
                        text_col.child(text(line).font(type_::LABEL).color(INK_PRIMARY));
                }
                let dismiss_btn = el()
                    .key("overlay-dismiss-bubble")
                    .role("button")
                    .label("Dismiss reply bubble")
                    .focusable(true)
                    .size(20.0, 20.0)
                    .radius(5.0)
                    .center()
                    .fill(TRACK_BG)
                    .border(1.0, BORDER_SUBTLE)
                    .hover_fill(ELEVATED)
                    .on_press(|ws: &mut WindowState| {
                        ws.shared.lock().unwrap().clear_overlay_reply();
                    })
                    .child(text("×").font(type_::LABEL).color(INK_SECONDARY));

                let bubble = row()
                    .key("overlay-reply-bubble")
                    .w(bubble_w)
                    .px(11.0)
                    .py(9.0)
                    .gap(8.0)
                    .radius(10.0)
                    .continuous_corners()
                    .fill(SURFACE.alpha(0.96))
                    .border(1.0, COPPER.alpha(0.55))
                    .child(text_col)
                    .child(dismiss_btn)
                    .pin(Some(bubble_x), Some(bubble_y), None, None);
                root = root.child(bubble);
            }
        }
    }

    // Freefall-style glowing AI virtual mouse cursor (click-through, capture-excluded)
    if let Some(ref cur) = app.agent_cursor {
        let (sw, sh) = app.screen_logical_size;
        let cx = (cur.nx * sw).clamp(16.0, (sw - 120.0).max(16.0));
        let cy = (cur.ny * sh).clamp(16.0, (sh - 40.0).max(16.0));
        let ring_c = if cur.clicking { EMERALD } else { AMBER };
        let ring_size = if cur.clicking { 30.0 } else { 22.0 };
        let dot_offset = (ring_size - 8.0) * 0.5;

        let cursor_el = row()
            .key("agent-virtual-cursor")
            .center_y()
            .gap(6.0)
            .motion(motion::SNAPPY)
            .child(
                el().size(ring_size, ring_size)
                    .radius(ring_size * 0.5)
                    .fill(ring_c.alpha(if cur.clicking { 0.28 } else { 0.14 }))
                    .border(2.0, ring_c)
                    .child(
                        el().size(8.0, 8.0)
                            .radius(4.0)
                            .fill(ring_c)
                            .pin(Some(dot_offset), Some(dot_offset), None, None),
                    ),
            )
            .child(
                el().px(8.0)
                    .py(3.0)
                    .radius(6.0)
                    .fill(SIDEBAR_BG.alpha(0.95))
                    .border(1.0, ring_c.alpha(0.85))
                    .child(
                        text(format!("R.A.V.E.N · {}", cur.label))
                            .font(type_::LABEL)
                            .color(INK_PRIMARY),
                    ),
            );

        root = root.child(
            cursor_el.pin(
                Some((cx - ring_size * 0.5).max(4.0)),
                Some((cy - ring_size * 0.5).max(4.0)),
                None,
                None,
            ),
        );
    }

    root
}

fn render_logs_modal(app: &SharedApp) -> El {
    let (err_cnt, warn_cnt) = app.error_warn_counts();

    let mut list = col()
        .w_full()
        .h(376.0)
        .gap(6.0)
        .scroll(ScrollSpec { stick_bottom: true });

    if app.logs.is_empty() {
        list = list.child(
            text("No logs recorded yet.")
                .font(type_::LABEL)
                .color(INK_MUTED),
        );
    } else {
        for (i, entry) in app.logs.iter().enumerate() {
            let (lvl_txt, lvl_c) = match entry.level {
                LogLevel::Error => ("ERR", CRIMSON),
                LogLevel::Warn => ("WARN", AMBER),
                LogLevel::Info => ("INFO", EMERALD),
            };
            // Wrap long messages into <= 88-char lines so full error details are always readable
            let chars: Vec<char> = entry.message.chars().collect();
            let mut msg_col = col().grow(1.0).gap(2.0);
            for chunk in chars.chunks(88) {
                let line: String = chunk.iter().collect();
                msg_col = msg_col.child(text(line).font(type_::LABEL).color(INK_PRIMARY));
            }

            list = list.child(
                row()
                    .key(format!("log-row-{i}"))
                    .w_full()
                    .px(10.0)
                    .py(7.0)
                    .gap(8.0)
                    .radius(6.0)
                    .fill(if entry.level == LogLevel::Error {
                        CRIMSON.alpha(0.08)
                    } else if entry.level == LogLevel::Warn {
                        AMBER.alpha(0.07)
                    } else {
                        TRACK_BG
                    })
                    .border(
                        1.0,
                        if entry.level == LogLevel::Error {
                            CRIMSON.alpha(0.35)
                        } else if entry.level == LogLevel::Warn {
                            AMBER.alpha(0.30)
                        } else {
                            BORDER_SUBTLE
                        },
                    )
                    .child(text(&entry.timestamp).font(type_::LABEL).color(INK_MUTED))
                    .child(
                        el().px(6.0)
                            .py(1.0)
                            .radius(4.0)
                            .fill(lvl_c.alpha(0.18))
                            .child(text(lvl_txt).font(type_::LABEL).color(lvl_c)),
                    )
                    .child(
                        text(format!("[{}]", entry.source))
                            .font(type_::LABEL)
                            .color(INK_SECONDARY),
                    )
                    .child(msg_col),
            );
        }
    }

    let panel = col()
        .w(780.0)
        .padding(16.0)
        .gap(12.0)
        .radius(12.0)
        .fill(SURFACE)
        .border(1.0, BORDER_STRONG)
        .child(
            row()
                .w_full()
                .justify_between()
                .center_y()
                .child(
                    row()
                        .center_y()
                        .gap(10.0)
                        .child(
                            text("Live Logs & Diagnostics")
                                .font(type_::BODY)
                                .color(INK_PRIMARY),
                        )
                        .child(status_pill(
                            format!("{err_cnt} errors"),
                            if err_cnt > 0 { CRIMSON } else { INK_MUTED },
                        ))
                        .child(status_pill(
                            format!("{warn_cnt} warnings"),
                            if warn_cnt > 0 { AMBER } else { INK_MUTED },
                        )),
                )
                .child(
                    row()
                        .gap(8.0)
                        .child(action_btn("logs-clear-btn", "Clear logs", false, false, |ws| {
                            ws.shared.lock().unwrap().clear_logs();
                        }))
                        .child(action_btn("logs-close-btn", "Close", true, false, |ws| {
                            ws.show_logs_modal = false;
                        })),
                ),
        )
        .child(el().w_full().h(1.0).fill(BORDER_SUBTLE))
        .child(list);

    el().key("logs-modal-backdrop")
        .w_full()
        .h_full()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(Color {
            r: 0.02,
            g: 0.03,
            b: 0.04,
            a: 0.78,
        })
        .center()
        .child(panel)
}

pub fn view(ws: &WindowState, _: &mut Cx<WindowState>) -> El {
    let app = ws.shared.lock().unwrap();

    if ws.is_overlay {
        if !app.overlay_visible {
            return el().w_full().h_full();
        }
        return render_overlay_hud(ws, &app);
    }

    // Fast path during opaque startup curtain (Stages 0..2): skip building the 2,000-node
    // dashboard underneath so every GPU VSync frame renders in <0.1ms!
    if app.is_startup_intro_active() && app.startup_stage < 3 {
        if let Some(intro) = render_kinetic_startup_overlay(&app) {
            return el().w_full().h_full().fill(CANVAS).child(intro);
        }
    }

    let (page_title, page_sub) = match ws.page {
        Page::Dashboard => (
            "Control deck",
            "Voice execution, screen grounding, NOCA safety guardrails, and live system schematics.",
        ),
        Page::SettingsLiveKeys => (
            "Live voice keys",
            "Dedicated real-time WebSocket audio keys, isolated from normal LLM & vision APIs.",
        ),
        Page::SettingsModels => (
            "Models & NOCA roles",
            "Verify provider keys live and assign fast reflex, vision, and planner models.",
        ),
    };

    let sidebar = col()
        .w(232.0)
        .h_full()
        .padding(16.0)
        .gap(16.0)
        .fill(SIDEBAR_BG)
        .child(
            row()
                .key("sidebar-brand-replay")
                .role("button")
                .label("Replay kinetic startup animation")
                .focusable(true)
                .center_y()
                .gap(11.0)
                .px(8.0)
                .py(7.0)
                .radius(10.0)
                .continuous_corners()
                .fill(TRACK_BG)
                .border(1.0, BORDER_SUBTLE)
                .hover_fill(ELEVATED)
                .hover_border(COPPER.alpha(0.55))
                .on_press(|ws: &mut WindowState| {
                    ws.shared.lock().unwrap().replay_startup_intro();
                })
                .child(
                    el().size(34.0, 34.0)
                        .radius(9.0)
                        .continuous_corners()
                        .fill(rgb(0x17191C))
                        .border(1.0, COPPER.alpha(0.60))
                        .center()
                        .child(icon(active_raven_icon(&app), 25.0)),
                )
                .child(
                    col()
                        .gap(1.0)
                        .child(text("R.A.V.E.N").font(type_::TITLE).color(INK_PRIMARY))
                        .child(text("Voice & Screen Agent").font(type_::LABEL).color(INK_MUTED)),
                ),
        )
        .child(el().w_full().h(1.0).fill(BORDER_SUBTLE))
        .child(
            col()
                .gap(5.0)
                .child(nav_item(
                    "nav-dashboard",
                    "Control deck",
                    "Voice, autonomy & vitals",
                    ws.page == Page::Dashboard,
                    Page::Dashboard,
                ))
                .child(nav_item(
                    "nav-live-keys",
                    "Live voice keys",
                    "Realtime WebSocket audio",
                    ws.page == Page::SettingsLiveKeys,
                    Page::SettingsLiveKeys,
                ))
                .child(nav_item(
                    "nav-llm-models",
                    "Models & NOCA roles",
                    "API keys & role routing",
                    ws.page == Page::SettingsModels,
                    Page::SettingsModels,
                )),
        )
        .child(el().grow(1.0))
        .child(
            col()
                .padding(12.0)
                .gap(7.0)
                .radius(10.0)
                .continuous_corners()
                .fill(TRACK_BG)
                .border(1.0, BORDER_SUBTLE)
                .child(
                    row()
                        .w_full()
                        .justify_between()
                        .center_y()
                        .child(text("Autonomy").font(type_::LABEL).color(INK_MUTED))
                        .child(
                            row()
                                .center_y()
                                .gap(5.0)
                                .child(
                                    el().size(6.0, 6.0).radius(3.0).fill(
                                        if app.config.execution_mode == ExecutionMode::DoAndExplain {
                                            AMBER
                                        } else {
                                            INK_MUTED
                                        },
                                    ),
                                )
                                .child(
                                    text(match app.config.execution_mode {
                                        ExecutionMode::DoAndExplain => "Armed",
                                        ExecutionMode::GuideMe => "Guide",
                                        _ => "Read-only",
                                    })
                                    .font(type_::LABEL)
                                    .color(INK_PRIMARY),
                                ),
                        ),
                )
                .child(
                    row()
                        .w_full()
                        .justify_between()
                        .child(text("Profile").font(type_::LABEL).color(INK_MUTED))
                        .child(
                            text(profile_label(app.config.profile))
                                .font(type_::LABEL)
                                .color(INK_PRIMARY),
                        ),
                )
                .child(
                    row()
                        .w_full()
                        .justify_between()
                        .child(text("Audio inputs").font(type_::LABEL).color(INK_MUTED))
                        .child(
                            text(format!("{} ready", app.mic_devices.len()))
                                .font(type_::LABEL)
                                .color(INK_PRIMARY),
                        ),
                )
                .child(
                    row()
                        .w_full()
                        .justify_between()
                        .child(text("System RAM").font(type_::LABEL).color(INK_MUTED))
                        .child(
                            text(format!("{:.1} GB", app.hw.total_ram_gb))
                                .font(type_::LABEL)
                                .color(INK_PRIMARY),
                        ),
                ),
        );

    let content = match ws.page {
        Page::Dashboard => render_dashboard(ws, &app),
        Page::SettingsLiveKeys => render_settings_live_keys(ws, &app),
        Page::SettingsModels => render_settings_models(ws, &app),
    };

    let mut main_pane = col()
        .grow(1.0)
        .h_full()
        .fill(CANVAS)
        .child(
            col()
                .grow(1.0)
                .w_full()
                .px(28.0)
                .py(20.0)
                .gap(14.0)
                .child(
                    row()
                        .w_full()
                        .justify_between()
                        .center_y()
                        .child(
                            col()
                                .gap(2.0)
                                .child(text(page_title).font(type_::TITLE).color(INK_PRIMARY))
                                .child(text(page_sub).font(type_::LABEL).color(INK_MUTED)),
                        )
                        .child(action_btn("kill-switch", "Stop agent", false, true, |ws| {
                            ws.shared.lock().unwrap().emergency_stop();
                        })),
                )
                .child(
                    col()
                        .w_full()
                        .grow(1.0)
                        .scroll(ScrollSpec {
                            stick_bottom: false,
                        })
                        .child(content),
                ),
        )
        .child(
            row()
                .key("clickable-status-bar")
                .role("button")
                .label("Open live logs and diagnostics")
                .focusable(true)
                .w_full()
                .h(34.0)
                .px(28.0)
                .justify_between()
                .center_y()
                .fill(SIDEBAR_BG)
                .hover_fill(ELEVATED)
                .border(1.0, BORDER_SUBTLE)
                .on_press(|ws: &mut WindowState| {
                    ws.show_logs_modal = !ws.show_logs_modal;
                })
                .child(
                    row()
                        .center_y()
                        .gap(8.0)
                        .child(
                            el().size(6.0, 6.0)
                                .radius(3.0)
                                .fill(if app.error_warn_counts().0 > 0 {
                                    CRIMSON
                                } else if app.mic_active {
                                    EMERALD
                                } else {
                                    AMBER
                                }),
                        )
                        .child(
                            text(truncate_ui(&app.status_banner, 72))
                                .font(type_::LABEL)
                                .color(INK_SECONDARY),
                        ),
                )
                .child(
                    row()
                        .center_y()
                        .gap(10.0)
                        .child({
                            let (errs, warns) = app.error_warn_counts();
                            let (badge_lbl, badge_c) = if errs > 0 {
                                (format!("Logs ({}) · {} err", app.logs.len(), errs), CRIMSON)
                            } else if warns > 0 {
                                (format!("Logs ({}) · {} warn", app.logs.len(), warns), AMBER)
                            } else {
                                (format!("Logs ({})", app.logs.len()), INK_MUTED)
                            };
                            status_pill(badge_lbl, badge_c)
                        })
                        .child(
                            text(truncate_ui(app.hw.cpu_brand.trim(), 24))
                                .font(type_::LABEL)
                                .color(INK_MUTED),
                        ),
                ),
        );

    if ws.show_logs_modal {
        main_pane = main_pane.child(render_logs_modal(&app));
    }

    if let Some(target) = ws.open_dropdown {
        main_pane = main_pane.child(render_dropdown_modal(&app, target));
    }

    let mut root = row()
        .w_full()
        .h_full()
        .child(sidebar)
        .child(el().w(1.0).h_full().fill(BORDER_SUBTLE))
        .child(main_pane);

    if let Some(intro) = render_kinetic_startup_overlay(&app) {
        root = root.child(intro);
    }

    root
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrap_reply_lines_breaks_words_cleanly_and_caps_lines() {
        let lines = wrap_reply_lines("3 + 4 equals 7.", 40, 4);
        assert_eq!(lines, vec!["3 + 4 equals 7."]);

        let long = "R.A.V.E.N verified three accessible desktop controls on the active window and paused before an unlabeled icon button for safety.";
        let wrapped = wrap_reply_lines(long, 34, 4);
        assert!(wrapped.len() >= 3 && wrapped.len() <= 4);
        for l in &wrapped {
            assert!(l.chars().count() <= 35, "line exceeded column cap: {l}");
        }

        // Single unbroken token longer than max_cols still wraps deterministically without overflowing:
        let token = "A".repeat(90);
        let token_lines = wrap_reply_lines(&token, 30, 2);
        assert_eq!(token_lines.len(), 2);
        assert!(token_lines[1].ends_with('…'));
    }

    #[test]
    fn collapsed_reply_bubble_dodges_top_center_composer_and_clamps_to_screen() {
        // Default top-center anchor (x=640, top=10 on 1280x720) nudges right of center so top-center Spotlight/Skydive composer isn't covered:
        let (bx, by, bw) = collapsed_reply_bubble_box(640.0, 10.0, (1280.0, 720.0));
        assert_eq!(bw, 340.0);
        assert_eq!(by, 38.0);
        assert!(
            bx > 620.0,
            "Expected top-center reply bubble to nudge off-center, got bx={bx}"
        );
        assert!(bx + bw <= 1270.0);

        // Near left and right screen edges, bubble clamps cleanly inside [10..sw-10]:
        let (lx, _, _) = collapsed_reply_bubble_box(20.0, 120.0, (1280.0, 720.0));
        assert_eq!(lx, 10.0);
        let (rx, _, rw) = collapsed_reply_bubble_box(1265.0, 120.0, (1280.0, 720.0));
        assert_eq!(rx + rw, 1270.0);
    }
}
