use serde::{Deserialize, Serialize};
use sysinfo::System;
use voice_os_core::InstallProfile;
use voice_os_diagram::DrawOp;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HardwareReport {
    pub cpu_brand: String,
    pub cpu_cores: usize,
    pub total_ram_gb: f64,
    pub used_ram_gb: f64,
    pub has_high_vram_gpu: bool,
    pub recommended_profile: InstallProfile,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcessHog {
    pub pid: u32,
    pub name: String,
    pub cpu_percent: f32,
    pub memory_mb: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PcDiagnostics {
    pub cpu_usage_percent: f32,
    pub ram_usage_percent: f32,
    pub should_throttle_agent: bool,
    pub top_memory_hogs: Vec<ProcessHog>,
}

/// Live PC telemetry, hardware auto-detection (for 0-GPU vs GPU onboarding),
/// self-throttling guard, and live Rune diagram bottleneck generator.
pub struct PcOptimizer {
    sys: System,
}

impl PcOptimizer {
    pub fn new() -> Self {
        let mut sys = System::new_all();
        sys.refresh_all();
        Self { sys }
    }

    /// Detects PC hardware at first-run install to recommend ZeroGpuFree vs ProGpuPersonaPlex.
    pub fn detect_hardware(&mut self) -> HardwareReport {
        self.sys.refresh_memory();
        self.sys.refresh_cpu_all();
        let cpu_brand = self
            .sys
            .cpus()
            .first()
            .map(|c| c.brand().to_string())
            .unwrap_or_else(|| "Unknown CPU".into());
        let cpu_cores = self.sys.cpus().len();
        let total_ram_gb = self.sys.total_memory() as f64 / (1024.0 * 1024.0 * 1024.0);
        let used_ram_gb = self.sys.used_memory() as f64 / (1024.0 * 1024.0 * 1024.0);

        // Conservative check: check if nvidia-smi reports >= 15000 MiB VRAM.
        let has_high_vram_gpu = Self::probe_nvidia_vram_mb().unwrap_or(0) >= 15_000;
        let recommended_profile = if has_high_vram_gpu {
            InstallProfile::ProGpuPersonaPlex
        } else {
            InstallProfile::ZeroGpuFree
        };

        HardwareReport {
            cpu_brand,
            cpu_cores,
            total_ram_gb,
            used_ram_gb,
            has_high_vram_gpu,
            recommended_profile,
        }
    }

    fn probe_nvidia_vram_mb() -> Option<u64> {
        let out = std::process::Command::new("nvidia-smi")
            .args(["--query-gpu=memory.total", "--format=csv,noheader,nounits"])
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let s = String::from_utf8_lossy(&out.stdout);
        s.lines().next()?.trim().parse::<u64>().ok()
    }

    /// Captures live CPU/RAM pressure and top memory-consuming processes.
    pub fn diagnose(&mut self) -> PcDiagnostics {
        self.sys.refresh_all();
        let cpu_usage_percent = self.sys.global_cpu_usage();
        let total = self.sys.total_memory().max(1) as f32;
        let used = self.sys.used_memory() as f32;
        let ram_usage_percent = (used / total) * 100.0;

        let mut hogs: Vec<ProcessHog> = self
            .sys
            .processes()
            .iter()
            .map(|(pid, p)| ProcessHog {
                pid: pid.as_u32(),
                name: p.name().to_string_lossy().into_owned(),
                cpu_percent: p.cpu_usage(),
                memory_mb: p.memory() as f64 / (1024.0 * 1024.0),
            })
            .collect();
        hogs.sort_by(|a, b| {
            b.memory_mb
                .partial_cmp(&a.memory_mb)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        hogs.truncate(5);

        let should_throttle_agent = cpu_usage_percent > 85.0 || ram_usage_percent > 90.0;

        PcDiagnostics {
            cpu_usage_percent,
            ram_usage_percent,
            should_throttle_agent,
            top_memory_hogs: hogs,
        }
    }

    /// Converts live PC diagnostics directly into atomic Rune diagram & metric-bar DrawOps.
    pub fn diagnostics_to_draw_ops(&self, diag: &PcDiagnostics) -> Vec<DrawOp> {
        let mut ops = vec![
            DrawOp::Clear,
            DrawOp::Meta {
                title: "Live PC Resource Telemetry".into(),
                diagram_type: Some("SYSTEM ARCHITECTURE".into()),
            },
            DrawOp::Node {
                id: "pc_root".into(),
                label: "Host System".into(),
                kind: "input".into(),
                sublabel: Some(format!(
                    "CPU {:.0}% · RAM {:.0}%",
                    diag.cpu_usage_percent, diag.ram_usage_percent
                )),
                group: Some("HARDWARE".into()),
            },
            DrawOp::MetricBar {
                id: "cpu".into(),
                label: "CPU Load".into(),
                percent: diag.cpu_usage_percent,
                detail: format!("{:.1}%", diag.cpu_usage_percent),
            },
            DrawOp::MetricBar {
                id: "ram".into(),
                label: "Memory Usage".into(),
                percent: diag.ram_usage_percent,
                detail: format!("{:.1}%", diag.ram_usage_percent),
            },
        ];

        for (i, hog) in diag.top_memory_hogs.iter().take(3).enumerate() {
            let id = format!("hog_{i}");
            ops.push(DrawOp::Node {
                id: id.clone(),
                label: hog.name.clone(),
                kind: if i == 0 { "focal".into() } else { "process".into() },
                sublabel: Some(format!("{:.0} MB RAM", hog.memory_mb)),
                group: Some("TOP CONSUMERS".into()),
            });
            ops.push(DrawOp::Edge {
                from: "pc_root".into(),
                to: id,
                label: Some(format!("{:.0}% CPU", hog.cpu_percent)),
            });
        }

        ops.push(DrawOp::Focus {
            ids: vec!["hog_0".into()],
            spoken_cue: Some(format!(
                "RAM is at {:.0}% and CPU is at {:.0}%. Highlighting your top resource consumers.",
                diag.ram_usage_percent, diag.cpu_usage_percent
            )),
        });

        ops
    }
}

impl Default for PcOptimizer {
    fn default() -> Self {
        Self::new()
    }
}
