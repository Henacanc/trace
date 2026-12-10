use std::collections::HashMap;
use std::fmt;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{bail, Context, Result};
use chrono::{DateTime, Utc};
use clap::{Parser, Subcommand, ValueEnum};
use serde::{Deserialize, Serialize};

// ── Types ────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize, ValueEnum)]
#[serde(rename_all = "lowercase")]
enum NodeType {
    Code,
    Decision,
    Research,
    Error,
    Discovery,
    Plan,
    Handoff,
}

impl fmt::Display for NodeType {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Code => write!(f, "code"),
            Self::Decision => write!(f, "decision"),
            Self::Research => write!(f, "research"),
            Self::Error => write!(f, "error"),
            Self::Discovery => write!(f, "discovery"),
            Self::Plan => write!(f, "plan"),
            Self::Handoff => write!(f, "handoff"),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum NodeStatus {
    #[default]
    InProgress,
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
#[command(name = "synapse", about = "Semantic knowledge graph for Claude sessions")]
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
        /// Claude instance ID (defaults to $SYNAPSE_CLAUDE_ID)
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
    /// Export the graph as readable text
    Export {
        #[arg(long, default_value = "markdown")]
        format: String,
    },
    /// Start the UI visualizer server
    Serve {
        #[arg(long, default_value = "8765")]
        port: u16,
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

fn graph_path() -> PathBuf {
    PathBuf::from("graph.json")
}

fn load_graph(path: &Path) -> Result<Graph> {
    if !path.exists() {
        bail!(
            "No graph.json found.\n\
             Run: synapse init --project <name>"
        );
    }
    let content = fs::read_to_string(path)
        .with_context(|| format!("Failed to read {}", path.display()))?;
    serde_json::from_str(&content)
        .with_context(|| format!("Failed to parse {}", path.display()))
}

fn save_graph(graph: &Graph, path: &Path) -> Result<()> {
    let tmp = path.with_extension("tmp");
    if tmp.exists() {
        eprintln!("Warning: graph.tmp already exists — another write may be in flight");
    }
    let content = serde_json::to_string_pretty(graph)?;
    fs::write(&tmp, content)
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
    std::env::var("SYNAPSE_CLAUDE_ID")
        .context("Provide --by <id> or set the SYNAPSE_CLAUDE_ID environment variable")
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

fn cmd_init(project: &str, path: &Path) -> Result<()> {
    if path.exists() {
        bail!("graph.json already exists. Delete it first to reinitialize.");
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
    println!("Initialized Synapse graph: {}", project);
    println!(
        "Graph: {}",
        path.canonicalize()
            .unwrap_or_else(|_| path.to_path_buf())
            .display()
    );
    Ok(())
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
    };

    graph.nodes.insert(id.clone(), n);
    save_graph(&graph, path)?;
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
fn degree_score(node_id: &str, graph: &Graph) -> u64 {
    let out = graph.nodes[node_id].connects.len() as u64;
    let inn = graph.nodes.values()
        .filter(|n| n.connects.iter().any(|c| c == node_id))
        .count() as u64;
    (out + inn).min(10)
}

// Composite: keyword hits × 100 + recency × 10 + degree
fn score_for_task(node: &Node, tokens: &[&str], graph: &Graph) -> u64 {
    score_node(node, tokens) as u64 * 100
        + recency_score(&node.timestamp) * 10
        + degree_score(&node.id, graph)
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
    };

    graph.nodes.insert(id.clone(), handoff_node);
    save_graph(&graph, path)?;

    println!("Created: {}", id);
    if !transferred.is_empty() {
        println!("Transferred: {}", transferred.join(", "));
    }

    Ok(())
}

fn cmd_export(format: &str, path: &Path) -> Result<()> {
    let graph = load_graph(path)?;
    match format {
        "markdown" => {
            let mut nodes: Vec<&Node> = graph.nodes.values().collect();
            nodes.sort_by(|a, b| a.timestamp.cmp(&b.timestamp));

            println!("# Synapse Export — {}", graph.meta.project);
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

    let mut scored: Vec<(u64, &Node)> = graph.nodes.values()
        .map(|n| (score_for_task(n, &tokens, &graph), n))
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
    let mut scored: Vec<(u64, &Node)> = graph.nodes.values()
        .filter(|n| !hot_ids.contains(n.id.as_str()))
        .map(|n| (score_for_task(n, &tokens, &graph), n))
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

fn cmd_serve(port: u16) -> Result<()> {
    let url = format!("http://localhost:{}/ui/", port);
    println!("Synapse UI: {}", url);

    let open = if cfg!(target_os = "macos") {
        Command::new("open").arg(&url).spawn()
    } else if cfg!(target_os = "windows") {
        Command::new("cmd").args(["/c", "start", &url]).spawn()
    } else {
        Command::new("xdg-open").arg(&url).spawn()
    };

    if let Err(e) = open {
        eprintln!("Could not open browser ({}). Visit manually: {}", e, url);
    }

    println!("Starting http.server on port {}  (Ctrl+C to stop)", port);
    let status = Command::new("python3")
        .args(["-m", "http.server", &port.to_string()])
        .status()
        .context("Failed to start python3 — is Python 3 installed?")?;

    if !status.success() {
        bail!("Server exited with a non-zero status");
    }

    Ok(())
}

// ── Entry Point ───────────────────────────────────────────────────────────────

fn main() -> Result<()> {
    let cli = Cli::parse();
    let path = graph_path();

    match cli.command {
        Commands::Init { project } => cmd_init(&project, &path),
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
        Commands::Export { format } => cmd_export(&format, &path),
        Commands::Serve { port } => cmd_serve(port),
        Commands::Score { task, top } => cmd_score(&task, top, &path),
        Commands::Context { task } => cmd_context(&task, &path),
    }
}
