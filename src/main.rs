// Licensed under the Elastic License 2.0
// See LICENSE.md for details

use std::collections::HashMap;
use std::fmt;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use anyhow::{bail, Context, Result};
use chrono::{DateTime, Utc};
use clap::{Parser, Subcommand, ValueEnum};
use serde::{Deserialize, Serialize};

// ── Registry types ────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ProjectEntry {
    name: String,
    path: String,
    graph: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    parent: Option<String>,
    last_active: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    color: Option<String>,   // hex string, e.g. "#4a9eff"
    #[serde(skip_serializing_if = "Option::is_none")]
    icon: Option<String>,    // single emoji
    #[serde(skip_serializing_if = "Option::is_none")]
    description: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Default)]
struct Registry {
    projects: Vec<ProjectEntry>,
}

fn registry_path() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
    PathBuf::from(home).join(".trace").join("projects.json")
}

fn read_registry() -> Registry {
    let path = registry_path();
    if !path.exists() {
        return Registry::default();
    }
    fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn write_registry(reg: &Registry) {
    let path = registry_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(reg) {
        let tmp = path.with_extension("tmp");
        if fs::write(&tmp, json).is_ok() {
            let _ = fs::rename(&tmp, &path);
        }
    }
}

fn register_project(name: &str, proj_path: &str, graph: &str) {
    register_project_with_parent(name, proj_path, graph, None);
}

fn register_project_with_parent(name: &str, proj_path: &str, graph: &str, parent: Option<String>) {
    let mut reg = read_registry();
    if let Some(entry) = reg.projects.iter_mut().find(|e| e.path == proj_path) {
        entry.last_active = now_iso();
        if parent.is_some() && entry.parent.is_none() {
            entry.parent = parent;
        }
    } else {
        reg.projects.push(ProjectEntry {
            name: name.to_string(),
            path: proj_path.to_string(),
            graph: graph.to_string(),
            parent,
            last_active: now_iso(),
            color: None,
            icon: None,
            description: None,
        });
    }
    write_registry(&reg);
}

/// Scan immediate subdirectories of `dir` for .trace/graph.json subprojects.
fn scan_subprojects(dir: &str) {
    let parent_path = dir;
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            if !entry.file_type().map(|t| t.is_dir()).unwrap_or(false) { continue; }
            let sub_path = entry.path();
            let graph_path = sub_path.join(".trace").join("graph.json");
            if graph_path.exists() {
                let sub_name = sub_path.file_name()
                    .and_then(|n| n.to_str()).unwrap_or("project").to_string();
                let graph_str = match graph_path.to_str() {
                    Some(s) => s.to_string(),
                    None => { continue; }
                };
                let sub_str = match sub_path.to_str() {
                    Some(s) => s.to_string(),
                    None => { continue; }
                };
                register_project_with_parent(
                    &sub_name, &sub_str, &graph_str,
                    Some(parent_path.to_string()),
                );
            }
        }
    }
}

fn update_last_active(graph: &str) {
    let mut reg = read_registry();
    if let Some(entry) = reg.projects.iter_mut().find(|e| e.graph == graph) {
        entry.last_active = now_iso();
        write_registry(&reg);
    }
}

// ── Types ────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize, ValueEnum)]
#[serde(rename_all = "snake_case")]
enum NodeType {
    Code,
    Decision,
    Research,
    Error,
    Discovery,
    Plan,
    Handoff,
    // v0.3 extended types
    Safeguard,
    #[value(name = "plan_change",   alias = "plan-change")]
    PlanChange,
    #[value(name = "context_limit", alias = "context-limit")]
    ContextLimit,
    #[value(name = "model_switch",  alias = "model-switch")]
    ModelSwitch,
    Human,
    Benchmark,
}

