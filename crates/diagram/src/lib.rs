pub mod editorial;
pub use editorial::render_editorial_html;

use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// Atomic NDJSON draw operations streamed line-by-line from the Visualizer LLM (~200-400ms first draw).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum DrawOp {
    /// Sets editorial diagram header metadata (`cathrynlavery/diagram-design` type & H1 title).
    Meta {
        title: String,
        #[serde(default)]
        diagram_type: Option<String>,
    },
    Node {
        id: String,
        label: String,
        #[serde(default = "default_node_kind")]
        kind: String,
        #[serde(default)]
        sublabel: Option<String>,
        #[serde(default)]
        group: Option<String>,
    },
    Edge {
        from: String,
        to: String,
        #[serde(default)]
        label: Option<String>,
    },
    /// Screen-anchored outline snapped to a Windows UI Automation element ID or normalized rect.
    Outline {
        target: String,
        #[serde(default)]
        badge: Option<String>,
        label: String,
    },
    /// Live resource / metric bar (used by PC Optimizer visual diagnostics).
    MetricBar {
        id: String,
        label: String,
        percent: f32,
        detail: String,
    },
    /// Syncs visual highlight focus with PersonaPlex / Kokoro narration.
    Focus {
        ids: Vec<String>,
        #[serde(default)]
        spoken_cue: Option<String>,
    },
    Clear,
}

