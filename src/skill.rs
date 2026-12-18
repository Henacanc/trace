//! `trace skill`: browse, install and remove skills from the Trace skills registry.
//!
//! A skill is a few text files of instructions for coding agents (CLAUDE.md first). The
//! registry is a base URL serving `index.json`, which pins every file by sha256 and size,
//! and the files under `skills/<name>/`. Installing writes them to `.trace/skills/<name>/`
//! and adds `@.trace/skills/<name>/CLAUDE.md` to the project's CLAUDE.md, inside a block
//! this module owns, so Claude Code loads it in new sessions.
//!
//! Nothing installed is ever run: only `.md` and `.txt` files are written, never with the
//! executable bit. Every file is downloaded and checked against the index before anything
//! is written, into a staging folder renamed into place, so a failure leaves no half
//! skill. Hashes guard against a file that changed or was cut short after the index was
//! made; they can't vouch for the registry itself, which is why the default is the Trace
//! repository over https and plain http is refused except on this computer.

use std::fs;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const DEFAULT_REGISTRY: &str = "https://raw.githubusercontent.com/Henacanc/trace-skills/main";

const MAX_INDEX: u64 = 1 << 20;
const MAX_FILE: u64 = 128 * 1024;
const MAX_TOTAL: u64 = 512 * 1024;
const MAX_FILES: usize = 16;