impl fmt::Display for NodeType {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let s = match self {
            Self::Code         => "code",
            Self::Decision     => "decision",
            Self::Research     => "research",
            Self::Error        => "error",
            Self::Discovery    => "discovery",
            Self::Plan         => "plan",
            Self::Handoff      => "handoff",
            Self::Safeguard    => "safeguard",
            Self::PlanChange   => "plan_change",
            Self::ContextLimit => "context_limit",
            Self::ModelSwitch  => "model_switch",
            Self::Human        => "human",
            Self::Benchmark    => "benchmark",
        };
        write!(f, "{s}")
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum NodeStatus {
    InProgress,
    #[default]
    Done,
    Blocked,
    Transferred,
}

impl fmt::Display for NodeStatus {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::InProgress => write!(f, "in-progress"),
            Self::Done => write!(f, "done"),
            Self::Blocked => write!(f, "blocked"),
            Self::Transferred => write!(f, "transferred"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Node {
    id: String,
    #[serde(rename = "type")]
    node_type: NodeType,
    summary: String,
    detail: String,
    created_by: String,
    timestamp: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    updated_at: Option<String>,
    #[serde(default)]
    connects: Vec<String>,
    status: NodeStatus,
    #[serde(default)]
    tags: Vec<String>,
    /// Which agent/model wrote the node, from TRACE_MODEL / TRACE_EFFORT / TRACE_PROVIDER.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    agent: Option<serde_json::Value>,
    /// Fields other tools write (the app's plan_version, …). Kept as-is on save.
    #[serde(flatten)]
    extra: serde_json::Map<String, serde_json::Value>,
}

#[derive(Debug, Serialize, Deserialize)]
struct GraphMeta {
    project: String,
    created: String,
    #[serde(default)]
    claudes: Vec<String>,
    node_counter: u64,
    #[serde(default = "default_schema_version")]
    schema_version: String,
}

fn default_schema_version() -> String {
    "1".to_string()
}

#[derive(Debug, Serialize, Deserialize)]
struct Graph {
    meta: GraphMeta,
    nodes: HashMap<String, Node>,
}

#[derive(Serialize)]
struct ContextNode {
    id: String,
    #[serde(rename = "type")]
    node_type: String,
    summary: String,
    connects: Vec<String>,
    status: String,
}

#[derive(Serialize)]
struct ContextOutput {
    task: String,
    hot: Vec<ContextNode>,
    warm: Vec<ContextNode>,
}

// ── CLI ──────────────────────────────────────────────────────────────────────

#[derive(Parser)]
#[command(name = "trace", about = "Semantic knowledge graph for Claude sessions")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Initialize a new graph.json in the current directory
    Init {
        #[arg(long)]
        project: String,
        /// Overwrite an existing graph (deletes all nodes)
        #[arg(long)]
        force: bool,
    },
    /// Push a new node to the graph
    Push {
        #[arg(long)]
        r#type: NodeType,
        /// One-line summary (max 15 words)
        #[arg(long)]
        summary: String,
        /// Full detail text; use - to read from stdin
        #[arg(long)]
        detail: String,
        /// Node IDs this node depends on / follows from (repeatable)
        #[arg(long, num_args = 0..)]
        connects: Vec<String>,
        /// Claude instance ID (defaults to $TRACE_CLAUDE_ID)
        #[arg(long)]
        by: Option<String>,
        /// Tags (repeatable)
        #[arg(long, num_args = 0..)]
        tags: Vec<String>,
    },
    /// Pull a node's full detail
    Pull { node_id: String },
    /// Fuzzy search nodes by keywords
    Request {
        #[arg(long)]
        query: String,
        /// Maximum number of results
        #[arg(long, default_value = "5")]
        top: usize,
        /// Include first line of detail in results
        #[arg(long)]
        full: bool,
    },
    /// Show graph statistics
    Status,
    /// List all nodes with one-line summaries
    List,
    /// Mark a handoff between Claude instances
    Handoff {
        /// Source Claude instance ID
        #[arg(long)]
        from: String,
        /// Destination Claude instance ID
        #[arg(long)]
        to: String,
    },
    /// Remove a single node and its references from the graph
    Delete {
        node_id: String,
    },
    /// Wipe all nodes from the graph (requires --confirm)
    Reset {
        /// Preserve project name, agents list, and node counter
        #[arg(long)]
        keep_meta: bool,
        /// Required safety flag to prevent accidental use
        #[arg(long)]
        confirm: bool,
    },
    /// Export the graph as readable text
    Export {
        #[arg(long, default_value = "markdown")]
        format: String,
    },
    /// Start the Trace HTTP API server (5 protocol endpoints)
    Serve {
        #[arg(long, default_value = "7384")]
        port: u16,
        #[arg(long, default_value = "127.0.0.1")]
        host: String,
    },
    /// Score nodes against a task (keyword overlap + recency + connectivity)
    Score {
        #[arg(long)]
        task: String,
        /// Number of results
        #[arg(long, default_value = "10")]
        top: usize,
    },
    /// Return compact context for a task (hot: last 5 nodes, warm: top 5 by score)
    Context {
        #[arg(long)]
        task: String,
    },
}

// ── File I/O ─────────────────────────────────────────────────────────────────

/// Walk up from CWD looking for `.trace/graph.json`.
/// Falls back to legacy `graph.json` in the same directory.
/// Returns `CWD/.trace/graph.json` if nothing is found.
fn find_graph_path() -> PathBuf {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let mut dir: &Path = &cwd;
    loop {
        let new_path = dir.join(".trace").join("graph.json");
        if new_path.exists() {
            return new_path;
        }
        let legacy = dir.join("graph.json");
        if legacy.exists() {
            return legacy;
        }
        match dir.parent() {
            Some(p) => dir = p,
            None => break,
        }
    }
    cwd.join(".trace").join("graph.json")
}

fn migrate_graph_types(content: &str) -> String {
    // Normalize old hyphen-form type names to canonical snake_case
    content
        .replace("\"context-limit\"", "\"context_limit\"")
        .replace("\"model-switch\"",  "\"model_switch\"")
        .replace("\"plan-change\"",   "\"plan_change\"")
}

fn load_graph(path: &Path) -> Result<Graph> {
    if !path.exists() {
        bail!(
            "No graph found at {}.\n\
             Run: trace init --project <name>",
            path.display()
        );
    }
    let content = fs::read_to_string(path)
        .with_context(|| format!("Failed to read {}", path.display()))?;
    let content = migrate_graph_types(&content);
    serde_json::from_str(&content)
        .with_context(|| format!("Failed to parse {}", path.display()))
}

/// Held from load to save by every command that changes the graph, so agents pushing at
/// the same moment can't overwrite each other's nodes. It's a lock file next to the graph;
/// one left behind by a crashed process (older than 30 s) is taken over.
struct GraphLock { path: PathBuf }

impl GraphLock {
    fn acquire(graph: &Path) -> Result<Self> {
        use std::time::{Duration, Instant};
        let path = graph.with_file_name(".graph.lock");
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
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
                        bail!("{} is held by another trace command. If none is running, delete that file.", path.display());
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(e) => return Err(e).with_context(|| format!("Failed to create {}", path.display())),
            }
        }
    }
}

