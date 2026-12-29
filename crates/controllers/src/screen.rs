use anyhow::{anyhow, Result};

const DEFAULT_REDACTED_PATTERNS: &[&str] = &[
    "bitwarden",
    "1password",
    "keepass",
    ".env",
    "password manager",
];

/// Captures the live primary Windows desktop in ~15ms using pure native Win32 GDI (`BitBlt` +
/// `GetDIBits`), blacks out sensitive windows in raw RAM (`<0.5ms`), downscales to 1280px wide,
/// and encodes directly to JPEG base64 in RAM.
pub async fn capture_screen_jpeg_base64() -> Result<String> {
    let defaults = DEFAULT_REDACTED_PATTERNS
        .iter()
        .map(|s| (*s).to_string())
        .collect();
    capture_screen_redacted_jpeg_base64(defaults).await
}

/// Captures the live primary desktop and blacks out any visible window matching `redacted_patterns`
/// in raw BGRA RAM before downscaling or JPEG encoding (NOCA 0-frame privacy guarantee).
pub async fn capture_screen_redacted_jpeg_base64(redacted_patterns: Vec<String>) -> Result<String> {
    tokio::task::spawn_blocking(move || capture_screen_jpeg_base64_sync(&redacted_patterns))
        .await
        .map_err(|e| anyhow!("Screen capture join error: {e}"))?
}

