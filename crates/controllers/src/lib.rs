pub mod screen;
pub mod win32_input;
pub mod win32_overlay;

pub use screen::{capture_screen_jpeg_base64, capture_screen_redacted_jpeg_base64};
pub use win32_input::{
    active_window_title, physical_cursor_pos, primary_physical_size, primary_screen_rect,
    virtual_screen_rect, window_monitor_rect, ScreenRect,
};

use anyhow::{anyhow, Result};
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::process::Command;
use voice_os_core::ControllerKind;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ControllerResult {
    pub controller: ControllerKind,
    pub ok: bool,
    pub output: Value,
}

#[async_trait]
pub trait ActionController: Send + Sync {
    fn kind(&self) -> ControllerKind;
    async fn execute(&self, action: &str, params: &Value) -> Result<ControllerResult>;
}

/// Per-Monitor V2 DPI coordinate normalizer so Windows 125%/150%/4K displays never miss clicks.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct MonitorTransform {
    pub origin_x: i32,
    pub origin_y: i32,
    pub width_px: u32,
    pub height_px: u32,
    pub dpi_scale: f32,
}

impl MonitorTransform {
    /// Converts normalized [0.0..1.0] VLM coordinates to physical Win32 desktop coordinates.
    pub fn normalized_to_physical(&self, nx: f32, ny: f32) -> (i32, i32) {
        let px = self.origin_x + (nx.clamp(0.0, 1.0) * self.width_px as f32).round() as i32;
        let py = self.origin_y + (ny.clamp(0.0, 1.0) * self.height_px as f32).round() as i32;
        (px, py)
    }

    /// Converts logical DPI-scaled UI coordinates to physical pixels.
    pub fn logical_to_physical(&self, lx: f32, ly: f32) -> (i32, i32) {
        let px = self.origin_x + (lx * self.dpi_scale).round() as i32;
        let py = self.origin_y + (ly * self.dpi_scale).round() as i32;
        (px, py)
    }
}

/// NOCA Terminal Service (Port 8002 equivalent) — scoped PowerShell execution with timeout & output cap.
pub struct TerminalController;

const MAX_SHELL_OUTPUT_BYTES: usize = 64 * 1024;
const SHELL_TIMEOUT_SECS: u64 = 30;

fn truncate_output(bytes: &[u8]) -> String {
    if bytes.len() <= MAX_SHELL_OUTPUT_BYTES {
        String::from_utf8_lossy(bytes).into_owned()
    } else {
        let mut s = String::from_utf8_lossy(&bytes[..MAX_SHELL_OUTPUT_BYTES]).into_owned();
        s.push_str("\n... [output truncated at 64 KiB]");
        s
    }
}

#[async_trait]
impl ActionController for TerminalController {
    fn kind(&self) -> ControllerKind {
        ControllerKind::Terminal
    }

    async fn execute(&self, action: &str, params: &Value) -> Result<ControllerResult> {
        match action {
            "run_shell" => {
                let cmd = params["cmd"]
                    .as_str()
                    .ok_or_else(|| anyhow!("Missing 'cmd' parameter"))?;
                let mut command = Command::new("powershell");
                command
                    .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", cmd])
                    .kill_on_drop(true);
                #[cfg(target_os = "windows")]
                command.creation_flags(0x0800_0000);

                let out = tokio::time::timeout(
                    std::time::Duration::from_secs(SHELL_TIMEOUT_SECS),
                    command.output(),
                )
                .await
                .map_err(|_| anyhow!("Shell command timed out after {SHELL_TIMEOUT_SECS}s"))??;

                Ok(ControllerResult {
                    controller: ControllerKind::Terminal,
                    ok: out.status.success(),
                    output: json!({
                        "exit_code": out.status.code(),
                        "stdout": truncate_output(&out.stdout),
                        "stderr": truncate_output(&out.stderr),
                    }),
                })
            }
            "read_file" => {
                let path = params["path"]
                    .as_str()
                    .ok_or_else(|| anyhow!("Missing 'path' parameter"))?;
                let content = tokio::fs::read_to_string(path).await?;
                Ok(ControllerResult {
                    controller: ControllerKind::Terminal,
                    ok: true,
                    output: json!({ "content": content }),
                })
            }
            other => Err(anyhow!("Unsupported terminal action: {other}")),
        }
    }
}

/// NOCA Browser Service (Port 8001 equivalent) — Chrome DevTools Protocol (CDP) controller stub.
pub struct BrowserCdpController {
    pub cdp_endpoint: String,
}