impl Drop for GraphLock {
    fn drop(&mut self) { let _ = fs::remove_file(&self.path); }
}

fn save_graph(graph: &Graph, path: &Path) -> Result<()> {
    let content = serde_json::to_string_pretty(graph)?;
    let pid = std::process::id();
    let tmp = path.with_file_name(format!(".graph.{}.tmp", pid));
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)
        .and_then(|mut f| f.write_all(content.as_bytes()))
        .with_context(|| format!("Failed to write {}", tmp.display()))?;
    fs::rename(&tmp, path)
        .with_context(|| format!("Failed to rename {} → {}", tmp.display(), path.display()))
}

fn now_iso() -> String {
    Utc::now().to_rfc3339()
}

// ── Helpers ───────────────────────────────────────────────────────────────────

fn resolve_claude_id(by: Option<String>) -> Result<String> {
    if let Some(id) = by {
        return Ok(id);
    }
    Ok(std::env::var("TRACE_CLAUDE_ID").unwrap_or_else(|_| "claude".to_string()))
}

fn resolve_detail(detail: &str) -> Result<String> {
    if detail == "-" {
        let mut buf = String::new();
        io::stdin().read_to_string(&mut buf)?;
        Ok(buf.trim().to_string())
    } else {
        Ok(detail.to_string())
    }
}

fn node_id(counter: u64) -> String {
    format!("node_{:03}", counter)
}

// ── Commands ──────────────────────────────────────────────────────────────────

fn cmd_init(project: &str, path: &Path, force: bool) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("Failed to create directory {}", parent.display()))?;
    }
    if path.exists() {
        if force {
            fs::remove_file(path)
                .with_context(|| format!("Failed to remove {}", path.display()))?;
        } else {
            bail!("{} already exists. Use --force to reinitialize.", path.display());
        }
    }
    let graph = Graph {
        meta: GraphMeta {
            project: project.to_string(),
            created: now_iso(),
            claudes: vec![],
            node_counter: 0,
            schema_version: "1".to_string(),
        },
        nodes: HashMap::new(),
    };
    save_graph(&graph, path)?;
    let abs_graph = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let abs_proj  = abs_graph.parent()
        .and_then(|p| p.parent())
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|| ".".to_string());
    register_project(project, &abs_proj, &abs_graph.to_string_lossy());
    // Also scan for subprojects in this directory
    scan_subprojects(&abs_proj);
    println!("Initialized Trace graph: {}", project);
    println!("Graph: {}", abs_graph.display());
    Ok(())
}

/// The `agent` object for a node: who pushed it plus whatever of TRACE_MODEL, TRACE_EFFORT,
/// TRACE_PROVIDER, TRACE_SESSION_ID, TRACE_CONTEXT_USED/MAX is set. None when none of them is.
fn agent_from_env(by: &str) -> Option<serde_json::Value> {
    let var = |k: &str| std::env::var(k).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
    let mut obj = serde_json::Map::new();
    for (env, key) in [("TRACE_MODEL", "model"), ("TRACE_EFFORT", "effort"),
                       ("TRACE_PROVIDER", "provider"), ("TRACE_SESSION_ID", "session_id")] {
        if let Some(v) = var(env) { obj.insert(key.into(), v.into()); }
    }
    for (env, key) in [("TRACE_CONTEXT_USED", "context_window_used"), ("TRACE_CONTEXT_MAX", "context_window_max")] {
        if let Some(n) = var(env).and_then(|v| v.parse::<u64>().ok()) { obj.insert(key.into(), n.into()); }
    }
    if obj.is_empty() { return None; }
    obj.insert("name".into(), by.into());
    Some(serde_json::Value::Object(obj))
}

fn cmd_push(
    node_type: NodeType,
    summary: &str,
    detail: &str,
    connects: Vec<String>,
    created_by: &str,
    tags: Vec<String>,
    path: &Path,
) -> Result<()> {
    let word_count = summary.split_whitespace().count();
    if word_count > 15 {
        eprintln!("Warning: summary exceeds 15 words ({} words)", word_count);
    }

    let _lock = GraphLock::acquire(path)?;
    let mut graph = load_graph(path)?;

    for conn in &connects {
        if !graph.nodes.contains_key(conn) {
            bail!("Node '{}' not found in graph", conn);
        }
    }

    graph.meta.node_counter += 1;
    let id = node_id(graph.meta.node_counter);

    if !created_by.is_empty() && !graph.meta.claudes.contains(&created_by.to_string()) {
        graph.meta.claudes.push(created_by.to_string());
    }


    let n = Node {
        id: id.clone(),
        node_type,
        summary: summary.to_string(),
        detail: detail.to_string(),
        created_by: created_by.to_string(),
        timestamp: now_iso(),
        updated_at: None,
        connects,
        status: NodeStatus::default(),
        tags,
        agent: agent_from_env(created_by),
        extra: Default::default(),
    };

    graph.nodes.insert(id.clone(), n);
    save_graph(&graph, path)?;
    update_last_active(&path.to_string_lossy());
    println!("{}", id);
    Ok(())
}

