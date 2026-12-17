use std::collections::HashMap;
use std::fs;
use std::path::Path;

use chrono::{DateTime, Utc};
use egui::Color32;
use serde::{Deserialize, Serialize};
use serde_json::Value;

// ── Node types ─────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NodeType {
    // Original 7
    Code, Decision, Research, Error, Discovery, Plan, Handoff,
    // New in schema v2 — accept both snake_case and kebab-case from graph.json
    Safeguard,
    #[serde(alias = "plan-change")]
    PlanChange,
    #[serde(alias = "context-limit")]
    ContextLimit,
    #[serde(alias = "model-switch")]
    ModelSwitch,
    Human,
    Benchmark,
}

impl std::fmt::Display for NodeType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = match self {
            Self::Code        => "code",
            Self::Decision    => "decision",
            Self::Research    => "research",
            Self::Error       => "error",
            Self::Discovery   => "discovery",
            Self::Plan        => "plan",
            Self::Handoff     => "handoff",
            Self::Safeguard   => "safeguard",
            Self::PlanChange  => "plan_change",
            Self::ContextLimit => "context_limit",
            Self::ModelSwitch => "model_switch",
            Self::Human       => "human",
            Self::Benchmark   => "benchmark",
        };
        write!(f, "{s}")
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum NodeStatus {
    InProgress, Done, Blocked, Transferred,
}

impl Default for NodeStatus {
    fn default() -> Self { Self::InProgress }
}

impl std::fmt::Display for NodeStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = match self {
            Self::InProgress  => "in-progress",
            Self::Done        => "done",
            Self::Blocked     => "blocked",
            Self::Transferred => "transferred",
        };
        write!(f, "{s}")
    }
}

// ── Agent metadata (per-node) ──────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NodeAgentMeta {
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub model: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub provider: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context_window_used: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context_window_max: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
}

// ── Plan history ───────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlanHistoryEntry {
    pub version: u32,
    pub detail: String,
    pub changed_by: String,
    pub changed_at: String,
    #[serde(default)]
    pub change_reason: String,
}

// ── Node ───────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Node {
    pub id: String,
    #[serde(rename = "type")]
    pub node_type: NodeType,
    pub summary: String,
    /// String for most types; JSON object for safeguard/benchmark/context_limit/model_switch
    #[serde(default = "empty_detail")]
    pub detail: Value,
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
    // v2 optional fields
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent: Option<NodeAgentMeta>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plan_version: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plan_history: Option<Vec<PlanHistoryEntry>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub changes_node: Option<String>,
}

fn empty_detail() -> Value { Value::String(String::new()) }

/// Extract displayable text from a node's detail field.
pub fn node_detail_text(node: &Node) -> String {
    match &node.detail {
        Value::String(s) => s.clone(),
        other => serde_json::to_string_pretty(other).unwrap_or_default(),
    }
}

// ── Graph meta ─────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentMeta {
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub provider: String,
    #[serde(default)]
    pub first_seen: String,
    #[serde(default)]
    pub last_seen: String,
    #[serde(default)]
    pub node_count: u64,
    #[serde(default)]
    pub context_used: u64,
    #[serde(default)]
    pub context_max: u64,
    #[serde(default)]
    pub safeguard_count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphMeta {
    pub project: String,
    pub created: String,
    #[serde(default)]
    pub claudes: Vec<String>,
    pub node_counter: u64,
    #[serde(default = "default_schema_version")]
    pub schema_version: String,
    // v2 additions
    #[serde(default)]
    pub agents: HashMap<String, AgentMeta>,
    #[serde(default)]
    pub total_safeguards: u32,
    #[serde(default)]
    pub plan_count: u32,
}

fn default_schema_version() -> String { "1".to_string() }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Graph {
    pub meta: GraphMeta,
    pub nodes: HashMap<String, Node>,
}

// ── Who wrote a node ───────────────────────────────────────────────────────