fn default_node_kind() -> String {
    "box".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LayoutNode {
    pub id: String,
    pub label: String,
    pub kind: String,
    #[serde(default)]
    pub sublabel: Option<String>,
    pub group: Option<String>,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub focused: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LayoutEdge {
    pub from: String,
    pub to: String,
    pub label: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScreenOutline {
    pub target: String,
    pub badge: Option<String>,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MetricBarItem {
    pub id: String,
    pub label: String,
    pub percent: f32,
    pub detail: String,
}

/// Sub-millisecond pure-Rust incremental diagram & visual explanation scene.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct DiagramScene {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub diagram_type: Option<String>,
    pub nodes: Vec<LayoutNode>,
    pub edges: Vec<LayoutEdge>,
    pub outlines: Vec<ScreenOutline>,
    pub metrics: Vec<MetricBarItem>,
    pub active_spoken_cue: Option<String>,
    /// Live progressive build step (1..=nodes.len()); `None` means all steps revealed.
    #[serde(default)]
    pub live_reveal_count: Option<usize>,
}

impl DiagramScene {
    pub fn apply_ndjson_line(&mut self, line: &str) -> Result<bool> {
        let trimmed = line.trim();
        if trimmed.is_empty() || !trimmed.starts_with('{') {
            return Ok(false);
        }
        let op: DrawOp = serde_json::from_str(trimmed)?;
        self.apply_op(op);
        Ok(true)
    }

    pub fn apply_op(&mut self, op: DrawOp) {
        match op {
            DrawOp::Meta {
                title,
                diagram_type,
            } => {
                self.title = Some(title);
                self.diagram_type = diagram_type;
            }
            DrawOp::Node {
                id,
                label,
                kind,
                sublabel,
                group,
            } => {
                if let Some(existing) = self.nodes.iter_mut().find(|n| n.id == id) {
                    existing.label = label;
                    existing.kind = kind;
                    if sublabel.is_some() {
                        existing.sublabel = sublabel;
                    }
                    existing.group = group;
                } else {
                    let raw_w = (label.len() as f32 * 8.5 + 56.0).clamp(160.0, 260.0);
                    let width = ((raw_w / 4.0).round() * 4.0).clamp(160.0, 260.0);
                    self.nodes.push(LayoutNode {
                        id,
                        label,
                        kind,
                        sublabel,
                        group,
                        x: 0.0,
                        y: 0.0,
                        width,
                        height: 64.0,
                        focused: false,
                    });
                }
                self.recompute_dag_layout();
            }
            DrawOp::Edge { from, to, label } => {
                if !self.edges.iter().any(|e| e.from == from && e.to == to) {
                    self.edges.push(LayoutEdge { from, to, label });
                }
                self.recompute_dag_layout();
            }
            DrawOp::Outline {
                target,
                badge,
                label,
            } => {
                self.outlines.push(ScreenOutline {
                    target,
                    badge,
                    label,
                });
            }
            DrawOp::MetricBar {
                id,
                label,
                percent,
                detail,
            } => {
                if let Some(existing) = self.metrics.iter_mut().find(|m| m.id == id) {
                    existing.label = label;
                    existing.percent = percent.clamp(0.0, 100.0);
                    existing.detail = detail;
                } else {
                    self.metrics.push(MetricBarItem {
                        id,
                        label,
                        percent: percent.clamp(0.0, 100.0),
                        detail,
                    });
                }
            }
            DrawOp::Focus { ids, spoken_cue } => {
                let set: HashSet<&str> = ids.iter().map(|s| s.as_str()).collect();
                for n in &mut self.nodes {
                    n.focused = set.contains(n.id.as_str());
                }
                self.active_spoken_cue = spoken_cue;
            }
            DrawOp::Clear => {
                self.title = None;
                self.diagram_type = None;
                self.nodes.clear();
                self.edges.clear();
                self.outlines.clear();
                self.metrics.clear();
                self.active_spoken_cue = None;
                self.live_reveal_count = None;
            }
        }
    }

    /// Sub-millisecond layered DAG layout (Sugiyama-style topological ranks) so LLM never computes pixels.
    fn recompute_dag_layout(&mut self) {
        let mut depth: HashMap<String, usize> = HashMap::new();
        for n in &self.nodes {
            depth.insert(n.id.clone(), 0);
        }

        // Relax edge depths up to |V| passes (bounded to stay resilient to cycles).
        let max_passes = self.nodes.len().min(16);
        for _ in 0..max_passes {
            let mut changed = false;
            for e in &self.edges {
                let d_from = *depth.get(&e.from).unwrap_or(&0);
                let d_to = *depth.get(&e.to).unwrap_or(&0);
                if d_from + 1 > d_to && d_from < max_passes {
                    depth.insert(e.to.clone(), d_from + 1);
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }

        let mut layers: HashMap<usize, Vec<usize>> = HashMap::new();
        for (idx, n) in self.nodes.iter().enumerate() {
            let r = *depth.get(&n.id).unwrap_or(&0);
            layers.entry(r).or_default().push(idx);
        }

        let x_gap = 40.0;
        let y_gap = 96.0;
        let margin_x = 32.0;
        let margin_y = 32.0;

        for (rank, indices) in layers {
            let mut cursor_x = margin_x;
            for idx in indices {
                let node = &mut self.nodes[idx];
                node.x = cursor_x;
                node.y = margin_y + (rank as f32) * y_gap;
                cursor_x += node.width + x_gap;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn streams_ndjson_and_auto_layouts_layers() {
        let mut scene = DiagramScene::default();
        scene
            .apply_ndjson_line(r#"{"op":"node","id":"a","label":"Voice Input"}"#)
            .unwrap();
        scene
            .apply_ndjson_line(r#"{"op":"node","id":"b","label":"NOCA Core"}"#)
            .unwrap();
        scene
            .apply_ndjson_line(r#"{"op":"edge","from":"a","to":"b","label":"Opus"}"#)
            .unwrap();
        scene
            .apply_ndjson_line(r#"{"op":"focus","ids":["b"],"spoken_cue":"Routing through NOCA"}"#)
            .unwrap();

        assert_eq!(scene.nodes.len(), 2);
        assert!(scene.nodes[1].y > scene.nodes[0].y);
        assert!(scene.nodes[1].focused);
        assert_eq!(
            scene.active_spoken_cue.as_deref(),
            Some("Routing through NOCA")
        );
    }
}