const BLOCK_START: &str = "<!-- trace skills: managed by `trace skill install` and `trace skill remove` -->";
const BLOCK_END: &str = "<!-- /trace skills -->";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Index {
    pub version: u32,
    pub skills: Vec<Entry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Entry {
    pub name: String,
    pub version: String,
    pub description: String,
    pub files: Vec<FileEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileEntry {
    pub path: String,
    pub sha256: String,
    pub size: u64,
}

/// `skill.json`, written next to an installed skill's files.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Installed {
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub files: Vec<FileEntry>,
    #[serde(default)]
    pub installed_at: String,
    #[serde(default)]
    pub registry: String,
}

// ── Commands ─────────────────────────────────────────────────────────────────

pub fn cmd_list(graph_path: &Path, plan: &str, json: bool) -> Result<()> {
    let installed = installed(graph_path);
    let available = registry_base().and_then(|b| fetch_index(&b));
    if json {
        let (available, error) = match available {
            Ok(mut idx) => { idx.skills.sort_by(|a, b| a.name.cmp(&b.name)); (Some(idx.skills), None) }
            Err(e) => (None, Some(e.to_string())),
        };
        let out = serde_json::json!({
            "project": project_root(graph_path).display().to_string(),
            "has_project": graph_path.exists(),
            "plan": plan,
            "can_install": plan_allows(plan),
            "installed": installed,
            "available": available,
            "error": error,
        });
        println!("{}", serde_json::to_string_pretty(&out)?);
        return Ok(());
    }

    let mut idx = available?;
    idx.skills.sort_by(|a, b| a.name.cmp(&b.name));
    if idx.skills.is_empty() { println!("The registry has no skills yet."); }
    let width = idx.skills.iter().map(|s| s.name.len()).max().unwrap_or(0);
    for s in &idx.skills {
        let mark = match installed.iter().find(|i| i.name == s.name) {
            Some(i) if i.version == s.version => "  installed".to_string(),
            Some(i) => format!("  installed {} (update: trace skill install {})", i.version, s.name),
            None => String::new(),
        };
        println!("{:<width$}  {:<8}  {}{mark}", s.name, s.version, s.description);
    }
    if !plan_allows(plan) {
        println!("\nInstalling skills is part of Pro: https://usetrace.dev/pricing");
    }
    Ok(())
}

pub fn cmd_info(name: &str, graph_path: &Path) -> Result<()> {
    check_name(name)?;
    let base = registry_base()?;
    let idx = fetch_index(&base)?;
    let entry = find(&idx, name)?;
    check_entry(entry)?;
    let files = download(&base, entry)?;
    println!("{} {}", entry.name, entry.version);
    println!("{}", entry.description);
    if let Some(i) = installed(graph_path).into_iter().find(|i| i.name == name) {
        println!("Installed here: {}", i.version);
    }
    println!("\nFiles:");
    for f in &entry.files { println!("  {:<24} {:>6} bytes  sha256 {}", f.path, f.size, &f.sha256[..12]); }
    let claude = files.iter().find(|(p, _)| p == "CLAUDE.md").map(|(_, b)| String::from_utf8_lossy(b).into_owned()).unwrap_or_default();
    println!("\nWhat it tells your agents (CLAUDE.md):\n");
    println!("{}", claude.trim_end());
    Ok(())
}

pub fn cmd_install(name: &str, graph_path: &Path, plan: &str, print: bool, json: bool) -> Result<()> {
    check_name(name)?;
    let base = registry_base()?;
    if !plan_allows(plan) {
        bail!("Installing skills is part of Pro. Sign in to the Trace app with the email you paid with, \
               or see https://usetrace.dev/pricing. (trace skill list and trace skill info work on every plan.)");
    }
    if !graph_path.exists() {
        bail!("No Trace project here. Run `trace init --project <name>` in your project folder first.");
    }
    let idx = fetch_index(&base)?;
    let entry = find(&idx, name)?.clone();
    check_entry(&entry)?;
    let files = download(&base, &entry)?;

    let skills = skills_dir(graph_path);
    real_dir(&skills.parent().unwrap_or(&skills).to_path_buf(), false)?;
    real_dir(&skills, true)?;
    let meta = Installed {
        name: entry.name.clone(), version: entry.version.clone(), description: entry.description.clone(),
        files: entry.files.clone(), installed_at: chrono::Utc::now().to_rfc3339(), registry: base.clone(),
    };
    place(&skills, name, &files, &meta)?;

    let import = import_line(name);
    let note = match edit_claude_md(&project_root(graph_path).join("CLAUDE.md"), |lines| add_import(lines, &import)) {
        Ok(()) => format!("CLAUDE.md imports {import}; new Claude Code sessions in this project load it."),
        Err(e) => format!("Couldn't edit CLAUDE.md ({e:#}). Add this line to it yourself:\n{import}"),
    };
    if json {
        println!("{}", serde_json::json!({ "ok": true, "name": entry.name, "version": entry.version, "note": note }));
        return Ok(());
    }
    println!("Installed {} {} ({} file{}) in .trace/skills/{}", entry.name, entry.version,
        files.len(), if files.len() == 1 { "" } else { "s" }, entry.name);
    println!("{note}");
    if print {
        let claude = files.iter().find(|(p, _)| p == "CLAUDE.md").map(|(_, b)| String::from_utf8_lossy(b).into_owned()).unwrap_or_default();
        println!("\n--- {} instructions (.trace/skills/{}/CLAUDE.md) ---\n", entry.name, entry.name);
        println!("{}", claude.trim_end());
    }
    Ok(())
}

pub fn cmd_remove(name: &str, graph_path: &Path, json: bool) -> Result<()> {
    check_name(name)?;
    let skills = skills_dir(graph_path);
    let dir = skills.join(name);
    match fs::symlink_metadata(&dir) {
        Err(_) => bail!("{name} isn't installed in this project."),
        Ok(m) if m.file_type().is_symlink() => {
            // Remove the link itself, never what it points to.
            fs::remove_file(&dir).with_context(|| format!("Failed to remove {}", dir.display()))?;
        }
        Ok(m) if m.is_dir() => {
            real_dir(&skills.parent().unwrap_or(&skills).to_path_buf(), false)?;
            real_dir(&skills, false)?;
            fs::remove_dir_all(&dir).with_context(|| format!("Failed to remove {}", dir.display()))?;
        }
        Ok(_) => bail!("{} isn't a skill folder; remove it yourself.", dir.display()),
    }
    let import = import_line(name);
    let note = match edit_claude_md(&project_root(graph_path).join("CLAUDE.md"), |lines| remove_import(lines, &import)) {
        Ok(()) => String::new(),
        Err(e) => format!("Couldn't edit CLAUDE.md ({e:#}). Remove this line from it yourself: {import}"),
    };
    if json {
        println!("{}", serde_json::json!({ "ok": true, "name": name, "note": note }));
    } else {
        println!("Removed {name}.");
        if !note.is_empty() { println!("{note}"); }
    }
    Ok(())
}

// ── Plan, project, registry ──────────────────────────────────────────────────

pub fn plan_allows(plan: &str) -> bool {
    matches!(plan.trim().to_ascii_lowercase().as_str(), "pro" | "enterprise")
}

/// The folder holding the graph's `.trace` (or the legacy graph.json).
pub fn project_root(graph_path: &Path) -> PathBuf {
    let parent = graph_path.parent().unwrap_or(Path::new("."));
    if parent.file_name().is_some_and(|n| n == ".trace") {
        parent.parent().unwrap_or(Path::new(".")).to_path_buf()
    } else {
        parent.to_path_buf()
    }
}

pub fn skills_dir(graph_path: &Path) -> PathBuf { project_root(graph_path).join(".trace").join("skills") }

/// TRACE_SKILLS_REGISTRY or the Trace registry; https, or plain http to this computer.
pub fn registry_base() -> Result<String> {
    let base = std::env::var("TRACE_SKILLS_REGISTRY").ok().filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| DEFAULT_REGISTRY.to_string());
    let base = base.trim().trim_end_matches('/').to_string();
    if base.starts_with("https://") { return Ok(base); }
    if let Some(rest) = base.strip_prefix("http://") {
        let host = rest.split('/').next().unwrap_or("");
        let host = host.rsplit_once(':').map(|(h, p)| if p.chars().all(|c| c.is_ascii_digit()) { h } else { host }).unwrap_or(host);
        if matches!(host, "127.0.0.1" | "localhost" | "[::1]") { return Ok(base); }
    }
    bail!("The skills registry must be an https:// address (plain http only for this computer): {base}")
}