fn cmd_pull(node_id: &str, path: &Path) -> Result<()> {
    let graph = load_graph(path)?;
    let node = graph
        .nodes
        .get(node_id)
        .with_context(|| format!("Node '{}' not found", node_id))?;

    println!("ID:         {}", node.id);
    println!("Type:       {}", node.node_type);
    println!("Status:     {}", node.status);
    println!("Created by: {}", node.created_by);
    println!("Timestamp:  {}", node.timestamp);
    if let Some(updated) = &node.updated_at {
        println!("Updated:    {}", updated);
    }
    println!();
    println!("Summary: {}", node.summary);
    println!();
    println!("Detail:");
    println!("{}", node.detail);

    if !node.connects.is_empty() {
        println!();
        println!("Connects to: {}", node.connects.join(", "));
    }

    let mut back_links: Vec<&str> = graph
        .nodes
        .values()
        .filter(|n| n.connects.iter().any(|c| c == node_id))
        .map(|n| n.id.as_str())
        .collect();
    back_links.sort();

    if !back_links.is_empty() {
        println!("Connected from: {}", back_links.join(", "));
    }

    if !node.tags.is_empty() {
        println!("Tags: {}", node.tags.join(", "));
    }

    Ok(())
}

fn score_node(node: &Node, tokens: &[&str]) -> usize {
    let haystack = format!(
        "{} {} {}",
        node.summary.to_lowercase(),
        node.detail.to_lowercase(),
        node.tags.join(" ").to_lowercase()
    );
    tokens.iter().filter(|&&t| haystack.contains(t)).count()
}

// 0–10 points: decays from 10 (< 1 h) to 0 (> 30 days)
fn recency_score(timestamp: &str) -> u64 {
    let age_hours = DateTime::parse_from_rfc3339(timestamp)
        .map(|dt| (Utc::now() - dt.with_timezone(&Utc)).num_hours())
        .unwrap_or(i64::MAX);
    match age_hours {
        h if h < 1   => 10,
        h if h < 6   => 8,
        h if h < 24  => 6,
        h if h < 168 => 4,
        h if h < 720 => 2,
        _            => 0,
    }
}

// 0–10 points: total degree (in + out edges), capped at 10
fn degree_score(out: usize, in_degree: usize) -> u64 {
    (out as u64 + in_degree as u64).min(10)
}

fn precompute_in_degree(graph: &Graph) -> HashMap<String, usize> {
    let mut map: HashMap<String, usize> = HashMap::new();
    for node in graph.nodes.values() {
        for c in &node.connects {
            *map.entry(c.clone()).or_insert(0) += 1;
        }
    }
    map
}

// Composite: keyword hits × 100 + recency × 10 + degree
fn score_for_task(node: &Node, tokens: &[&str], in_degree: &HashMap<String, usize>) -> u64 {
    score_node(node, tokens) as u64 * 100
        + recency_score(&node.timestamp) * 10
        + degree_score(node.connects.len(), *in_degree.get(&node.id).unwrap_or(&0))
}

fn cmd_request(query: &str, top_n: usize, full: bool, path: &Path) -> Result<()> {
    let graph = load_graph(path)?;
    let lowered = query.to_lowercase();
    let tokens: Vec<&str> = lowered.split_whitespace().collect();

    if tokens.is_empty() {
        bail!("Query cannot be empty");
    }

    let mut scored: Vec<(usize, &Node)> = graph
        .nodes
        .values()
        .map(|n| (score_node(n, &tokens), n))
        .filter(|(s, _)| *s > 0)
        .collect();

    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.id.cmp(&b.1.id)));
    scored.truncate(top_n);

    if scored.is_empty() {
        println!("No nodes match: {}", query);
        return Ok(());
    }

    for (_, node) in &scored {
        println!("{} [{}] {}", node.id, node.node_type, node.summary);
        if full {
            if let Some(first_line) = node.detail.lines().next() {
                println!("  {}", first_line);
            }
            println!();
        }
    }

    Ok(())
}

fn cmd_status(path: &Path) -> Result<()> {
    let graph = load_graph(path)?;
    let total = graph.nodes.len();
    let mut by_type: HashMap<String, usize> = HashMap::new();
    let mut by_status: HashMap<String, usize> = HashMap::new();
    let mut latest_ts = String::new();
    let mut latest_id = String::new();

    for node in graph.nodes.values() {
        *by_type.entry(node.node_type.to_string()).or_insert(0) += 1;
        *by_status.entry(node.status.to_string()).or_insert(0) += 1;
        if node.timestamp > latest_ts {
            latest_ts = node.timestamp.clone();
            latest_id = node.id.clone();
        }
    }

    println!("Project:  {}", graph.meta.project);
    println!("Nodes:    {}", total);
    if !graph.meta.claudes.is_empty() {
        println!("Claudes:  {}", graph.meta.claudes.join(", "));
    }

    if !by_type.is_empty() {
        println!();
        println!("By type:");
        let mut v: Vec<_> = by_type.iter().collect();
        v.sort_by_key(|(k, _)| k.as_str());
        for (t, c) in v {
            println!("  {:12} {}", t, c);
        }
    }

    if !by_status.is_empty() {
        println!();
        println!("By status:");
        let mut v: Vec<_> = by_status.iter().collect();
        v.sort_by_key(|(k, _)| k.as_str());
        for (s, c) in v {
            println!("  {:12} {}", s, c);
        }
    }

    if !latest_id.is_empty() {
        println!();
        println!("Last node: {} at {}", latest_id, latest_ts);
    }

    Ok(())
}

fn cmd_list(path: &Path) -> Result<()> {
    let graph = load_graph(path)?;
    let mut nodes: Vec<&Node> = graph.nodes.values().collect();
    nodes.sort_by(|a, b| a.id.cmp(&b.id));
    for node in nodes {
        println!("{} [{}] {}", node.id, node.node_type, node.summary);
    }
    Ok(())
}

