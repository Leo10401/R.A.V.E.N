//! Windows-native overlay & physical mouse kill-switch utilities.
//!
//! Uses Win32 `SetWindowDisplayAffinity(..., WDA_EXCLUDEFROMCAPTURE)` so the Rune
//! explanation overlay is visible to your eyes but 100% invisible to screen capture,
//! and polls physical cursor movement for `<15 ms` human takeover.

#[cfg(target_os = "windows")]
mod win32_ffi {
    pub const WDA_EXCLUDEFROMCAPTURE: u32 = 0x0000_0011;
    pub const GWL_EXSTYLE: i32 = -20;
    pub const WS_EX_NOACTIVATE: isize = 0x0800_0000;

    #[repr(C)]
    #[derive(Debug, Default, Clone, Copy)]
    pub struct Point {
        pub x: i32,
        pub y: i32,
    }

    #[link(name = "user32")]
    extern "system" {
        pub fn SetWindowDisplayAffinity(hwnd: isize, dw_affinity: u32) -> i32;
        pub fn GetCursorPos(lp_point: *mut Point) -> i32;
        pub fn GetForegroundWindow() -> isize;
        pub fn SetForegroundWindow(hwnd: isize) -> i32;
        pub fn GetWindowLongPtrW(hwnd: isize, n_index: i32) -> isize;
        pub fn SetWindowLongPtrW(hwnd: isize, n_index: i32, dw_new_long: isize) -> isize;
        pub fn GetSystemMetrics(n_index: i32) -> i32;
        pub fn GetAsyncKeyState(v_key: i32) -> i16;
        pub fn GetDpiForSystem() -> u32;
    }
}

/// Returns primary screen width in physical pixels.
#[cfg(target_os = "windows")]
pub fn primary_screen_width() -> i32 {
    unsafe { win32_ffi::GetSystemMetrics(0) }
}

#[cfg(not(target_os = "windows"))]
pub fn primary_screen_width() -> i32 {
    1920
}

/// Returns primary screen DPI scale factor (e.g. 1.0, 1.25, 1.5, 2.0).
#[cfg(target_os = "windows")]
pub fn primary_dpi_scale() -> f32 {
    let dpi = unsafe { win32_ffi::GetDpiForSystem() };
    if dpi >= 96 {
        dpi as f32 / 96.0
    } else {
        1.0
    }
}

#[cfg(not(target_os = "windows"))]
pub fn primary_dpi_scale() -> f32 {
    1.0
}

/// Returns primary screen logical dimensions `(width, height)` matching Rune layout coordinates.
#[cfg(target_os = "windows")]
pub fn primary_screen_logical_size() -> (f32, f32) {
    let scale = primary_dpi_scale();
    let w = unsafe { win32_ffi::GetSystemMetrics(0) }.max(800) as f32 / scale;
    let h = unsafe { win32_ffi::GetSystemMetrics(1) }.max(600) as f32 / scale;
    (w, h)
}

#[cfg(not(target_os = "windows"))]
pub fn primary_screen_logical_size() -> (f32, f32) {
    (1920.0, 1080.0)
}

/// Returns true while the physical left mouse button is held down (for click-through pill dragging).
#[cfg(target_os = "windows")]
pub fn is_left_mouse_down() -> bool {
    let state = unsafe { win32_ffi::GetAsyncKeyState(0x01) };
    (state as u16 & 0x8000) != 0
}

#[cfg(not(target_os = "windows"))]
pub fn is_left_mouse_down() -> bool {
    false
}

/// Returns cursor position in logical Rune points `(x, y)` using system DPI scale.
pub fn logical_cursor_pos() -> Option<(f32, f32)> {
    let (px, py) = physical_cursor_pos()?;
    let scale = primary_dpi_scale();
    Some((px as f32 / scale, py as f32 / scale))
}

/// Applies `WDA_EXCLUDEFROMCAPTURE` to a Win32 HWND so screen capture never sees the Rune overlay.
#[cfg(target_os = "windows")]
pub fn exclude_hwnd_from_capture(hwnd: isize) -> bool {
    if hwnd == 0 {
        return false;
    }
    unsafe { win32_ffi::SetWindowDisplayAffinity(hwnd, win32_ffi::WDA_EXCLUDEFROMCAPTURE) != 0 }
}

#[cfg(not(target_os = "windows"))]
pub fn exclude_hwnd_from_capture(_hwnd: isize) -> bool {
    false
}

/// Applies `WDA_EXCLUDEFROMCAPTURE` to the currently active foreground window (useful right after Rune opens).
#[cfg(target_os = "windows")]
pub fn exclude_foreground_window_from_capture() -> bool {
    let hwnd = unsafe { win32_ffi::GetForegroundWindow() };
    exclude_hwnd_from_capture(hwnd)
}

#[cfg(not(target_os = "windows"))]
pub fn exclude_foreground_window_from_capture() -> bool {
    false
}

/// Reads physical mouse cursor position to detect instant human takeover (`<15 ms` kill-switch).
#[cfg(target_os = "windows")]
pub fn physical_cursor_pos() -> Option<(i32, i32)> {
    let mut pt = win32_ffi::Point::default();
    let ok = unsafe { win32_ffi::GetCursorPos(&mut pt) };
    if ok != 0 {
        Some((pt.x, pt.y))
    } else {
        None
    }
}

#[cfg(not(target_os = "windows"))]
pub fn physical_cursor_pos() -> Option<(i32, i32)> {
    None
}

/// Toggles Win32 `WS_EX_NOACTIVATE` on the floating overlay window so hovering/dragging never steals
/// focus from the user's active app, while clicking the overlay Chat input enables keyboard typing.
#[cfg(target_os = "windows")]
pub fn set_overlay_activatable(hwnd: isize, activatable: bool) {
    if hwnd == 0 {
        return;
    }
    unsafe {
        let ex = win32_ffi::GetWindowLongPtrW(hwnd, win32_ffi::GWL_EXSTYLE);
        let next = if activatable {
            ex & !win32_ffi::WS_EX_NOACTIVATE
        } else {
            ex | win32_ffi::WS_EX_NOACTIVATE
        };
        if next != ex {
            let _ = win32_ffi::SetWindowLongPtrW(hwnd, win32_ffi::GWL_EXSTYLE, next);
        }
    }
}

#[cfg(not(target_os = "windows"))]
pub fn set_overlay_activatable(_hwnd: isize, _activatable: bool) {}

/// Gives Win32 keyboard focus to the floating overlay window when the user clicks its chat input box.
#[cfg(target_os = "windows")]
pub fn focus_overlay_window(hwnd: isize) {
    if hwnd == 0 {
        return;
    }
    unsafe {
        let _ = win32_ffi::SetForegroundWindow(hwnd);
    }
}

#[cfg(not(target_os = "windows"))]
pub fn focus_overlay_window(_hwnd: isize) {}
