use std::collections::HashMap;
use std::fs;
use std::path::Path;

use chrono::{DateTime, Utc};
use egui::Color32;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NodeType {
    Code,
    Decision,
    Research,
    Error,
    Discovery,
    Plan,
    Handoff,
}

impl std::fmt::Display for NodeType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = match self {
            Self::Code => "code", Self::Decision => "decision",
            Self::Research => "research", Self::Error => "error",
            Self::Discovery => "discovery", Self::Plan => "plan",
            Self::Handoff => "handoff",
        };
        write!(f, "{s}")
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum NodeStatus {
    InProgress,
    Done,
    Blocked,
    Transferred,
}

impl Default for NodeStatus {
    fn default() -> Self { Self::InProgress }
}

impl std::fmt::Display for NodeStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = match self {
            Self::InProgress => "in-progress", Self::Done => "done",
            Self::Blocked => "blocked", Self::Transferred => "transferred",
        };
        write!(f, "{s}")
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Node {
    pub id: String,
    #[serde(rename = "type")]
    pub node_type: NodeType,
    pub summary: String,
    pub detail: String,
    pub created_by: String,
    pub timestamp: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<String>,
    #[serde(default)]
    pub connects: Vec<String>,
    #[serde(default)]
    pub status: NodeStatus,
    #[serde(default)]
    pub tags: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct GraphMeta {
    pub project: String,
    pub created: String,
    #[serde(default)]
    pub claudes: Vec<String>,
    pub node_counter: u64,
    #[serde(default = "default_schema_version")]
    pub schema_version: String,
}

fn default_schema_version() -> String { "1".to_string() }

#[derive(Debug, Serialize, Deserialize)]
pub struct Graph {
    pub meta: GraphMeta,
    pub nodes: HashMap<String, Node>,
}

// ── File I/O ───────────────────────────────────────────────────────────────

pub fn load(path: &Path) -> Result<Graph, String> {
    let text = fs::read_to_string(path)
        .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("cannot parse graph: {e}"))
}

pub fn save(path: &Path, graph: &Graph) -> Result<(), String> {
    let json = serde_json::to_string_pretty(graph)
        .map_err(|e| format!("cannot serialize graph: {e}"))?;
    fs::write(path, json).map_err(|e| format!("cannot save {}: {e}", path.display()))
}

/// Ensure each claude in meta.claudes has a root node.
/// Connects root → all nodes created by that claude.
/// Returns true if any changes were made (caller should save).
pub fn ensure_root_nodes(graph: &mut Graph) -> bool {
    let claudes: Vec<String> = graph.meta.claudes.clone();
    let mut changed = false;

    // Collect non-root nodes grouped by creator
    let nodes_by_claude: HashMap<String, Vec<String>> = {
        let mut m: HashMap<String, Vec<String>> = HashMap::new();
        for (id, node) in &graph.nodes {
            if !id.starts_with("root_") {
                m.entry(node.created_by.clone()).or_default().push(id.clone());
            }
        }
        m
    };

    for name in &claudes {
        let root_id = format!("root_{name}");

        if !graph.nodes.contains_key(&root_id) {
            graph.nodes.insert(root_id.clone(), Node {
                id: root_id.clone(),
                node_type: NodeType::Plan,
                summary: format!("Claude: {name}"),
                detail: format!("Root identity node for Claude instance '{name}'"),
                created_by: name.clone(),
                timestamp: Utc::now().to_rfc3339(),
                updated_at: None,
                connects: vec![],
                status: NodeStatus::InProgress,
                tags: vec!["root".to_string()],
            });
            changed = true;
        }

        // Wire root → all nodes by this claude
        let children = nodes_by_claude.get(name).cloned().unwrap_or_default();
        let root = graph.nodes.get_mut(&root_id).unwrap();
        for child_id in children {
            if !root.connects.contains(&child_id) {
                root.connects.push(child_id);
                changed = true;
            }
        }
    }

    changed
}

// ── Graph helpers ──────────────────────────────────────────────────────────

/// node_id → ids of nodes that connect TO it (only for existing nodes)
pub fn back_links(graph: &Graph) -> HashMap<String, Vec<String>> {
    let mut result: HashMap<String, Vec<String>> = HashMap::new();
    for (id, node) in &graph.nodes {
        for target in &node.connects {
            if graph.nodes.contains_key(target) {
                result.entry(target.clone()).or_default().push(id.clone());
            }
        }
    }
    result
}

// ── Visual helpers ─────────────────────────────────────────────────────────

fn type_base_color(t: &NodeType) -> Color32 {
    match t {
        NodeType::Code      => Color32::from_rgb(0x1a, 0x6b, 0x8a),
        NodeType::Decision  => Color32::from_rgb(0x8a, 0x4f, 0x1a),
        NodeType::Research  => Color32::from_rgb(0x2d, 0x6b, 0x3a),
        NodeType::Error     => Color32::from_rgb(0x8a, 0x1a, 0x1a),
        NodeType::Discovery => Color32::from_rgb(0x7a, 0x7a, 0x1a),
        NodeType::Plan      => Color32::from_rgb(0x5a, 0x2d, 0x7a),
        NodeType::Handoff   => Color32::from_rgb(0x4a, 0x4a, 0x4a),
    }
}

pub fn node_color(node: &Node, claudes: &[String]) -> Color32 {
    let base = type_base_color(&node.node_type);
    let idx = claudes.iter().position(|c| c == &node.created_by).unwrap_or(0);
    if idx == 0 { base } else { desaturate(base, 0.85_f32.powi(idx as i32)) }
}