fn cmd_handoff(from_claude: &str, to_claude: &str, path: &Path) -> Result<()> {
    let _lock = GraphLock::acquire(path)?;
    let mut graph = load_graph(path)?;
    let now = now_iso();

    let mut transferred: Vec<String> = vec![];
    for node in graph.nodes.values_mut() {
        if node.created_by == from_claude && matches!(node.status, NodeStatus::InProgress) {
            node.status = NodeStatus::Transferred;
            node.updated_at = Some(now.clone());
            transferred.push(node.id.clone());
        }
    }
    transferred.sort();

    if !graph.meta.claudes.contains(&to_claude.to_string()) {
        graph.meta.claudes.push(to_claude.to_string());
    }

    graph.meta.node_counter += 1;
    let id = node_id(graph.meta.node_counter);

    let detail = if transferred.is_empty() {
        format!(
            "Handoff from {} to {}. No in-progress nodes to transfer.",
            from_claude, to_claude
        )
    } else {
        format!(
            "Handoff from {} to {}. Transferred: {}",
            from_claude,
            to_claude,
            transferred.join(", ")
        )
    };

    let handoff_node = Node {
        id: id.clone(),
        node_type: NodeType::Handoff,
        summary: format!("Handoff {} → {}", from_claude, to_claude),
        detail,
        created_by: from_claude.to_string(),
        timestamp: now,
        updated_at: None,
        connects: transferred.clone(),
        status: NodeStatus::Done,
        tags: vec![],
        agent: agent_from_env(from_claude),
        extra: Default::default(),
    };

    graph.nodes.insert(id.clone(), handoff_node);
    save_graph(&graph, path)?;

    println!("Created: {}", id);
    if !transferred.is_empty() {
        println!("Transferred: {}", transferred.join(", "));
    }

    Ok(())
}

fn cmd_delete(node_id: &str, path: &Path) -> Result<()> {
    let _lock = GraphLock::acquire(path)?;
    let mut graph = load_graph(path)?;
    let node = graph.nodes.remove(node_id)
        .with_context(|| format!("Node '{}' not found", node_id))?;
    // Remove all references to this node from other nodes' connects lists
    for n in graph.nodes.values_mut() {
        n.connects.retain(|c| c != node_id);
    }
    save_graph(&graph, path)?;
    println!("Deleted {}: {}", node_id, node.summary);
    Ok(())
}

fn cmd_reset(keep_meta: bool, confirm: bool, path: &Path) -> Result<()> {
    if !confirm {
        bail!("Pass --confirm to reset. This cannot be undone.");
    }
    let _lock = GraphLock::acquire(path)?;
    let mut graph = load_graph(path)?;
    let removed = graph.nodes.len();
    let project = graph.meta.project.clone();
    if keep_meta {
        graph.nodes.clear();
        graph.meta.node_counter = 0;
        save_graph(&graph, path)?;
        println!("Reset graph: {} ({} nodes removed, meta preserved)", project, removed);
    } else {
        let new_graph = Graph {
            meta: GraphMeta {
                project: project.clone(),
                created: now_iso(),
                claudes: vec![],
                node_counter: 0,
                schema_version: "1".to_string(),
            },
            nodes: HashMap::new(),
        };
        save_graph(&new_graph, path)?;
        println!("Reset graph: {} ({} nodes removed)", project, removed);
    }
    Ok(())
}

fn cmd_export(format: &str, path: &Path) -> Result<()> {
    let graph = load_graph(path)?;
    match format {
        "markdown" => {
            let mut nodes: Vec<&Node> = graph.nodes.values().collect();
            nodes.sort_by(|a, b| a.timestamp.cmp(&b.timestamp));

            println!("# Trace Export — {}", graph.meta.project);
            println!();
            println!("Generated: {}  |  Nodes: {}", now_iso(), nodes.len());
            println!();

            for node in nodes {
                println!("## {} — {}", node.id, node.summary);
                println!();
                println!("| Field | Value |");
                println!("|---|---|");
                println!("| Type | {} |", node.node_type);
                println!("| Status | {} |", node.status);
                println!("| Created by | {} |", node.created_by);
                println!("| Timestamp | {} |", node.timestamp);
                if !node.connects.is_empty() {
                    println!("| Connects to | {} |", node.connects.join(", "));
                }
                if !node.tags.is_empty() {
                    println!("| Tags | {} |", node.tags.join(", "));
                }
                println!();
                println!("{}", node.detail);
                println!();
                println!("---");
                println!();
            }
        }
        other => bail!("Unknown format: '{}'. Supported: markdown", other),
    }
    Ok(())
}

fn cmd_score(task: &str, top_n: usize, path: &Path) -> Result<()> {
    let graph = load_graph(path)?;
    if graph.nodes.is_empty() {
        println!("Graph is empty.");
        return Ok(());
    }
    let lowered = task.to_lowercase();
    let tokens: Vec<&str> = lowered.split_whitespace().collect();
    let in_degree = precompute_in_degree(&graph);

    let mut scored: Vec<(u64, &Node)> = graph.nodes.values()
        .map(|n| (score_for_task(n, &tokens, &in_degree), n))
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.id.cmp(&b.1.id)));
    scored.truncate(top_n);

    for (score, node) in &scored {
        println!("{} [{}] score={:4}  {}", node.id, node.node_type, score, node.summary);
    }
    Ok(())
}