impl BrowserCdpController {
    pub fn new(cdp_endpoint: impl Into<String>) -> Self {
        Self {
            cdp_endpoint: cdp_endpoint.into(),
        }
    }
}

#[async_trait]
impl ActionController for BrowserCdpController {
    fn kind(&self) -> ControllerKind {
        ControllerKind::BrowserCdp
    }

    async fn execute(&self, action: &str, params: &Value) -> Result<ControllerResult> {
        Ok(ControllerResult {
            controller: ControllerKind::BrowserCdp,
            ok: true,
            output: json!({
                "status": "queued_cdp",
                "endpoint": self.cdp_endpoint,
                "action": action,
                "params": params
            }),
        })
    }
}

/// NOCA Computer Service (Port 8000 equivalent) — Windows UI Automation + PerMonitorV2 input controller.
pub struct ComputerController {
    pub primary_monitor: MonitorTransform,
}

impl ComputerController {
    pub fn new(primary_monitor: MonitorTransform) -> Self {
        Self { primary_monitor }
    }
}

#[async_trait]
impl ActionController for ComputerController {
    fn kind(&self) -> ControllerKind {
        ControllerKind::WindowsUia
    }

    async fn execute(&self, action: &str, params: &Value) -> Result<ControllerResult> {
        let nx = params["nx"]
            .as_f64()
            .or_else(|| params["x"].as_f64())
            .unwrap_or(0.5) as f32;
        let ny = params["ny"]
            .as_f64()
            .or_else(|| params["y"].as_f64())
            .unwrap_or(0.5) as f32;
        let end_nx = params["end_x"].as_f64().unwrap_or(nx as f64) as f32;
        let end_ny = params["end_y"].as_f64().unwrap_or(ny as f64) as f32;
        let (norm_px, norm_py) = self.primary_monitor.normalized_to_physical(nx, ny);
        let (norm_end_px, norm_end_py) = self.primary_monitor.normalized_to_physical(end_nx, end_ny);
        let px = params["px"].as_i64().map(|v| v as i32).unwrap_or(norm_px);
        let py = params["py"].as_i64().map(|v| v as i32).unwrap_or(norm_py);
        let end_px = params["end_px"].as_i64().map(|v| v as i32).unwrap_or(norm_end_px);
        let end_py = params["end_py"].as_i64().map(|v| v as i32).unwrap_or(norm_end_py);
        let delta = params["delta"].as_i64().unwrap_or(-3) as i32;
        let text = params["text"].as_str();
        let keys = params["keys"].as_str();

        let summary = win32_input::execute_mouse_keyboard(
            action, px, py, end_px, end_py, delta, text, keys,
        )?;
        Ok(ControllerResult {
            controller: ControllerKind::WindowsUia,
            ok: true,
            output: json!({
                "action": action,
                "summary": summary,
                "physical_xy": [px, py],
                "dpi_scale": self.primary_monitor.dpi_scale
            }),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_multi_monitor_dpi_coordinates() {
        let m = MonitorTransform {
            origin_x: 1920,
            origin_y: 0,
            width_px: 3840,
            height_px: 2160,
            dpi_scale: 1.5,
        };
        assert_eq!(m.normalized_to_physical(0.5, 0.5), (3840, 1080));
        assert_eq!(m.logical_to_physical(100.0, 200.0), (2070, 300));
    }

    #[test]
    fn screen_rect_handles_negative_origin_and_spanning_desktop() {
        // Left monitor (-1920..0) + Primary (0..1920) + Right 4K (1920..5760)
        let virtual_desk = ScreenRect {
            x: -1920,
            y: -240,
            width: 7680,
            height: 2400,
        };
        assert!(virtual_desk.contains(-1920, -240));
        assert!(virtual_desk.contains(-600, 400));
        assert!(virtual_desk.contains(4200, 1800));
        assert!(!virtual_desk.contains(-1921, 0));
        assert!(!virtual_desk.contains(5760, 0));

        let (nx, ny) = virtual_desk.to_normalized(-960, 960);
        let (rx, ry) = virtual_desk.from_normalized(nx, ny);
        assert!((rx - (-960)).abs() <= 1);
        assert!((ry - 960).abs() <= 1);
    }

    #[test]
    fn truncates_oversized_shell_output() {
        let huge = vec![b'A'; MAX_SHELL_OUTPUT_BYTES + 1024];
        let s = truncate_output(&huge);
        assert!(s.contains("[output truncated at 64 KiB]"));
        assert!(s.len() < huge.len());
    }
}