#[cfg(target_os = "windows")]
fn redact_sensitive_windows_in_bgra(
    bgra: &mut [u8],
    src_w: usize,
    src_h: usize,
    patterns: &[String],
) -> usize {
    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[link(name = "user32")]
    extern "system" {
        fn EnumWindows(lp_enum_func: unsafe extern "system" fn(isize, isize) -> i32, l_param: isize) -> i32;
        fn IsWindowVisible(hwnd: isize) -> i32;
        fn IsIconic(hwnd: isize) -> i32;
        fn GetWindowTextW(hwnd: isize, lp_string: *mut u16, n_max_count: i32) -> i32;
        fn GetWindowRect(hwnd: isize, lp_rect: *mut Rect) -> i32;
    }

    struct EnumCtx<'a> {
        patterns_lower: Vec<String>,
        rects: Vec<Rect>,
        _marker: std::marker::PhantomData<&'a ()>,
    }

    unsafe extern "system" fn enum_proc(hwnd: isize, lparam: isize) -> i32 {
        if IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0 {
            return 1;
        }
        let mut buf = [0u16; 256];
        let len = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
        if len <= 0 {
            return 1;
        }
        let title = String::from_utf16_lossy(&buf[..len as usize]).to_lowercase();
        let ctx = &mut *(lparam as *mut EnumCtx<'_>);
        if ctx.patterns_lower.iter().any(|p| !p.is_empty() && title.contains(p)) {
            let mut r = Rect::default();
            if GetWindowRect(hwnd, &mut r) != 0 && r.right > r.left && r.bottom > r.top {
                ctx.rects.push(r);
            }
        }
        1
    }

    let patterns_lower: Vec<String> = patterns
        .iter()
        .map(|p| p.trim().to_lowercase())
        .filter(|p| !p.is_empty())
        .collect();
    if patterns_lower.is_empty() {
        return 0;
    }

    let mut ctx = EnumCtx {
        patterns_lower,
        rects: Vec::new(),
        _marker: std::marker::PhantomData,
    };
    unsafe {
        EnumWindows(enum_proc, (&mut ctx as *mut EnumCtx<'_>) as isize);
    }

    let mut redacted_count = 0;
    for r in ctx.rects {
        let x0 = r.left.max(0) as usize;
        let y0 = r.top.max(0) as usize;
        let x1 = (r.right.max(0) as usize).min(src_w);
        let y1 = (r.bottom.max(0) as usize).min(src_h);
        if x1 <= x0 || y1 <= y0 {
            continue;
        }
        redacted_count += 1;
        for y in y0..y1 {
            let row_start = y * src_w * 4;
            for x in x0..x1 {
                let idx = row_start + x * 4;
                bgra[idx] = 0x18;     // B
                bgra[idx + 1] = 0x14; // G
                bgra[idx + 2] = 0x12; // R
                bgra[idx + 3] = 0xFF; // A
            }
        }
    }
    redacted_count
}

#[cfg(target_os = "windows")]
fn capture_screen_jpeg_base64_sync(redacted_patterns: &[String]) -> Result<String> {
    use base64::Engine;
    use std::ffi::c_void;
    use std::mem::size_of;

    const SM_CXSCREEN: i32 = 0;
    const SM_CYSCREEN: i32 = 1;
    const SRCCOPY: u32 = 0x00CC_0020;
    const BI_RGB: u32 = 0;
    const DIB_RGB_COLORS: u32 = 0;

    #[repr(C)]
    struct BitmapInfoHeader {
        bi_size: u32,
        bi_width: i32,
        bi_height: i32,
        bi_planes: u16,
        bi_bit_count: u16,
        bi_compression: u32,
        bi_size_image: u32,
        bi_x_pels_per_meter: i32,
        bi_y_pels_per_meter: i32,
        bi_clr_used: u32,
        bi_clr_important: u32,
    }

    #[repr(C)]
    struct BitmapInfo {
        bmi_header: BitmapInfoHeader,
        bmi_colors: [u32; 1],
    }

    #[link(name = "user32")]
    extern "system" {
        fn GetSystemMetrics(n_index: i32) -> i32;
        fn GetDC(hwnd: *mut c_void) -> *mut c_void;
        fn ReleaseDC(hwnd: *mut c_void, hdc: *mut c_void) -> i32;
    }

    #[link(name = "gdi32")]
    extern "system" {
        fn CreateCompatibleDC(hdc: *mut c_void) -> *mut c_void;
        fn CreateCompatibleBitmap(hdc: *mut c_void, cx: i32, cy: i32) -> *mut c_void;
        fn SelectObject(hdc: *mut c_void, h: *mut c_void) -> *mut c_void;
        fn BitBlt(
            hdc: *mut c_void,
            x: i32,
            y: i32,
            cx: i32,
            cy: i32,
            hdc_src: *mut c_void,
            x1: i32,
            y1: i32,
            rop: u32,
        ) -> i32;
        fn GetDIBits(
            hdc: *mut c_void,
            hbm: *mut c_void,
            start: u32,
            c_lines: u32,
            lpv_bits: *mut c_void,
            lpbmi: *mut BitmapInfo,
            usage: u32,
        ) -> i32;
        fn DeleteObject(ho: *mut c_void) -> i32;
        fn DeleteDC(hdc: *mut c_void) -> i32;
    }

    let (src_w, src_h, bgra) = unsafe {
        let w = GetSystemMetrics(SM_CXSCREEN);
        let h = GetSystemMetrics(SM_CYSCREEN);
        if w <= 0 || h <= 0 {
            return Err(anyhow!("Invalid desktop dimensions ({w}x{h})"));
        }
        let screen_dc = GetDC(std::ptr::null_mut());
        if screen_dc.is_null() {
            return Err(anyhow!("GetDC(NULL) failed"));
        }
        let mem_dc = CreateCompatibleDC(screen_dc);
        let bmp = CreateCompatibleBitmap(screen_dc, w, h);
        if mem_dc.is_null() || bmp.is_null() {
            if !bmp.is_null() {
                DeleteObject(bmp);
            }
            if !mem_dc.is_null() {
                DeleteDC(mem_dc);
            }
            ReleaseDC(std::ptr::null_mut(), screen_dc);
            return Err(anyhow!("Failed creating compatible GDI bitmap"));
        }

        let old = SelectObject(mem_dc, bmp);
        let ok_blt = BitBlt(mem_dc, 0, 0, w, h, screen_dc, 0, 0, SRCCOPY);

        let mut buf = vec![0u8; (w as usize) * (h as usize) * 4];
        let mut bmi = BitmapInfo {
            bmi_header: BitmapInfoHeader {
                bi_size: size_of::<BitmapInfoHeader>() as u32,
                bi_width: w,
                bi_height: -h, // top-down DIB
                bi_planes: 1,
                bi_bit_count: 32,
                bi_compression: BI_RGB,
                bi_size_image: 0,
                bi_x_pels_per_meter: 0,
                bi_y_pels_per_meter: 0,
                bi_clr_used: 0,
                bi_clr_important: 0,
            },
            bmi_colors: [0],
        };

        let scanlines = if ok_blt != 0 {
            GetDIBits(
                mem_dc,
                bmp,
                0,
                h as u32,
                buf.as_mut_ptr() as *mut c_void,
                &mut bmi,
                DIB_RGB_COLORS,
            )
        } else {
            0
        };

        SelectObject(mem_dc, old);
        DeleteObject(bmp);
        DeleteDC(mem_dc);
        ReleaseDC(std::ptr::null_mut(), screen_dc);

        if scanlines == 0 {
            return Err(anyhow!("BitBlt / GetDIBits returned 0 scanlines"));
        }
        (w as usize, h as usize, buf)
    };
    let mut bgra = bgra;
    let _ = redact_sensitive_windows_in_bgra(&mut bgra, src_w, src_h, redacted_patterns);

    // Keep small menu labels readable while bounding upload size.
    let dst_w = src_w.min(1280);
    let dst_h = ((src_h as f64 * (dst_w as f64 / src_w as f64)).round() as usize).max(1);
    let mut rgb = Vec::with_capacity(dst_w * dst_h * 3);

    for dy in 0..dst_h {
        let sy = (dy * src_h / dst_h).min(src_h - 1);
        let row_base = sy * src_w * 4;
        for dx in 0..dst_w {
            let sx = (dx * src_w / dst_w).min(src_w - 1);
            let idx = row_base + sx * 4;
            rgb.push(bgra[idx + 2]); // R
            rgb.push(bgra[idx + 1]); // G
            rgb.push(bgra[idx]); // B
        }
    }

    let mut jpeg_bytes = Vec::with_capacity(96 * 1024);
    let encoder = jpeg_encoder::Encoder::new(&mut jpeg_bytes, 78);
    encoder
        .encode(
            &rgb,
            dst_w as u16,
            dst_h as u16,
            jpeg_encoder::ColorType::Rgb,
        )
        .map_err(|e| anyhow!("JPEG encode failed: {e}"))?;

    Ok(base64::engine::general_purpose::STANDARD.encode(&jpeg_bytes))
}

#[cfg(not(target_os = "windows"))]
fn capture_screen_jpeg_base64_sync(_redacted_patterns: &[String]) -> Result<String> {
    Err(anyhow!("Win32 screen capture is only available on Windows"))
}

#[cfg(all(test, target_os = "windows"))]
mod tests {
    use super::*;

    #[tokio::test]
    async fn captures_live_desktop_jpeg_base64() {
        let b64 = capture_screen_jpeg_base64()
            .await
            .expect("screen capture failed");
        assert!(
            b64.len() > 2000,
            "expected valid JPEG base64, got len={}",
            b64.len()
        );
        // Standard JPEG files start with 0xFF 0xD8 0xFF -> base64 "/9j/"
        assert!(b64.starts_with("/9j/"), "expected JPEG header /9j/");
    }
}