fn cmd_context(task: &str, path: &Path) -> Result<()> {
    let graph = load_graph(path)?;

    // Hot layer: last 5 nodes by timestamp (always included)
    let mut by_time: Vec<&Node> = graph.nodes.values().collect();
    by_time.sort_by(|a, b| b.timestamp.cmp(&a.timestamp));
    let hot: Vec<&Node> = by_time.into_iter().take(5).collect();
    let hot_ids: std::collections::HashSet<&str> = hot.iter().map(|n| n.id.as_str()).collect();

    // Warm layer: top 5 by task score, excluding hot nodes
    let lowered = task.to_lowercase();
    let tokens: Vec<&str> = lowered.split_whitespace().collect();
    let in_degree = precompute_in_degree(&graph);
    let mut scored: Vec<(u64, &Node)> = graph.nodes.values()
        .filter(|n| !hot_ids.contains(n.id.as_str()))
        .map(|n| (score_for_task(n, &tokens, &in_degree), n))
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.id.cmp(&b.1.id)));
    let warm: Vec<&Node> = scored.into_iter().take(5).map(|(_, n)| n).collect();

    fn to_ctx(n: &Node) -> ContextNode {
        ContextNode {
            id: n.id.clone(),
            node_type: n.node_type.to_string(),
            summary: n.summary.clone(),
            connects: n.connects.clone(),
            status: n.status.to_string(),
        }
    }

    let output = ContextOutput {
        task: task.to_string(),
        hot: hot.iter().map(|n| to_ctx(n)).collect(),
        warm: warm.iter().map(|n| to_ctx(n)).collect(),
    };
    println!("{}", serde_json::to_string_pretty(&output)?);
    Ok(())
}

// ── HTTP API helpers ──────────────────────────────────────────────────────────

fn strip_query(url: &str) -> &str {
    url.splitn(2, '?').next().unwrap_or(url)
}

fn parse_query(url: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let qs = match url.splitn(2, '?').nth(1) {
        Some(s) => s,
        None => return map,
    };
    for pair in qs.split('&') {
        let mut kv = pair.splitn(2, '=');
        if let (Some(k), Some(v)) = (kv.next(), kv.next()) {
            map.insert(url_decode(k), url_decode(v));
        }
    }
    map
}

fn url_decode(s: &str) -> String {
    let s = s.replace('+', " ");
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '%' {
            let h1 = chars.next().and_then(|c| c.to_digit(16));
            let h2 = chars.next().and_then(|c| c.to_digit(16));
            match (h1, h2) {
                (Some(a), Some(b)) => {
                    if let Some(decoded) = char::from_u32(a * 16 + b) {
                        out.push(decoded);
                        continue;
                    }
                }
                _ => {}
            }
            out.push('%');
        } else {
            out.push(c);
        }
    }
    out
}

fn http_response(status: u16, body: String) -> tiny_http::Response<std::io::Cursor<Vec<u8>>> {
    let len = body.len();
    let ct: tiny_http::Header = "Content-Type: application/json".parse().unwrap();
    let cors: tiny_http::Header = "Access-Control-Allow-Origin: *".parse().unwrap();
    tiny_http::Response::new(
        tiny_http::StatusCode(status),
        vec![ct, cors],
        std::io::Cursor::new(body.into_bytes()),
        Some(len),
        None,
    )
}

// ── HTTP route handlers ───────────────────────────────────────────────────────

fn route_push(request: &mut tiny_http::Request, path: &Path) -> Result<String> {
    #[derive(Deserialize)]
    struct PushReq {
        #[serde(rename = "type")]
        node_type: NodeType,
        summary: String,
        #[serde(default)]
        detail: String,
        #[serde(default)]
        by: String,
        #[serde(default)]
        connects: Vec<String>,
        #[serde(default)]
        tags: Vec<String>,
    }

    const MAX_BODY: u64 = 1 << 20; // 1 MiB
    let mut body = String::new();
    request.as_reader().take(MAX_BODY).read_to_string(&mut body)?;
    let req: PushReq = serde_json::from_str(&body).context("Invalid JSON body")?;

    let created_by = if req.by.is_empty() {
        std::env::var("TRACE_CLAUDE_ID").unwrap_or_else(|_| "unknown".to_string())
    } else {
        req.by
    };

    let _lock = GraphLock::acquire(path)?;
    let mut graph = load_graph(path)?;
    for conn in &req.connects {
        if !graph.nodes.contains_key(conn) {
            bail!("Node '{}' not found", conn);
        }
    }
    graph.meta.node_counter += 1;
    let id = node_id(graph.meta.node_counter);
    if !created_by.is_empty() && !graph.meta.claudes.contains(&created_by) {
        graph.meta.claudes.push(created_by.clone());
    }
    graph.nodes.insert(id.clone(), Node {
        id: id.clone(),
        node_type: req.node_type,
        summary: req.summary,
        detail: req.detail,
        created_by,
        timestamp: now_iso(),
        updated_at: None,
        connects: req.connects,
        status: NodeStatus::default(),
        tags: req.tags,
        agent: None,
        extra: Default::default(),
    });
    save_graph(&graph, path)?;
    Ok(format!(r#"{{"id":"{}"}}"#, id))
}

fn route_context(url: &str, path: &Path) -> Result<String> {
    let params = parse_query(url);
    let task = params.get("task").cloned().unwrap_or_default();
    let graph = load_graph(path)?;

    let mut by_time: Vec<&Node> = graph.nodes.values().collect();
    by_time.sort_by(|a, b| b.timestamp.cmp(&a.timestamp));
    let hot: Vec<&Node> = by_time.into_iter().take(5).collect();
    let hot_ids: std::collections::HashSet<&str> = hot.iter().map(|n| n.id.as_str()).collect();

    let lowered = task.to_lowercase();
    let tokens: Vec<&str> = lowered.split_whitespace().collect();
    let in_degree = precompute_in_degree(&graph);
    let mut scored: Vec<(u64, &Node)> = graph.nodes.values()
        .filter(|n| !hot_ids.contains(n.id.as_str()))
        .map(|n| (score_for_task(n, &tokens, &in_degree), n))
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.id.cmp(&b.1.id)));
    let warm: Vec<&Node> = scored.into_iter().take(5).map(|(_, n)| n).collect();

    fn to_ctx(n: &Node) -> ContextNode {
        ContextNode {
            id: n.id.clone(),
            node_type: n.node_type.to_string(),
            summary: n.summary.clone(),
            connects: n.connects.clone(),
            status: n.status.to_string(),
        }
    }

    let hot_ctx: Vec<ContextNode> = hot.iter().map(|n| to_ctx(n)).collect();
    let warm_ctx: Vec<ContextNode> = warm.iter().map(|n| to_ctx(n)).collect();
    let total = graph.nodes.len();
    let agents = graph.meta.claudes.clone();

    Ok(serde_json::to_string_pretty(&serde_json::json!({
        "hot": hot_ctx,
        "warm": warm_ctx,
        "stats": { "total": total, "agents": agents }
    }))?)
}

