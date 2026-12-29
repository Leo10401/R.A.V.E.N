use anyhow::{anyhow, Result};

#[cfg(target_os = "windows")]
mod win {
    use std::mem::size_of;

    const SM_CXSCREEN: i32 = 0;
    const SM_CYSCREEN: i32 = 1;
    const SM_XVIRTUALSCREEN: i32 = 76;
    const SM_YVIRTUALSCREEN: i32 = 77;
    const SM_CXVIRTUALSCREEN: i32 = 78;
    const SM_CYVIRTUALSCREEN: i32 = 79;
    const MONITOR_DEFAULTTONEAREST: u32 = 2;

    const MOUSEEVENTF_LEFTDOWN: u32 = 0x0002;
    const MOUSEEVENTF_LEFTUP: u32 = 0x0004;
    const MOUSEEVENTF_RIGHTDOWN: u32 = 0x0008;
    const MOUSEEVENTF_RIGHTUP: u32 = 0x0010;
    const MOUSEEVENTF_WHEEL: u32 = 0x0800;

    const INPUT_KEYBOARD: u32 = 1;
    const KEYEVENTF_KEYUP: u32 = 0x0002;
    const KEYEVENTF_UNICODE: u32 = 0x0004;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct KeybdInput {
        w_vk: u16,
        w_scan: u16,
        dw_flags: u32,
        time: u32,
        dw_extra_info: usize,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    union InputUnion {
        ki: KeybdInput,
        // Ensure union size matches Win32 MOUSEINPUT/HARDWAREINPUT padding on x64 (32 bytes)
        _pad: [u64; 4],
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Input {
        r#type: u32,
        u: InputUnion,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Point {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct WinRect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct MonitorInfo {
        cb_size: u32,
        rc_monitor: WinRect,
        rc_work: WinRect,
        dw_flags: u32,
    }

    #[link(name = "user32")]
    extern "system" {
        fn GetSystemMetrics(n_index: i32) -> i32;
        fn SetCursorPos(x: i32, y: i32) -> i32;
        fn GetCursorPos(lp_point: *mut Point) -> i32;
        fn GetForegroundWindow() -> isize;
        fn GetWindowTextW(hwnd: isize, lp_string: *mut u16, n_max_count: i32) -> i32;
        fn MonitorFromWindow(hwnd: isize, dw_flags: u32) -> isize;
        fn GetMonitorInfoW(hmonitor: isize, lpmi: *mut MonitorInfo) -> i32;
        fn mouse_event(dw_flags: u32, dx: u32, dy: u32, dw_data: i32, dw_extra_info: usize);
        fn keybd_event(b_vk: u8, b_scan: u8, dw_flags: u32, dw_extra_info: usize);
        fn SendInput(c_inputs: u32, p_inputs: *const Input, cb_size: i32) -> u32;
    }

    pub fn cursor_pos() -> Option<(i32, i32)> {
        let mut pt = Point { x: 0, y: 0 };
        unsafe {
            if GetCursorPos(&mut pt) != 0 {
                Some((pt.x, pt.y))
            } else {
                None
            }
        }
    }

    pub fn active_window_title() -> Option<String> {
        unsafe {
            let hwnd = GetForegroundWindow();
            if hwnd == 0 {
                return None;
            }
            let mut buf = [0u16; 256];
            let len = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
            if len > 0 {
                Some(String::from_utf16_lossy(&buf[..len as usize]))
            } else {
                None
            }
        }
    }

    pub fn drag(x1: i32, y1: i32, x2: i32, y2: i32) {
        move_to(x1, y1);
        std::thread::sleep(std::time::Duration::from_millis(30));
        unsafe {
            mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
        }
        let steps = 12;
        for i in 1..=steps {
            let t = i as f32 / steps as f32;
            let cx = x1 + ((x2 - x1) as f32 * t).round() as i32;
            let cy = y1 + ((y2 - y1) as f32 * t).round() as i32;
            move_to(cx, cy);
            std::thread::sleep(std::time::Duration::from_millis(12));
        }
        unsafe {
            mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
        }
    }

    pub fn screen_size() -> (i32, i32) {
        unsafe {
            let w = GetSystemMetrics(SM_CXSCREEN).max(1);
            let h = GetSystemMetrics(SM_CYSCREEN).max(1);
            (w, h)
        }
    }

    pub fn virtual_screen() -> (i32, i32, u32, u32) {
        unsafe {
            let x = GetSystemMetrics(SM_XVIRTUALSCREEN);
            let y = GetSystemMetrics(SM_YVIRTUALSCREEN);
            let w = GetSystemMetrics(SM_CXVIRTUALSCREEN);
            let h = GetSystemMetrics(SM_CYVIRTUALSCREEN);
            if w > 0 && h > 0 {
                (x, y, w as u32, h as u32)
            } else {
                let (pw, ph) = screen_size();
                (0, 0, pw as u32, ph as u32)
            }
        }
    }

    pub fn monitor_for_window(hwnd: isize) -> Option<(i32, i32, u32, u32)> {
        if hwnd == 0 {
            return None;
        }
        unsafe {
            let hmon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            if hmon == 0 {
                return None;
            }
            let mut info = MonitorInfo {
                cb_size: size_of::<MonitorInfo>() as u32,
                rc_monitor: WinRect::default(),
                rc_work: WinRect::default(),
                dw_flags: 0,
            };
            if GetMonitorInfoW(hmon, &mut info) == 0 {
                return None;
            }
            let w = info.rc_monitor.right - info.rc_monitor.left;
            let h = info.rc_monitor.bottom - info.rc_monitor.top;
            if w > 0 && h > 0 {
                Some((
                    info.rc_monitor.left,
                    info.rc_monitor.top,
                    w as u32,
                    h as u32,
                ))
            } else {
                None
            }
        }
    }

    pub fn move_to(px: i32, py: i32) {
        unsafe {
            let _ = SetCursorPos(px, py);
        }
    }

    pub fn left_click(px: i32, py: i32) {
        move_to(px, py);
        std::thread::sleep(std::time::Duration::from_millis(25));
        unsafe {
            mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
            std::thread::sleep(std::time::Duration::from_millis(20));
            mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
        }
    }

    pub fn double_click(px: i32, py: i32) {
        left_click(px, py);
        std::thread::sleep(std::time::Duration::from_millis(60));
        left_click(px, py);
    }

    pub fn right_click(px: i32, py: i32) {
        move_to(px, py);
        std::thread::sleep(std::time::Duration::from_millis(25));
        unsafe {
            mouse_event(MOUSEEVENTF_RIGHTDOWN, 0, 0, 0, 0);
            std::thread::sleep(std::time::Duration::from_millis(20));
            mouse_event(MOUSEEVENTF_RIGHTUP, 0, 0, 0, 0);
        }
    }

    pub fn scroll(notches: i32) {
        let delta = notches.clamp(-20, 20) * 120;
        unsafe {
            mouse_event(MOUSEEVENTF_WHEEL, 0, 0, delta, 0);
        }
    }

    pub fn type_unicode(text: &str) {
        let mut inputs: Vec<Input> = Vec::with_capacity(text.len() * 2);
        for unit in text.encode_utf16() {
            inputs.push(Input {
                r#type: INPUT_KEYBOARD,
                u: InputUnion {
                    ki: KeybdInput {
                        w_vk: 0,
                        w_scan: unit,
                        dw_flags: KEYEVENTF_UNICODE,
                        time: 0,
                        dw_extra_info: 0,
                    },
                },
            });
            inputs.push(Input {
                r#type: INPUT_KEYBOARD,
                u: InputUnion {
                    ki: KeybdInput {
                        w_vk: 0,
                        w_scan: unit,
                        dw_flags: KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
                        time: 0,
                        dw_extra_info: 0,
                    },
                },
            });
        }
        if !inputs.is_empty() {
            unsafe {
                let _ = SendInput(
                    inputs.len() as u32,
                    inputs.as_ptr(),
                    size_of::<Input>() as i32,
                );
            }
        }
    }

    fn vk_from_token(tok: &str) -> Option<u8> {
        match tok.trim().to_lowercase().as_str() {
            "ctrl" | "control" => Some(0x11),
            "alt" => Some(0x12),
            "shift" => Some(0x10),
            "win" | "windows" | "super" | "meta" => Some(0x5B),
            "enter" | "return" => Some(0x0D),
            "esc" | "escape" => Some(0x1B),
            "tab" => Some(0x09),
            "space" => Some(0x20),
            "backspace" | "bksp" => Some(0x08),
            "delete" | "del" => Some(0x2E),
            "up" => Some(0x26),
            "down" => Some(0x28),
            "left" => Some(0x25),
            "right" => Some(0x27),
            "home" => Some(0x24),
            "end" => Some(0x23),
            "pgup" | "pageup" => Some(0x21),
            "pgdn" | "pagedown" => Some(0x22),
            "f1" => Some(0x70),
            "f2" => Some(0x71),
            "f3" => Some(0x72),
            "f4" => Some(0x73),
            "f5" => Some(0x74),
            "f6" => Some(0x75),
            "f7" => Some(0x76),
            "f8" => Some(0x77),
            "f9" => Some(0x78),
            "f10" => Some(0x79),
            "f11" => Some(0x7A),
            "f12" => Some(0x7B),
            s if s.len() == 1 => {
                let b = s.as_bytes()[0];
                if b.is_ascii_lowercase() {
                    Some(b.to_ascii_uppercase())
                } else if b.is_ascii_digit() {
                    Some(b)
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    pub fn press_hotkey(combo: &str) -> bool {
        let vks: Vec<u8> = combo.split('+').filter_map(vk_from_token).collect();
        if vks.is_empty() {
            return false;
        }
        unsafe {
            for &vk in &vks {
                keybd_event(vk, 0, 0, 0);
            }
            std::thread::sleep(std::time::Duration::from_millis(30));
            for &vk in vks.iter().rev() {
                keybd_event(vk, 0, KEYEVENTF_KEYUP, 0);
            }
        }
        true
    }
}

/// Physical Win32 desktop or monitor rectangle supporting negative multi-monitor origins.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ScreenRect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

impl ScreenRect {
    pub fn contains(&self, px: i32, py: i32) -> bool {
        let right = self.x.saturating_add(self.width as i32);
        let bottom = self.y.saturating_add(self.height as i32);
        px >= self.x && py >= self.y && px < right && py < bottom
    }

    pub fn to_normalized(&self, px: i32, py: i32) -> (f32, f32) {
        let w = self.width.max(1) as f32;
        let h = self.height.max(1) as f32;
        (
            ((px - self.x) as f32 / w).clamp(0.0, 1.0),
            ((py - self.y) as f32 / h).clamp(0.0, 1.0),
        )
    }

    pub fn from_normalized(&self, nx: f32, ny: f32) -> (i32, i32) {
        let px = self.x + (nx.clamp(0.0, 1.0) * self.width as f32).round() as i32;
        let py = self.y + (ny.clamp(0.0, 1.0) * self.height as f32).round() as i32;
        (px, py)
    }
}

pub fn primary_physical_size() -> (u32, u32) {
    #[cfg(target_os = "windows")]
    {
        let (w, h) = win::screen_size();
        (w as u32, h as u32)
    }
    #[cfg(not(target_os = "windows"))]
    {
        (1920, 1080)
    }
}

pub fn primary_screen_rect() -> ScreenRect {
    let (width, height) = primary_physical_size();
    ScreenRect {
        x: 0,
        y: 0,
        width,
        height,
    }
}

pub fn virtual_screen_rect() -> ScreenRect {
    #[cfg(target_os = "windows")]
    {
        let (x, y, width, height) = win::virtual_screen();
        ScreenRect {
            x,
            y,
            width,
            height,
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        primary_screen_rect()
    }
}

pub fn window_monitor_rect(hwnd: isize) -> ScreenRect {
    #[cfg(target_os = "windows")]
    {
        if let Some((x, y, width, height)) = win::monitor_for_window(hwnd) {
            return ScreenRect {
                x,
                y,
                width,
                height,
            };
        }
        virtual_screen_rect()
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = hwnd;
        primary_screen_rect()
    }
}

pub fn physical_cursor_pos() -> Option<(i32, i32)> {
    #[cfg(target_os = "windows")]
    {
        win::cursor_pos()
    }
    #[cfg(not(target_os = "windows"))]
    {
        None
    }
}

pub fn active_window_title() -> Option<String> {
    #[cfg(target_os = "windows")]
    {
        win::active_window_title()
    }
    #[cfg(not(target_os = "windows"))]
    {
        None
    }
}

pub fn execute_mouse_keyboard(
    action: &str,
    px: i32,
    py: i32,
    end_px: i32,
    end_py: i32,
    delta: i32,
    text: Option<&str>,
    keys: Option<&str>,
) -> Result<String> {
    #[cfg(target_os = "windows")]
    {
        match action {
            "click" => {
                win::left_click(px, py);
                Ok(format!("Clicked at ({px}, {py})"))
            }
            "double_click" => {
                win::double_click(px, py);
                Ok(format!("Double-clicked at ({px}, {py})"))
            }
            "right_click" => {
                win::right_click(px, py);
                Ok(format!("Right-clicked at ({px}, {py})"))
            }
            "move_mouse" => {
                win::move_to(px, py);
                Ok(format!("Moved cursor to ({px}, {py})"))
            }
            "drag" => {
                win::drag(px, py, end_px, end_py);
                Ok(format!("Dragged from ({px}, {py}) to ({end_px}, {end_py})"))
            }
            "scroll" => {
                win::scroll(delta);
                Ok(format!("Scrolled wheel by {delta} notches"))
            }
            "type_text" => {
                let t = text.ok_or_else(|| anyhow!("Missing 'text' for type_text"))?;
                win::type_unicode(t);
                Ok(format!("Typed {} chars", t.chars().count()))
            }
            "hotkey" => {
                let k = keys.ok_or_else(|| anyhow!("Missing 'keys' for hotkey"))?;
                if win::press_hotkey(k) {
                    Ok(format!("Pressed hotkey '{k}'"))
                } else {
                    Err(anyhow!("Unrecognized hotkey '{k}'"))
                }
            }
            other => Err(anyhow!("Unsupported UI action: {other}")),
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (action, px, py, end_px, end_py, delta, text, keys);
        Err(anyhow!("Win32 input is only available on Windows"))
    }
}