/// (model, effort, provider) for a node, from its `agent` object, or from the detail where
/// older CLI versions kept it (a JSON object, or a JSON string of one). Empty = unknown.
fn agent_fields(node: &Node) -> (String, String, String) {
    if let Some(a) = &node.agent {
        let fields = (a.model.clone(), a.effort.clone().unwrap_or_default(), a.provider.clone());
        if fields != Default::default() { return fields; }
    }
    let legacy = match &node.detail {
        Value::Object(m) => Some(m.clone()),
        Value::String(s) if s.trim_start().starts_with('{') => match serde_json::from_str(s) {
            Ok(Value::Object(m)) => Some(m),
            _ => None,
        },
        _ => None,
    };
    let get = |m: &serde_json::Map<String, Value>, k: &str| m.get(k).and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    legacy.map(|m| (get(&m, "model"), get(&m, "effort"), get(&m, "provider"))).unwrap_or_default()
}

/// "claude-sonnet-4-6 · high effort · Anthropic", leaving out whatever is unknown.
pub fn agent_line(node: &Node) -> Option<String> {
    let (model, effort, provider) = agent_fields(node);
    let parts: Vec<String> = [model, if effort.is_empty() { effort } else { format!("{effort} effort") }, provider]
        .into_iter().filter(|p| !p.is_empty()).collect();
    (!parts.is_empty()).then(|| parts.join(" · "))
}

/// The model that wrote the node, if known.
pub fn agent_model(node: &Node) -> Option<String> {
    Some(agent_fields(node).0).filter(|m| !m.is_empty())
}

/// The node's own text: the detail string, or its "text" when the detail holds metadata.
pub fn detail_text(node: &Node) -> String {
    match &node.detail {
        Value::String(s) => match serde_json::from_str::<Value>(s) {
            Ok(Value::Object(m)) if s.trim_start().starts_with('{') =>
                m.get("text").and_then(|v| v.as_str()).unwrap_or(s).to_string(),
            _ => s.clone(),
        },
        Value::Object(m) => m.get("text").and_then(|v| v.as_str()).unwrap_or("").to_string(),
        other => other.to_string(),
    }
}

// ── File I/O ───────────────────────────────────────────────────────────────

pub fn load(path: &Path) -> Result<Graph, String> {
    let text = fs::read_to_string(path)
        .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("cannot parse graph: {e}"))
}

/// Write the whole graph. Atomic (temp file + rename) so a reader never sees half a file.
/// Callers that change an existing graph should use `update`, which also takes the lock.
pub fn save(path: &Path, graph: &Graph) -> Result<(), String> {
    let json = serde_json::to_string_pretty(graph)
        .map_err(|e| format!("cannot serialize graph: {e}"))?;
    let tmp = path.with_file_name(format!(".graph.app.{}.tmp", std::process::id()));
    fs::write(&tmp, json).map_err(|e| format!("cannot write {}: {e}", tmp.display()))?;
    fs::rename(&tmp, path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("cannot save {}: {e}", path.display())
    })
}

/// Change the graph on disk: lock, re-read, apply `change`, save. Working on a fresh read
/// means nodes agents pushed since the app last loaded are kept. Returns the saved graph.
pub fn update(path: &Path, change: impl FnOnce(&mut Graph)) -> Result<Graph, String> {
    let _lock = GraphLock::acquire(path)?;
    let mut graph = load(path)?;
    change(&mut graph);
    save(path, &graph)?;
    Ok(graph)
}

/// Same lock file as the `trace` CLI uses (`.graph.lock` next to the graph), with the same
/// rules: wait up to 10 s, and take over a lock older than 30 s (a crashed process).
struct GraphLock { path: std::path::PathBuf }

impl GraphLock {
    fn acquire(graph: &Path) -> Result<Self, String> {
        use std::io::Write;
        use std::time::{Duration, Instant};
        let path = graph.with_file_name(".graph.lock");
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            match fs::OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(mut f) => {
                    let _ = write!(f, "{}", std::process::id());
                    return Ok(Self { path });
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    let stale = fs::metadata(&path).and_then(|m| m.modified()).ok()
                        .and_then(|t| t.elapsed().ok())
                        .is_some_and(|age| age > Duration::from_secs(30));
                    if stale { let _ = fs::remove_file(&path); continue; }
                    if Instant::now() > deadline {
                        return Err(format!("{} is held by another trace command", path.display()));
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(e) => return Err(format!("cannot create {}: {e}", path.display())),
            }
        }
    }
}