fn route_node(endpoint: &str, path: &Path) -> Result<String> {
    let id = endpoint.trim_start_matches("/api/node/");
    if id.is_empty() {
        bail!("Missing node ID");
    }
    let graph = load_graph(path)?;
    let node = graph.nodes.get(id)
        .with_context(|| format!("Node '{}' not found", id))?;
    Ok(serde_json::to_string_pretty(node)?)
}

fn route_search(url: &str, path: &Path) -> Result<String> {
    let params = parse_query(url);
    let query = params.get("q").cloned().unwrap_or_default();
    let top_n: usize = params.get("top").and_then(|s| s.parse().ok()).unwrap_or(5);

    let graph = load_graph(path)?;
    let lowered = query.to_lowercase();
    let tokens: Vec<&str> = lowered.split_whitespace().collect();
    let in_degree = precompute_in_degree(&graph);

    let mut scored: Vec<(u64, &Node)> = graph.nodes.values()
        .map(|n| (score_for_task(n, &tokens, &in_degree), n))
        .filter(|(s, _)| *s > 0 || tokens.is_empty())
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.id.cmp(&b.1.id)));
    scored.truncate(top_n);

    let results: Vec<_> = scored.iter().map(|(score, n)| {
        serde_json::json!({ "id": n.id, "summary": n.summary, "score": score })
    }).collect();

    Ok(serde_json::to_string_pretty(&serde_json::json!({ "results": results }))?)
}