fn agent(base: &str) -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(10))
        .timeout(Duration::from_secs(30))
        .https_only(base.starts_with("https://"))
        .user_agent(concat!("trace-cli/", env!("CARGO_PKG_VERSION")))
        .build()
}

fn fetch(base: &str, url: &str, limit: u64) -> Result<Vec<u8>> {
    let unreachable = |why: String| anyhow!("The skills registry isn't reachable ({why}). Check your connection and try again; the registry is {base}.");
    let resp = match agent(base).get(url).call() {
        Ok(r) => r,
        Err(ureq::Error::Status(code, _)) => return Err(unreachable(format!("HTTP {code} for {url}"))),
        Err(e) => return Err(unreachable(e.to_string())),
    };
    let mut body = Vec::new();
    resp.into_reader().take(limit + 1).read_to_end(&mut body).map_err(|e| unreachable(e.to_string()))?;
    if body.len() as u64 > limit { bail!("{url} is larger than the {limit} bytes trace accepts."); }
    Ok(body)
}

pub fn fetch_index(base: &str) -> Result<Index> {
    let body = fetch(base, &format!("{base}/index.json"), MAX_INDEX)?;
    let idx: Index = serde_json::from_slice(&body)
        .map_err(|e| anyhow!("The skills registry's index isn't valid ({e}). The registry is {base}."))?;
    if idx.version != 1 {
        bail!("The skills registry uses index version {}; this trace reads version 1. Update trace.", idx.version);
    }
    Ok(idx)
}

fn find<'a>(idx: &'a Index, name: &str) -> Result<&'a Entry> {
    idx.skills.iter().find(|s| s.name == name).ok_or_else(|| {
        let mut names: Vec<_> = idx.skills.iter().map(|s| s.name.as_str()).collect();
        names.sort_unstable();
        anyhow!("There's no skill called {name}. The registry has: {}.", names.join(", "))
    })
}

// ── Checks ───────────────────────────────────────────────────────────────────

pub fn valid_name(name: &str) -> bool {
    (1..=40).contains(&name.len())
        && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !name.starts_with('-') && !name.ends_with('-')
}

fn check_name(name: &str) -> Result<()> {
    if valid_name(name) { Ok(()) } else {
        bail!("{name:?} isn't a skill name: lowercase letters, digits and dashes only.")
    }
}

/// A relative path of 1–3 plain parts ending in .md or .txt: nothing hidden, no `..`, no
/// absolute or Windows paths, so a file can only land inside its skill's folder.
pub fn valid_file_path(path: &str) -> bool {
    let parts: Vec<&str> = path.split('/').collect();
    (1..=3).contains(&parts.len())
        && parts.iter().all(|p| !p.is_empty() && !p.starts_with('.') && p.len() <= 64
            && p.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-')))
        && (path.ends_with(".md") || path.ends_with(".txt"))
}

fn check_entry(e: &Entry) -> Result<()> {
    if !valid_name(&e.name) { bail!("The registry lists a skill name trace won't use: {:?}.", e.name); }
    if e.files.is_empty() || e.files.len() > MAX_FILES {
        bail!("{} lists {} files; a skill has 1 to {MAX_FILES}.", e.name, e.files.len());
    }
    let mut total = 0;
    for (i, f) in e.files.iter().enumerate() {
        if !valid_file_path(&f.path) {
            bail!("{} lists a file name trace won't write: {:?}. Only .md and .txt files inside the skill's folder are installed.", e.name, f.path);
        }
        if e.files[..i].iter().any(|g| g.path == f.path) { bail!("{} lists {} twice.", e.name, f.path); }
        if f.sha256.len() != 64 || !f.sha256.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
            bail!("{} has no valid sha256 for {}.", e.name, f.path);
        }
        if f.size > MAX_FILE { bail!("{}/{} is {} bytes; files are at most {MAX_FILE}.", e.name, f.path, f.size); }
        total += f.size;
    }
    if total > MAX_TOTAL { bail!("{} is {total} bytes; a skill is at most {MAX_TOTAL}.", e.name); }
    if !e.files.iter().any(|f| f.path == "CLAUDE.md") {
        bail!("{} has no CLAUDE.md, so there is nothing for your agents to read.", e.name);
    }
    Ok(())
}