impl Drop for GraphLock {
    fn drop(&mut self) { let _ = fs::remove_file(&self.path); }
}

/// Ensure each agent in meta.claudes has a root node wired to their nodes.
/// Returns true if any changes were made.
pub fn ensure_root_nodes(graph: &mut Graph) -> bool {
    let claudes: Vec<String> = graph.meta.claudes.clone();
    let mut changed = false;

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
                summary: format!("Agent: {name}"),
                detail: Value::String(format!("Root identity node for agent '{name}'")),
                created_by: name.clone(),
                timestamp: Utc::now().to_rfc3339(),
                updated_at: None,
                connects: vec![],
                status: NodeStatus::InProgress,
                tags: vec!["root".to_string()],
                agent: None,
                plan_version: None,
                plan_history: None,
                changes_node: None,
            });
            changed = true;
        }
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

pub fn safeguard_count(graph: &Graph) -> usize {
    graph.nodes.values()
        .filter(|n| n.node_type == NodeType::Safeguard)
        .count()
}

pub fn is_safeguard(node: &Node) -> bool {
    node.node_type == NodeType::Safeguard
}

// ── Visual helpers ─────────────────────────────────────────────────────────

pub fn type_color(t: &NodeType) -> Color32 {
    match t {
        NodeType::Code        => Color32::from_rgb(0x1a, 0x6b, 0x8a),
        NodeType::Decision    => Color32::from_rgb(0x8a, 0x4f, 0x1a),
        NodeType::Research    => Color32::from_rgb(0x2d, 0x6b, 0x3a),
        NodeType::Error       => Color32::from_rgb(0x8a, 0x1a, 0x1a),
        NodeType::Discovery   => Color32::from_rgb(0x7a, 0x7a, 0x1a),
        NodeType::Plan        => Color32::from_rgb(0x5a, 0x2d, 0x7a),
        NodeType::Handoff     => Color32::from_rgb(0x4a, 0x4a, 0x4a),
        // v2 types
        NodeType::Safeguard   => Color32::from_rgb(0xff, 0x33, 0x33),
        NodeType::PlanChange  => Color32::from_rgb(0xff, 0x88, 0x00),
        NodeType::ContextLimit => Color32::from_rgb(0xff, 0xaa, 0x00),
        NodeType::ModelSwitch => Color32::from_rgb(0x00, 0xcc, 0xff),
        NodeType::Human       => Color32::from_rgb(0xf5, 0xf0, 0xe8),
        NodeType::Benchmark   => Color32::from_rgb(0x00, 0xbb, 0xaa),
    }
}

pub fn type_color_by_name(name: &str) -> Color32 {
    match name {
        "code"          => type_color(&NodeType::Code),
        "decision"      => type_color(&NodeType::Decision),
        "research"      => type_color(&NodeType::Research),
        "error"         => type_color(&NodeType::Error),
        "discovery"     => type_color(&NodeType::Discovery),
        "plan"          => type_color(&NodeType::Plan),
        "handoff"       => type_color(&NodeType::Handoff),
        "safeguard"     => type_color(&NodeType::Safeguard),
        "plan_change"   => type_color(&NodeType::PlanChange),
        "context_limit" => type_color(&NodeType::ContextLimit),
        "model_switch"  => type_color(&NodeType::ModelSwitch),
        "human"         => type_color(&NodeType::Human),
        "benchmark"     => type_color(&NodeType::Benchmark),
        _               => Color32::from_gray(60),
    }
}

pub fn node_color(node: &Node, claudes: &[String]) -> Color32 {
    // Safeguard is always full bright red — no agent tinting
    if node.node_type == NodeType::Safeguard {
        return type_color(&NodeType::Safeguard);
    }
    let base = type_color(&node.node_type);
    let idx = claudes.iter().position(|c| c == &node.created_by).unwrap_or(0);
    if idx == 0 { base } else { desaturate(base, 0.85_f32.powi(idx as i32)) }
}

