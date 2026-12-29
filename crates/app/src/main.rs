#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod fallback;
mod taskbar;
mod speaker_filter;
mod neural;
mod engine;
mod live_canvas;
mod state;
mod ui;

use rune::{AppSpec, Tx, Waker, WindowHandle, WindowOptions, WindowSpec};
use state::{DropdownTarget, Page, SettingsForm, SharedApp, WindowState};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use voice_os_controllers::win32_overlay::{
    exclude_hwnd_from_capture, focus_overlay_window, is_left_mouse_down, logical_cursor_pos,
    primary_screen_logical_size, set_overlay_activatable,
};

static HEADLESS_SNAP: AtomicBool = AtomicBool::new(false);
static OVERLAY_WATCHER_STARTED: AtomicBool = AtomicBool::new(false);
static OVERLAY_WAKERS: std::sync::OnceLock<Mutex<Vec<Waker>>> = std::sync::OnceLock::new();
static OVERLAY_HWNDS: std::sync::OnceLock<Mutex<Vec<isize>>> = std::sync::OnceLock::new();

fn setup(ws: &mut WindowState, waker: Waker) {
    if HEADLESS_SNAP.load(Ordering::Relaxed) {
        return;
    }

    if !ws.is_overlay {
        SharedApp::start_deferred_boot_services(ws.shared.clone());
        let shared = ws.shared.clone();
        std::thread::spawn(move || {
            let mut last_rev = 0;
            let mut scheduled_seq = 0u64;
            loop {
                let (active, rev, stage, seq, dismissed) = {
                    let a = shared.lock().unwrap();
                    (
                        a.mic_active,
                        a.overlay_rev.load(Ordering::Acquire),
                        a.startup_stage,
                        a.startup_seq,
                        a.startup_dismissed,
                    )
                };

                // Drive the kinetic startup intro with ONLY 4 discrete commits total — Rune's GPU
                // tween/spring engine interpolates every VSync frame in hardware with 0 CPU rebuilds!
                if !dismissed && stage == 0 && seq != scheduled_seq {
                    scheduled_seq = seq;
                    let s_clone = shared.clone();
                    let w_clone = waker.clone();
                    std::thread::spawn(move || {
                        let steps: &[(u64, u8)] = &[(36, 1), (420, 2), (660, 3), (260, 4)];
                        for &(wait_ms, next_stage) in steps {
                            std::thread::sleep(std::time::Duration::from_millis(wait_ms));
                            let mut a = s_clone.lock().unwrap();
                            if a.startup_dismissed || a.startup_seq != seq {
                                return;
                            }
                            a.startup_stage = next_stage;
                            if next_stage >= 4 {
                                a.startup_dismissed = true;
                            }
                            drop(a);
                            w_clone();
                        }
                    });
                }

                if active || rev != last_rev {
                    last_rev = rev;
                    waker();
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
        });
        return;
    }

    // Register this overlay window's waker; spawn at most ONE 40 Hz watcher thread across all displays.
    let wakers = OVERLAY_WAKERS.get_or_init(|| Mutex::new(Vec::new()));
    if let Ok(mut list) = wakers.lock() {
        list.push(waker);
    }
    if OVERLAY_WATCHER_STARTED
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return;
    }

    // Center the pill cleanly on the user's logical display width at startup.
    let (sw, sh) = primary_screen_logical_size();
    {
        let mut app = ws.shared.lock().unwrap();
        app.overlay_anchor = (sw * 0.5, 10.0);
        app.screen_logical_size = (sw, sh);
    }

    let shared = ws.shared.clone();
    let overlays = ws.overlays.clone();
    std::thread::spawn(move || {
        let mut was_mouse_down = false;
        let mut click_through_active = true;
        let mut keyboard_active = false;
        loop {
            std::thread::sleep(std::time::Duration::from_millis(25)); // 40 Hz live watcher
            let mut changed = false;
            let mut want_click_through = true;
            let mut want_keyboard_focus_now = false;
            let mut want_activatable = false;
            {
                let mut app = shared.lock().unwrap();

                // 1. Live microphone RMS + 8-band voice spectrogram updates
                if app.mic_active {
                    let lvl = app.mic_telemetry.level();
                    let speech = app.mic_telemetry.is_speech();
                    let bands = app.mic_telemetry.bands();
                    if (lvl - app.mic_level).abs() > 0.008
                        || speech != app.speech_active
                        || bands
                            .iter()
                            .zip(app.mic_bands.iter())
                            .any(|(a, b)| (a - b).abs() > 0.02)
                    {
                        app.mic_level = lvl;
                        app.speech_active = speech;
                        app.mic_bands = bands;
                        changed = true;
                    }
                }

                // 2. Fade out virtual AI cursor & expired reply bubble TTL
                if let Some(ref cur) = app.agent_cursor {
                    if std::time::Instant::now() >= cur.visible_until {
                        app.agent_cursor = None;
                        changed = true;
                    }
                }
                if let Some(until) = app.overlay_reply_until {
                    if std::time::Instant::now() >= until {
                        app.overlay_reply = None;
                        app.overlay_reply_until = None;
                        changed = true;
                    }
                }

                // 3. Click-through hover auto-open/auto-close, chat input focus & live drag-anywhere
                if app.overlay_visible {
                    if let Some((cx, cy)) = logical_cursor_pos() {
                        let mouse_down = is_left_mouse_down();
                        let just_pressed = mouse_down && !was_mouse_down;
                        was_mouse_down = mouse_down;

                        let (ax, ay) = app.overlay_anchor;
                        let is_expanded =
                            (app.overlay_hovered || app.overlay_chat_pinned) && !app.overlay_dragging;
                        let (half_w, height) = if is_expanded {
                            (218.0, 304.0)
                        } else if app.speech_active {
                            (72.0, 30.0)
                        } else {
                            (48.0, 28.0)
                        };

                        let card_w = half_w * 2.0;
                        let card_left = (ax - half_w)
                            .max(8.0)
                            .min((sw - card_w - 8.0).max(8.0));
                        let card_right = card_left + card_w;
                        let top = ay.max(4.0);

                        let in_bounds = cx >= card_left
                            && cx <= card_right
                            && cy >= (top - 6.0)
                            && cy <= (top + height + 6.0);

                        // Top header bar (excluding right-side action buttons: Mic + Live SVG + Clear + End task) acts as drag handle
                        let in_header = cx >= card_left
                            && cx <= card_right
                            && cy >= (top - 6.0)
                            && cy <= (top + 38.0);
                        let over_action_btns = is_expanded
                            && cx >= (card_right - 256.0)
                            && in_header;
                        let in_drag_handle = in_header && !over_action_btns;

                        // Bottom chat input bar inside the expanded HUD (y = top + 240 .. top + 304)
                        let in_chat_bar = is_expanded
                            && cx >= card_left
                            && cx <= card_right
                            && cy >= (top + 236.0)
                            && cy <= (top + height + 4.0);

                        if just_pressed {
                            if in_chat_bar {
                                if !app.overlay_chat_pinned {
                                    app.overlay_chat_pinned = true;
                                    changed = true;
                                }
                                want_keyboard_focus_now = true;
                            } else if !in_bounds && app.overlay_chat_pinned {
                                app.overlay_chat_pinned = false;
                                changed = true;
                            }
                        }

                        // Hit-test the collapsed reply bubble's top-right `×` dismiss chip
                        let has_collapsed_bubble = !is_expanded
                            && !app.overlay_dragging
                            && app
                                .overlay_reply
                                .as_ref()
                                .is_some_and(|s| !s.trim().is_empty());
                        let over_bubble_close = if has_collapsed_bubble {
                            let (bx, by, bw) = ui::collapsed_reply_bubble_box(
                                ax,
                                top,
                                app.screen_logical_size,
                            );
                            cx >= (bx + bw - 34.0)
                                && cx <= (bx + bw + 4.0)
                                && cy >= (by - 2.0)
                                && cy <= (by + 30.0)
                        } else {
                            false
                        };

                        // Make the entire expanded chat HUD interactive (buttons, scroll, text_input),
                        // while staying click-through everywhere outside the HUD!
                        let over_interactive = (is_expanded && in_bounds)
                            || in_header
                            || over_bubble_close
                            || app.overlay_dragging
                            || app.overlay_chat_pinned;
                        want_click_through = !over_interactive;
                        want_activatable = app.overlay_chat_pinned || in_chat_bar;

                        if just_pressed && in_drag_handle {
                            app.overlay_dragging = true;
                            app.overlay_chat_pinned = false;
                            app.overlay_drag_offset = (cx - ax, cy - ay);
                            changed = true;
                        } else if !mouse_down && app.overlay_dragging {
                            app.overlay_dragging = false;
                            changed = true;
                        }

                        if app.overlay_dragging {
                            let new_x = (cx - app.overlay_drag_offset.0).clamp(60.0, sw - 60.0);
                            let new_y = (cy - app.overlay_drag_offset.1).clamp(4.0, sh - 40.0);
                            if (new_x - app.overlay_anchor.0).abs() > 0.5
                                || (new_y - app.overlay_anchor.1).abs() > 0.5
                            {
                                app.overlay_anchor = (new_x, new_y);
                                changed = true;
                            }
                            if app.overlay_hovered {
                                app.overlay_hovered = false;
                                changed = true;
                            }
                        } else if in_bounds != app.overlay_hovered {
                            app.overlay_hovered = in_bounds;
                            changed = true;
                        }
                    }
                }

                if changed {
                    app.bump_rev();
                }
            }

            if want_activatable != keyboard_active || want_keyboard_focus_now {
                if let Some(hwnds) = OVERLAY_HWNDS.get() {
                    if let Ok(list) = hwnds.lock() {
                        for &hwnd in list.iter() {
                            set_overlay_activatable(hwnd, want_activatable);
                            if want_keyboard_focus_now {
                                focus_overlay_window(hwnd);
                            }
                        }
                    }
                }
                keyboard_active = want_activatable;
            }

            if want_click_through != click_through_active {
                if let Ok(list) = overlays.lock() {
                    for w in list.iter() {
                        let _ = w.set_click_through(want_click_through);
                    }
                }
                click_through_active = want_click_through;
            }

            if changed {
                if let Some(wakers) = OVERLAY_WAKERS.get() {
                    if let Ok(list) = wakers.lock() {
                        for w in list.iter() {
                            w();
                        }
                    }
                }
            }
        }
    });
}

fn poll(ws: &mut WindowState, _t: f64, _tx: &mut Tx) -> bool {
    if ws.form.command_input.text.contains('\n') || ws.form.command_input.text.contains('\r') {
        let cleaned = ws
            .form
            .command_input
            .text
            .replace(['\r', '\n'], " ")
            .trim()
            .to_string();
        ws.form.command_input.text = cleaned;
        SharedApp::submit_text_command(ws.shared.clone(), &mut ws.form);
        return true;
    }
    let rev = ws.shared.lock().unwrap().overlay_rev.load(Ordering::Acquire);
    if rev != ws.last_seen_rev {
        ws.last_seen_rev = rev;
        return true;
    }
    false
}

fn dummy_init() -> WindowState {
    let shared = SharedApp::new();
    let form = SettingsForm::from_config(&shared.lock().unwrap().config);
    WindowState {
        is_overlay: false,
        page: Page::Dashboard,
        open_dropdown: None,
        show_logs_modal: false,
        last_seen_rev: 0,
        shared,
        form,
        overlays: Arc::new(Mutex::new(Vec::new())),
    }
}

fn build_spec(title: &'static str) -> AppSpec<WindowState> {
    AppSpec {
        setup: Some(setup),
        poll: Some(poll),
        scenes: &[
            ("dashboard", |ws| ws.page = Page::Dashboard),
            ("live-keys", |ws| ws.page = Page::SettingsLiveKeys),
            ("models", |ws| ws.page = Page::SettingsModels),
            ("models-dropdown", |ws| {
                ws.page = Page::SettingsModels;
                ws.open_dropdown =
                    Some(DropdownTarget::RoleModel(voice_os_core::ModelRole::Visualizer));
            }),
            ("overlay-pill", |ws| {
                ws.is_overlay = true;
                let mut a = ws.shared.lock().unwrap();
                a.overlay_anchor = (560.0, 10.0);
                a.overlay_hovered = false;
                a.speech_active = false;
            }),
            ("overlay-spectrogram", |ws| {
                ws.is_overlay = true;
                let mut a = ws.shared.lock().unwrap();
                a.overlay_anchor = (560.0, 10.0);
                a.overlay_hovered = false;
                a.mic_active = true;
                a.speech_active = true;
                a.mic_bands = [0.35, 0.72, 0.95, 0.60, 0.88, 1.0, 0.65, 0.30];
            }),
            ("overlay-hover", |ws| {
                ws.is_overlay = true;
                let mut a = ws.shared.lock().unwrap();
                a.overlay_anchor = (560.0, 10.0);
                a.overlay_hovered = true;
                a.speech_active = false;
            }),
        ],
        ..AppSpec::new(title, (1120.0, 740.0), dummy_init, ui::view)
    }
}

fn main() {
    // Match the physical-pixel coordinates returned by Windows UI Automation.
    #[cfg(windows)]
    {
        #[link(name="user32")]
        extern "system" { fn SetProcessDpiAwarenessContext(value: isize) -> i32; }
        unsafe { SetProcessDpiAwarenessContext(-4); }
    }
    tracing_subscriber::fmt().with_env_filter("info").init();

    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--snap" || a == "--scene") {
        HEADLESS_SNAP.store(true, Ordering::Relaxed);
    }
    if args.get(1).map(|s| s.as_str()) == Some("--cli") {
        let sub = args.get(2).map(|s| s.as_str()).unwrap_or("status");
        let shared = SharedApp::new();
        let app = shared.lock().unwrap();
        if sub == "diagnose" {
            println!("{}", serde_json::to_string_pretty(&app.scene).unwrap());
        } else {
            println!(
                "R.A.V.E.N CLI | Profile: {:?} | Voice: {}",
                app.config.profile,
                app.active_voice_label()
            );
            println!("Mic devices: {:?}", app.mic_devices);
        }
        return;
    }

    let shared = SharedApp::new();
    if HEADLESS_SNAP.load(Ordering::Relaxed) {
        shared.lock().unwrap().startup_dismissed = true;
    }
    let overlays: Arc<Mutex<Vec<WindowHandle>>> = Arc::new(Mutex::new(Vec::new()));

    rune::run_windows(move |displays| {
        let form = SettingsForm::from_config(&shared.lock().unwrap().config);
        let controls_state = WindowState {
            is_overlay: false,
            page: Page::Dashboard,
            open_dropdown: None,
            show_logs_modal: false,
            last_seen_rev: 0,
            shared: shared.clone(),
            form,
            overlays: overlays.clone(),
        };

        let mut windows = vec![
            WindowSpec::new(
                "controls",
                build_spec("R.A.V.E.N — Rust Agent for Voice Execution & Navigation"),
            )
            .state(controls_state),
        ];

        for (i, display) in displays.iter().enumerate() {
            let ov_form = SettingsForm::from_config(&shared.lock().unwrap().config);
            let ov_state = WindowState {
                is_overlay: true,
                page: Page::Dashboard,
                open_dropdown: None,
                show_logs_modal: false,
                last_seen_rev: 0,
                shared: shared.clone(),
                form: ov_form,
                overlays: overlays.clone(),
            };
            let handles = overlays.clone();
            windows.push(
                WindowSpec::new(format!("overlay-{i}"), build_spec("R.A.V.E.N Overlay"))
                    .state(ov_state)
                    .options(WindowOptions::overlay(display))
                    .on_created(move |window| {
                        let _ = window.set_click_through(true);
                        if let Some(hwnd) = window.window_number() {
                            let hwnd_isize = hwnd as isize;
                            let ok = exclude_hwnd_from_capture(hwnd_isize);
                            set_overlay_activatable(hwnd_isize, false);
                            if let Ok(mut list) =
                                OVERLAY_HWNDS.get_or_init(|| Mutex::new(Vec::new())).lock()
                            {
                                list.push(hwnd_isize);
                            }
                            tracing::info!(
                                "Applied WDA_EXCLUDEFROMCAPTURE to overlay-{i} (hwnd={hwnd}): {ok}"
                            );
                        }
                        if let Ok(mut list) = handles.lock() {
                            list.push(window);
                        }
                    }),
            );
        }

        windows
    });
}