fn hex(b: &[u8]) -> String { b.iter().map(|x| format!("{x:02x}")).collect() }

/// Every file of `entry`, checked against the index, or an error and nothing.
fn download(base: &str, e: &Entry) -> Result<Vec<(String, Vec<u8>)>> {
    let mut out = Vec::with_capacity(e.files.len());
    for f in &e.files {
        let body = fetch(base, &format!("{base}/skills/{}/{}", e.name, f.path), f.size)
            .map_err(|err| if err.to_string().contains("larger than") {
                anyhow!("{}/{} is larger than the registry's index says ({} bytes). Nothing was installed.", e.name, f.path, f.size)
            } else { err })?;
        if body.len() as u64 != f.size || hex(&Sha256::digest(&body)) != f.sha256 {
            bail!("{}/{} doesn't match the registry's index (sha256 or size differ), so nothing was installed. \
                   The registry may be mid-update; try again in a few minutes.", e.name, f.path);
        }
        if std::str::from_utf8(&body).is_err() { bail!("{}/{} isn't text. Nothing was installed.", e.name, f.path); }
        out.push((f.path.clone(), body));
    }
    Ok(out)
}

// ── Writing ──────────────────────────────────────────────────────────────────

/// `dir` must be a real folder, not a link (a cloned repository can carry a `.trace` with
/// a link in it). With `create`, a missing folder is made.
fn real_dir(dir: &PathBuf, create: bool) -> Result<()> {
    match fs::symlink_metadata(dir) {
        Ok(m) if m.file_type().is_symlink() => bail!("{} is a link; trace won't write skills through it.", dir.display()),
        Ok(m) if m.is_dir() => Ok(()),
        Ok(_) => bail!("{} isn't a folder.", dir.display()),
        Err(_) if create => fs::create_dir(dir).with_context(|| format!("Failed to create {}", dir.display())),
        Err(_) => Ok(()),
    }
}

fn unique(skills: &Path, tag: &str, name: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(0);
    skills.join(format!(".{tag}-{name}-{}-{nanos:x}", std::process::id()))
}

/// Writes the files into a fresh staging folder, then swaps it in for `skills/<name>`.
fn place(skills: &Path, name: &str, files: &[(String, Vec<u8>)], meta: &Installed) -> Result<()> {
    let stage = unique(skills, "staging", name);
    fs::create_dir(&stage).with_context(|| format!("Failed to create {}", stage.display()))?;
    let write_all = || -> Result<()> {
        for (path, body) in files {
            let target = stage.join(path);
            if let Some(parent) = target.parent() { fs::create_dir_all(parent)?; }
            let mut f = fs::OpenOptions::new().write(true).create_new(true).open(&target)
                .with_context(|| format!("Failed to write {}", target.display()))?;
            std::io::Write::write_all(&mut f, body)?;
        }
        let mut f = fs::OpenOptions::new().write(true).create_new(true).open(stage.join("skill.json"))?;
        std::io::Write::write_all(&mut f, serde_json::to_string_pretty(meta)?.as_bytes())?;
        Ok(())
    };
    if let Err(e) = write_all() {
        let _ = fs::remove_dir_all(&stage);
        return Err(e);
    }
    let dest = skills.join(name);
    let old = match fs::symlink_metadata(&dest) {
        Ok(m) if m.file_type().is_symlink() => { fs::remove_file(&dest)?; None }
        Ok(_) => { let o = unique(skills, "old", name); fs::rename(&dest, &o)?; Some(o) }
        Err(_) => None,
    };
    if let Err(e) = fs::rename(&stage, &dest) {
        if let Some(o) = &old { let _ = fs::rename(o, &dest); }
        let _ = fs::remove_dir_all(&stage);
        return Err(e).with_context(|| format!("Failed to move the skill into {}", dest.display()));
    }
    if let Some(o) = old { let _ = fs::remove_dir_all(o); }
    Ok(())
}