fn route_handoff(request: &mut tiny_http::Request, path: &Path) -> Result<String> {
    #[derive(Deserialize)]
    struct HandoffReq {
        from: String,
        to: String,
        #[serde(default)]
        summary: String,
    }

    const MAX_BODY: u64 = 1 << 20; // 1 MiB
    let mut body = String::new();
    request.as_reader().take(MAX_BODY).read_to_string(&mut body)?;
    let req: HandoffReq = serde_json::from_str(&body).context("Invalid JSON body")?;

    let mut graph = load_graph(path)?;
    let now = now_iso();

    let mut transferred: Vec<String> = vec![];
    for node in graph.nodes.values_mut() {
        if node.created_by == req.from && matches!(node.status, NodeStatus::InProgress) {
            node.status = NodeStatus::Transferred;
            node.updated_at = Some(now.clone());
            transferred.push(node.id.clone());
        }
    }
    transferred.sort();

    if !graph.meta.claudes.contains(&req.to) && graph.meta.claudes.len() < 100 {
        graph.meta.claudes.push(req.to.clone());
    }
    graph.meta.node_counter += 1;
    let id = node_id(graph.meta.node_counter);

    let summary = if req.summary.is_empty() {
        format!("Handoff {} → {}", req.from, req.to)
    } else {
        req.summary
    };
    let detail = if transferred.is_empty() {
        format!("Handoff from {} to {}. No in-progress nodes.", req.from, req.to)
    } else {
        format!("Handoff from {} to {}. Transferred: {}", req.from, req.to, transferred.join(", "))
    };

    graph.nodes.insert(id.clone(), Node {
        id: id.clone(),
        node_type: NodeType::Handoff,
        summary,
        detail,
        created_by: req.from.clone(),
        timestamp: now,
        updated_at: None,
        connects: transferred,
        status: NodeStatus::Done,
        tags: vec![],
        agent: None,
        extra: Default::default(),
    });
    save_graph(&graph, path)?;
    Ok(format!(r#"{{"id":"{}","type":"handoff"}}"#, id))
}

fn route_status(path: &Path) -> Result<String> {
    let graph = load_graph(path)?;
    let total  = graph.nodes.values().filter(|n| !n.id.starts_with("root_")).count();
    let mut by_type: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for n in graph.nodes.values() {
        if n.id.starts_with("root_") { continue; }
        *by_type.entry(n.node_type.to_string()).or_default() += 1;
    }
    let agents = &graph.meta.claudes;
    let safeguards = by_type.get("safeguard").copied().unwrap_or(0);
    Ok(format!(
        r#"{{"project":"{}","total_nodes":{},"agents":{},"safeguards":{},"schema_version":"{}","by_type":{}}}"#,
        graph.meta.project,
        total,
        serde_json::to_string(agents).unwrap_or_default(),
        safeguards,
        graph.meta.schema_version,
        serde_json::to_string(&by_type).unwrap_or_default(),
    ))
}

// ── serve command ─────────────────────────────────────────────────────────────

fn cmd_serve(port: u16, host: &str, graph_path: &Path) -> Result<()> {
    let addr = format!("{}:{}", host, port);
    let server = tiny_http::Server::http(&addr)
        .map_err(|e| anyhow::anyhow!("Failed to bind {} — {}", addr, e))?;

    println!("Trace API listening on http://{}", addr);
    println!("  POST /api/push       — record what you did");
    println!("  GET  /api/context    — get task-relevant memory  ?task=");
    println!("  GET  /api/node/:id   — full node detail");
    println!("  GET  /api/search     — keyword search            ?q=&top=");
    println!("  POST /api/handoff    — transfer between agents");
    println!("Press Ctrl+C to stop.");

    for mut request in server.incoming_requests() {
        let url = request.url().to_string();
        let method = request.method().as_str().to_uppercase();
        let endpoint = strip_query(&url).to_string();

        let (status, body) = match (method.as_str(), endpoint.as_str()) {
            ("POST", "/api/push") => {
                match route_push(&mut request, graph_path) {
                    Ok(j) => (200u16, j),
                    Err(e) => (400, format!(r#"{{"error":"{}"}}"#, e)),
                }
            }
            ("GET", "/api/context") => {
                match route_context(&url, graph_path) {
                    Ok(j) => (200, j),
                    Err(e) => (500, format!(r#"{{"error":"{}"}}"#, e)),
                }
            }
            ("GET", p) if p.starts_with("/api/node/") => {
                match route_node(&endpoint, graph_path) {
                    Ok(j) => (200, j),
                    Err(e) => (404, format!(r#"{{"error":"{}"}}"#, e)),
                }
            }
            ("GET", "/api/search") => {
                match route_search(&url, graph_path) {
                    Ok(j) => (200, j),
                    Err(e) => (500, format!(r#"{{"error":"{}"}}"#, e)),
                }
            }
            ("POST", "/api/handoff") => {
                match route_handoff(&mut request, graph_path) {
                    Ok(j) => (200, j),
                    Err(e) => (400, format!(r#"{{"error":"{}"}}"#, e)),
                }
            }
            ("OPTIONS", _) => {
                (200, r#"{}"#.to_string())
            }
            ("GET", "/api/status") => {
                match route_status(graph_path) {
                    Ok(j) => (200, j),
                    Err(e) => (500, format!(r#"{{"error":"{}"}}"#, e)),
                }
            }
            ("GET", "/api/nodes") => {
                match load_graph(graph_path) {
                    Ok(g) => {
                        let list: Vec<_> = g.nodes.values()
                            .filter(|n| !n.id.starts_with("root_"))
                            .map(|n| serde_json::json!({
                                "id": n.id,
                                "type": n.node_type.to_string(),
                                "summary": n.summary,
                                "created_by": n.created_by,
                                "timestamp": n.timestamp,
                            }))
                            .collect();
                        (200, serde_json::to_string(&list).unwrap_or_default())
                    }
                    Err(e) => (500, format!(r#"{{"error":"{}"}}"#, e)),
                }
            }
            ("GET", "/" ) | ("GET", "/api") => {
                (200, r#"{"name":"trace","version":"0.3.0","endpoints":["/api/push","/api/context","/api/node/:id","/api/nodes","/api/search","/api/handoff","/api/status"]}"#.to_string())
            }
            _ => (404, r#"{"error":"Not Found"}"#.to_string()),
        };

        if let Err(e) = request.respond(http_response(status, body)) {
            eprintln!("respond failed: {e}");
        }
    }

    Ok(())
}

// ── Entry Point ───────────────────────────────────────────────────────────────

fn main() -> Result<()> {
    let cli = Cli::parse();
    let path = find_graph_path();

    match cli.command {
        Commands::Init { project, force } => cmd_init(&project, &path, force),
        Commands::Push {
            r#type,
            summary,
            detail,
            connects,
            by,
            tags,
        } => {
            let created_by = resolve_claude_id(by)?;
            let detail = resolve_detail(&detail)?;
            cmd_push(r#type, &summary, &detail, connects, &created_by, tags, &path)
        }
        Commands::Pull { node_id } => cmd_pull(&node_id, &path),
        Commands::Request { query, top, full } => cmd_request(&query, top, full, &path),
        Commands::Status => cmd_status(&path),
        Commands::List => cmd_list(&path),
        Commands::Handoff { from, to } => cmd_handoff(&from, &to, &path),
        Commands::Delete { node_id } => cmd_delete(&node_id, &path),
        Commands::Reset { keep_meta, confirm } => cmd_reset(keep_meta, confirm, &path),
        Commands::Export { format } => cmd_export(&format, &path),
        Commands::Serve { port, host } => cmd_serve(port, &host, &path),
        Commands::Score { task, top } => cmd_score(&task, top, &path),
        Commands::Context { task } => cmd_context(&task, &path),
    }
}