pub fn node_radius(node_id: &str, graph: &Graph, back_links: &HashMap<String, Vec<String>>) -> f32 {
    let out = graph.nodes.get(node_id).map(|n| n.connects.len()).unwrap_or(0);
    let inn = back_links.get(node_id).map(|v| v.len()).unwrap_or(0);
    (4.0 + (out + inn) as f32).clamp(6.0, 18.0)
}

pub fn node_opacity(node: &Node) -> f32 {
    let age_hours = match DateTime::parse_from_rfc3339(&node.timestamp) {
        Ok(ts) => {
            let secs = (Utc::now() - ts.with_timezone(&Utc)).num_seconds();
            (secs as f32 / 3600.0).max(0.0)
        }
        Err(_) => return 1.0,
    };
    (1.0 - (age_hours.min(24.0) / 24.0) * 0.6).max(0.4)
}

pub fn palette_entries() -> Vec<(&'static str, Color32)> {
    vec![
        ("code",      Color32::from_rgb(0x1a, 0x6b, 0x8a)),
        ("decision",  Color32::from_rgb(0x8a, 0x4f, 0x1a)),
        ("research",  Color32::from_rgb(0x2d, 0x6b, 0x3a)),
        ("error",     Color32::from_rgb(0x8a, 0x1a, 0x1a)),
        ("discovery", Color32::from_rgb(0x7a, 0x7a, 0x1a)),
        ("plan",      Color32::from_rgb(0x5a, 0x2d, 0x7a)),
        ("handoff",   Color32::from_rgb(0x4a, 0x4a, 0x4a)),
    ]
}

/// Multiply HSL saturation by `factor` (0–1 desaturates toward grey).
fn desaturate(color: Color32, factor: f32) -> Color32 {
    let r = color.r() as f32 / 255.0;
    let g = color.g() as f32 / 255.0;
    let b = color.b() as f32 / 255.0;

    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    if d < f32::EPSILON { return color; }

    let l = (max + min) / 2.0;
    let s = if l > 0.5 { d / (2.0 - max - min) } else { d / (max + min) };
    let h = if (max - r).abs() < f32::EPSILON {
        ((g - b) / d + if g < b { 6.0 } else { 0.0 }) / 6.0
    } else if (max - g).abs() < f32::EPSILON {
        ((b - r) / d + 2.0) / 6.0
    } else {
        ((r - g) / d + 4.0) / 6.0
    };

    let new_s = (s * factor).max(0.0);
    let q = if l < 0.5 { l * (1.0 + new_s) } else { l + new_s - l * new_s };
    let p = 2.0 * l - q;

    fn hue_rgb(p: f32, q: f32, mut t: f32) -> f32 {
        if t < 0.0 { t += 1.0; }
        if t > 1.0 { t -= 1.0; }
        if t < 1.0 / 6.0 { return p + (q - p) * 6.0 * t; }
        if t < 0.5       { return q; }
        if t < 2.0 / 3.0 { return p + (q - p) * (2.0 / 3.0 - t) * 6.0; }
        p
    }

    Color32::from_rgb(
        (hue_rgb(p, q, h + 1.0 / 3.0) * 255.0).round() as u8,
        (hue_rgb(p, q, h)              * 255.0).round() as u8,
        (hue_rgb(p, q, h - 1.0 / 3.0) * 255.0).round() as u8,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Duration, Utc};

    fn make_node(id: &str, connects: Vec<String>) -> Node {
        Node {
            id: id.to_string(),
            node_type: NodeType::Code,
            summary: "test".to_string(),
            detail: "test".to_string(),
            created_by: "claude-A".to_string(),
            timestamp: Utc::now().to_rfc3339(),
            updated_at: None,
            connects,
            status: NodeStatus::InProgress,
            tags: vec![],
        }
    }

    fn make_graph(nodes: Vec<Node>) -> Graph {
        let mut map = HashMap::new();
        for n in &nodes { map.insert(n.id.clone(), n.clone()); }
        Graph {
            meta: GraphMeta {
                project: "test".to_string(),
                created: Utc::now().to_rfc3339(),
                claudes: vec!["claude-A".to_string()],
                node_counter: nodes.len() as u64,
                schema_version: "1".to_string(),
            },
            nodes: map,
        }
    }

    #[test]
    fn test_radius_capped() {
        let connects: Vec<String> = (1..=20).map(|i| format!("node_{i:03}")).collect();
        let node = make_node("node_001", connects);
        let graph = make_graph(vec![node]);
        let bl = back_links(&graph);
        let r = node_radius("node_001", &graph, &bl);
        assert_eq!(r, 18.0, "radius must be capped at 18");
    }

    #[test]
    fn test_opacity_floor() {
        let ts = (Utc::now() - Duration::hours(48)).to_rfc3339();
        let mut node = make_node("node_001", vec![]);
        node.timestamp = ts;
        assert_eq!(node_opacity(&node), 0.4, "nodes older than 24h must floor at 0.4");
    }

    #[test]
    fn test_back_links() {
        let n1 = make_node("node_001", vec![]);
        let n2 = make_node("node_002", vec!["node_001".to_string()]);
        let graph = make_graph(vec![n1, n2]);
        let bl = back_links(&graph);
        assert!(
            bl.get("node_001").map(|v| v.contains(&"node_002".to_string())).unwrap_or(false),
            "node_001 back_links must include node_002"
        );
    }

    #[test]
    fn test_unknown_connect_skipped() {
        let n2 = make_node("node_002", vec!["node_999".to_string()]);
        let graph = make_graph(vec![n2]);
        let bl = back_links(&graph);
        assert!(bl.get("node_999").is_none(), "nonexistent target must not appear in back_links");
    }
}