/// Installed skills, by name; folders without a readable skill.json are skipped.
pub fn installed(graph_path: &Path) -> Vec<Installed> {
    let dir = skills_dir(graph_path);
    if fs::symlink_metadata(&dir).map(|m| !m.is_dir()).unwrap_or(true) { return vec![]; }
    let mut out: Vec<Installed> = fs::read_dir(&dir).into_iter().flatten().flatten()
        .filter(|e| e.file_name().to_str().is_some_and(valid_name))
        .filter_map(|e| serde_json::from_slice(&fs::read(e.path().join("skill.json")).ok()?).ok())
        .collect();
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

// ── CLAUDE.md ────────────────────────────────────────────────────────────────

pub fn import_line(name: &str) -> String { format!("@.trace/skills/{name}/CLAUDE.md") }

/// Reads CLAUDE.md as lines (none if missing), lets `change` edit them, and writes the
/// result back atomically if it differs. A linked CLAUDE.md is not followed.
fn edit_claude_md(path: &Path, change: impl FnOnce(&mut Vec<String>)) -> Result<()> {
    let text = match fs::symlink_metadata(path) {
        Ok(m) if m.file_type().is_symlink() => bail!("{} is a link", path.display()),
        Ok(_) => fs::read_to_string(path).with_context(|| format!("Failed to read {}", path.display()))?,
        Err(_) => String::new(),
    };
    // Keep the file's line ending (CRLF from Windows editors), so no other line changes.
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    change(&mut lines);
    let mut out = lines.join(eol);
    if !out.is_empty() { out.push_str(eol); }
    if out == text { return Ok(()); }
    crate::write_atomic(path, out.as_bytes())
}

fn block(lines: &[String]) -> Option<(usize, usize)> {
    let start = lines.iter().position(|l| l.trim() == BLOCK_START)?;
    let end = lines[start..].iter().position(|l| l.trim() == BLOCK_END)? + start;
    Some((start, end))
}

pub fn add_import(lines: &mut Vec<String>, import: &str) {
    if lines.iter().any(|l| l.trim() == import) { return; }
    match block(lines) {
        Some((_, end)) => lines.insert(end, import.to_string()),
        None => {
            if lines.last().is_some_and(|l| !l.trim().is_empty()) { lines.push(String::new()); }
            lines.extend([BLOCK_START.to_string(), import.to_string(), BLOCK_END.to_string()]);
        }
    }
}

pub fn remove_import(lines: &mut Vec<String>, import: &str) {
    lines.retain(|l| l.trim() != import);
    if let Some((start, end)) = block(lines) {
        if end == start + 1 {
            lines.drain(start..=end);
            if start > 0 && start == lines.len() && lines[start - 1].trim().is_empty() { lines.pop(); }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_paths() {
        for ok in ["postgres", "git-workflow", "a", "k8s"] { assert!(valid_name(ok), "{ok}"); }
        for bad in ["", "-x", "x-", "Postgres", "a_b", "../x", "a/b", &"x".repeat(41)] { assert!(!valid_name(bad), "{bad}"); }
        for ok in ["CLAUDE.md", "notes.txt", "docs/a.md", "a/b/c.md"] { assert!(valid_file_path(ok), "{ok}"); }
        for bad in ["../a.md", "/a.md", "a\\b.md", ".a.md", "a/.b.md", "a.sh", "a/../b.md", "a//b.md", "a/b/c/d.md", "a b.md", ""] {
            assert!(!valid_file_path(bad), "{bad}");
        }
    }

    #[test]
    fn registry_must_be_https_or_this_computer() {
        let check = |v: &str| { std::env::set_var("TRACE_SKILLS_REGISTRY", v); let r = registry_base(); std::env::remove_var("TRACE_SKILLS_REGISTRY"); r };
        assert_eq!(check("https://x.example/r/").unwrap(), "https://x.example/r");
        assert!(check("http://127.0.0.1:8080/r").is_ok());
        assert!(check("http://localhost/r").is_ok());
        assert!(check("http://example.com").is_err());
        assert!(check("http://127.0.0.1.evil.com/r").is_err());
        assert!(check("file:///etc").is_err());
    }

    #[test]
    fn import_block_round_trip() {
        let mut l: Vec<String> = vec!["# Mine".into(), "".into(), "text".into()];
        let orig = l.clone();
        add_import(&mut l, "@a");
        add_import(&mut l, "@b");
        add_import(&mut l, "@a");
        assert_eq!(l.iter().filter(|x| *x == "@a").count(), 1);
        assert_eq!(l[3], "");
        assert_eq!(l[4], BLOCK_START);
        remove_import(&mut l, "@a");
        remove_import(&mut l, "@b");
        assert_eq!(l, orig);
    }
}