pub fn node_radius(node_id: &str, graph: &Graph, back_links: &HashMap<String, Vec<String>>) -> f32 {
    let out = graph.nodes.get(node_id).map(|n| n.connects.len()).unwrap_or(0);
    let inn = back_links.get(node_id).map(|v| v.len()).unwrap_or(0);
    let base = (4.0 + (out + inn) as f32).clamp(6.0, 18.0);
    // Plan nodes are 1.5× larger
    if graph.nodes.get(node_id).map(|n| n.node_type == NodeType::Plan).unwrap_or(false) {
        (base * 1.5).min(28.0)
    } else {
        base
    }
}

pub fn node_opacity(node: &Node) -> f32 {
    // Safeguards are always full opacity
    if node.node_type == NodeType::Safeguard { return 1.0; }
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
        ("code",          Color32::from_rgb(0x1a, 0x6b, 0x8a)),
        ("decision",      Color32::from_rgb(0x8a, 0x4f, 0x1a)),
        ("research",      Color32::from_rgb(0x2d, 0x6b, 0x3a)),
        ("error",         Color32::from_rgb(0x8a, 0x1a, 0x1a)),
        ("discovery",     Color32::from_rgb(0x7a, 0x7a, 0x1a)),
        ("plan",          Color32::from_rgb(0x5a, 0x2d, 0x7a)),
        ("handoff",       Color32::from_rgb(0x4a, 0x4a, 0x4a)),
        // v2 (no filter pills — rendered separately)
        ("safeguard",     Color32::from_rgb(0xff, 0x33, 0x33)),
        ("plan_change",   Color32::from_rgb(0xff, 0x88, 0x00)),
        ("context_limit", Color32::from_rgb(0xff, 0xaa, 0x00)),
        ("model_switch",  Color32::from_rgb(0x00, 0xcc, 0xff)),
        ("human",         Color32::from_rgb(0xf5, 0xf0, 0xe8)),
        ("benchmark",     Color32::from_rgb(0x00, 0xbb, 0xaa)),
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
        if t < 1.0/6.0 { return p + (q-p)*6.0*t; }
        if t < 0.5     { return q; }
        if t < 2.0/3.0 { return p + (q-p)*(2.0/3.0-t)*6.0; }
        p
    }
    Color32::from_rgb(
        (hue_rgb(p, q, h + 1.0/3.0) * 255.0).round() as u8,
        (hue_rgb(p, q, h)            * 255.0).round() as u8,
        (hue_rgb(p, q, h - 1.0/3.0) * 255.0).round() as u8,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Duration, Utc};

    fn temp_graph(tag: &str, nodes: Vec<Node>) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("trace-app-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("graph.json");
        fs::write(&path, serde_json::to_string(&make_graph(nodes)).unwrap()).unwrap();
        path
    }

    fn with_agent(model: &str, effort: Option<&str>, provider: &str) -> Node {
        let mut n = make_node("node_009", vec![]);
        n.node_type = NodeType::Safeguard;
        n.agent = Some(NodeAgentMeta {
            name: "backend".into(), model: model.into(), provider: provider.into(),
            effort: effort.map(String::from), context_window_used: None, context_window_max: None, session_id: None,
        });
        n
    }

    #[test]
    fn agent_line_joins_model_effort_and_provider() {
        let n = with_agent("claude-sonnet-4-6", Some("high"), "Anthropic");
        assert_eq!(agent_line(&n).as_deref(), Some("claude-sonnet-4-6 · high effort · Anthropic"));
        assert_eq!(agent_model(&n).as_deref(), Some("claude-sonnet-4-6"));
    }

    #[test]
    fn agent_line_skips_what_is_missing() {
        assert_eq!(agent_line(&with_agent("", Some("low"), "Anthropic")).as_deref(), Some("low effort · Anthropic"));
        assert_eq!(agent_line(&with_agent("m", None, "")).as_deref(), Some("m"));
        assert_eq!(agent_line(&with_agent("", None, "")), None);
        assert_eq!(agent_line(&make_node("node_001", vec![])), None);
    }

    #[test]
    fn agent_line_reads_older_nodes_that_kept_it_in_the_detail() {
        // Earlier CLI versions stored {"text", "model", ...} as a JSON string in `detail`.
        let mut n = make_node("node_002", vec![]);
        n.detail = Value::String(r#"{"text":"refused","model":"opus","effort":"max","provider":"Anthropic"}"#.into());
        assert_eq!(agent_line(&n).as_deref(), Some("opus · max effort · Anthropic"));
        assert_eq!(detail_text(&n), "refused");
        let mut o = make_node("node_003", vec![]);
        o.detail = serde_json::json!({ "text": "t", "model": "m2" });
        assert_eq!(agent_model(&o).as_deref(), Some("m2"));
        assert_eq!(detail_text(&make_node("node_004", vec![])), "test");
    }

    #[test]
    fn update_keeps_nodes_written_since_the_app_loaded() {
        let path = temp_graph("keep", vec![make_node("node_001", vec![])]);
        // An agent pushes node_002 after the app loaded the file.
        let mut on_disk = load(&path).unwrap();
        on_disk.nodes.insert("node_002".into(), make_node("node_002", vec![]));
        fs::write(&path, serde_json::to_string(&on_disk).unwrap()).unwrap();
        // The app edits node_001.
        let after = update(&path, |g| {
            if let Some(n) = g.nodes.get_mut("node_001") { n.summary = "edited".into(); }
        }).unwrap();
        let reread = load(&path).unwrap();
        assert!(reread.nodes.contains_key("node_002"), "the agent's push was lost");
        assert_eq!(reread.nodes["node_001"].summary, "edited");
        assert_eq!(after.nodes.len(), 2);
        assert!(!path.with_file_name(".graph.lock").exists());
    }

    #[test]
    fn update_waits_for_a_cli_holding_the_lock() {
        let path = temp_graph("wait", vec![make_node("node_001", vec![])]);
        let lock = path.with_file_name(".graph.lock");
        fs::write(&lock, "12345").unwrap();
        let l2 = lock.clone();
        let t = std::thread::spawn(move || { std::thread::sleep(std::time::Duration::from_millis(120)); fs::remove_file(l2).unwrap(); });
        let start = std::time::Instant::now();
        update(&path, |g| { g.nodes.remove("node_001"); }).unwrap();
        assert!(start.elapsed() >= std::time::Duration::from_millis(100), "did not wait for the lock");
        t.join().unwrap();
        assert!(load(&path).unwrap().nodes.is_empty());
    }

    fn make_node(id: &str, connects: Vec<String>) -> Node {
        Node {
            id: id.to_string(),
            node_type: NodeType::Code,
            summary: "test".to_string(),
            detail: Value::String("test".to_string()),
            created_by: "claude-A".to_string(),
            timestamp: Utc::now().to_rfc3339(),
            updated_at: None,
            connects,
            status: NodeStatus::InProgress,
            tags: vec![],
            agent: None,
            plan_version: None,
            plan_history: None,
            changes_node: None,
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
                schema_version: "2".to_string(),
                agents: HashMap::new(),
                total_safeguards: 0,
                plan_count: 0,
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
    fn test_safeguard_always_opaque() {
        let ts = (Utc::now() - Duration::hours(48)).to_rfc3339();
        let mut node = make_node("node_001", vec![]);
        node.timestamp = ts;
        node.node_type = NodeType::Safeguard;
        assert_eq!(node_opacity(&node), 1.0, "safeguard nodes must always be fully opaque");
    }

    #[test]
    fn test_back_links() {
        let n1 = make_node("node_001", vec![]);
        let n2 = make_node("node_002", vec!["node_001".to_string()]);
        let graph = make_graph(vec![n1, n2]);
        let bl = back_links(&graph);
        assert!(
            bl.get("node_001").map(|v| v.contains(&"node_002".to_string())).unwrap_or(false),
        );
    }

    #[test]
    fn test_unknown_connect_skipped() {
        let n2 = make_node("node_002", vec!["node_999".to_string()]);
        let graph = make_graph(vec![n2]);
        let bl = back_links(&graph);
        assert!(bl.get("node_999").is_none());
    }

    #[test]
    fn test_detail_value_roundtrip() {
        let node = make_node("node_001", vec![]);
        let json = serde_json::to_string(&node).unwrap();
        let back: Node = serde_json::from_str(&json).unwrap();
        assert_eq!(node_detail_text(&back), "test");
    }
}
