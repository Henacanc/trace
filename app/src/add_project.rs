//! "Add a project": folder checks, the copyable command, plan limits and the
//! create step (trace init + registry + optional CLAUDE.md). No UI in here.

use std::path::{Path, PathBuf};

use crate::ProjectEntry;

/// Projects allowed per plan (None = unlimited). Mirrors trace-mcp's planLimitNotes.
pub const FREE_PROJECT_LIMIT: usize = 1;
pub const FREE_NODE_LIMIT: usize = 500;

#[derive(Debug, Clone, PartialEq)]
pub enum FolderCheck {
    Empty,
    Missing,
    NotDir,
    /// No graph yet: `trace init` will create one.
    Fresh,
    /// `.trace/graph.json` exists; it's registered as-is, never reset.
    HasGraph { nodes: usize },
    AlreadyAdded,
}

/// The Trace rules written into a project's CLAUDE.md (same text install.sh uses).
pub const CLAUDE_RULES: &str = include_str!("../assets/claude-rules.md");
const RULES_MARKER: &str = "# Trace Protocol";

/// Double-quote for POSIX shells: escapes `\ " $ `` ` ``.
pub fn shell_quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        if matches!(c, '\\' | '"' | '$' | '`') { out.push('\\'); }
        out.push(c);
    }
    out.push('"');
    out
}

pub fn init_command(folder: &str, name: &str) -> String {
    format!("cd {} && trace init --project {}", shell_quote(folder.trim()), shell_quote(name.trim()))
}

pub fn default_name(folder: &Path) -> String {
    folder.components().next_back()
        .and_then(|c| match c { std::path::Component::Normal(n) => n.to_str(), _ => None })
        .unwrap_or("")
        .to_string()
}

/// A dropped file stands for the folder it's in.
pub fn drop_target(path: &Path) -> PathBuf {
    if path.is_file() { path.parent().map(Path::to_path_buf).unwrap_or_default() } else { path.to_path_buf() }
}

pub fn expand_tilde(s: &str) -> PathBuf {
    let s = s.trim();
    match (s.strip_prefix('~'), std::env::var("HOME")) {
        (Some(rest), Ok(home)) if rest.is_empty() || rest.starts_with('/') => PathBuf::from(format!("{home}{rest}")),
        _ => PathBuf::from(s),
    }
}

fn canon(p: &Path) -> PathBuf { std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf()) }

pub fn graph_path(folder: &Path) -> PathBuf { folder.join(".trace").join("graph.json") }

fn count_nodes(graph: &Path) -> usize {
    std::fs::read_to_string(graph).ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .and_then(|v| v.get("nodes").and_then(|n| n.as_object()).map(|m| m.keys().filter(|k| !k.starts_with("root_")).count()))
        .unwrap_or(0)
}

pub fn check_folder(folder: &str, projects: &[ProjectEntry]) -> FolderCheck {
    if folder.trim().is_empty() { return FolderCheck::Empty; }
    let path = expand_tilde(folder);
    if !path.exists() { return FolderCheck::Missing; }
    if !path.is_dir() { return FolderCheck::NotDir; }
    let c = canon(&path);
    if projects.iter().any(|p| canon(Path::new(&p.path)) == c) { return FolderCheck::AlreadyAdded; }
    let g = graph_path(&c);
    if g.is_file() { FolderCheck::HasGraph { nodes: count_nodes(&g) } } else { FolderCheck::Fresh }
}

/// No plan set counts as Free, like trace-mcp.
pub fn free_plan_blocks(plan: &str, project_count: usize) -> bool {
    let plan = plan.trim();
    (plan.is_empty() || plan.eq_ignore_ascii_case("free")) && project_count >= FREE_PROJECT_LIMIT
}

/// Appends the Trace rules unless they're already there. Returns whether it wrote.
pub fn append_claude_rules(folder: &Path) -> std::io::Result<bool> {
    let path = folder.join("CLAUDE.md");
    // A cloned repo could ship CLAUDE.md as a symlink to e.g. ~/.bashrc; never write through one.
    match std::fs::symlink_metadata(&path) {
        Ok(m) if m.file_type().is_symlink() => return Err(std::io::Error::new(std::io::ErrorKind::Other,
            "CLAUDE.md is a symlink; not writing through it")),
        Ok(m) if !m.is_file() => return Err(std::io::Error::new(std::io::ErrorKind::Other,
            "CLAUDE.md isn't a regular file")),
        _ => {}
    }
    let existing = match std::fs::read_to_string(&path) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e),
    };
    if existing.contains(RULES_MARKER) { return Ok(false); }
    let body = if existing.trim().is_empty() {
        format!("{}\n", CLAUDE_RULES.trim_end())
    } else {
        format!("{}\n\n{}\n", existing.trim_end(), CLAUDE_RULES.trim_end())
    };
    // Write beside it and rename over: rename replaces a link created in the
    // meantime instead of following it.
    // Unique name + create_new (O_CREAT|O_EXCL): fails instead of following or
    // reusing anything already at that path, planted symlinks included.
    use std::io::Write;
    let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos()).unwrap_or(0);
    let tmp = folder.join(format!(".CLAUDE.md.trace-{}-{nonce}.tmp", std::process::id()));
    let mut f = std::fs::OpenOptions::new().write(true).create_new(true).open(&tmp)?;
    if let Err(e) = f.write_all(body.as_bytes()).and_then(|_| f.sync_all()) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    drop(f);
    if let Err(e) = std::fs::rename(&tmp, &path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(true)
}

pub struct CreateRequest {
    pub folder: String,
    pub name: String,
    pub description: String,
    /// Parent project's folder path (the registry's `parent` field).
    pub parent: Option<String>,
    pub claude_rules: bool,
}

pub const FREE_PLAN_MSG: &str = "Free plan includes 1 project — upgrade or remove existing";

/// Adds or updates (matched by folder path) one entry in projects.json, keeping
/// keys this app doesn't know about. Written via a temp file + rename.
pub fn upsert_registry(reg_path: &Path, e: &ProjectEntry) -> Result<(), String> {
    let mut root: serde_json::Value = match std::fs::read_to_string(reg_path) {
        Ok(s) => serde_json::from_str(&s).map_err(|err| format!("projects.json is unreadable: {err}"))?,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => serde_json::json!({ "projects": [] }),
        Err(err) => return Err(format!("Couldn't read projects.json: {err}")),
    };
    let new = serde_json::to_value(e).map_err(|err| err.to_string())?;
    let obj = root.as_object_mut().ok_or("projects.json has an unexpected shape")?;
    let arr = obj.entry("projects").or_insert_with(|| serde_json::json!([]))
        .as_array_mut().ok_or("projects.json has an unexpected shape")?;
    match arr.iter_mut().find(|v| v.get("path").and_then(|p| p.as_str()) == Some(e.path.as_str())) {
        Some(existing) => {
            if let (Some(dst), Some(src)) = (existing.as_object_mut(), new.as_object()) {
                for (k, v) in src { dst.insert(k.clone(), v.clone()); }
            }
        }
        None => arr.push(new),
    }
    if let Some(dir) = reg_path.parent() {
        std::fs::create_dir_all(dir).map_err(|err| format!("Couldn't create {}: {err}", dir.display()))?;
    }
    let tmp = reg_path.with_extension("json.tmp");
    let out = serde_json::to_string_pretty(&root).map_err(|err| err.to_string())?;
    std::fs::write(&tmp, out).and_then(|_| std::fs::rename(&tmp, reg_path))
        .map_err(|err| format!("Couldn't save projects.json: {err}"))
}

/// Validates, optionally writes CLAUDE.md, runs `trace init` only when the folder
/// has no graph yet, then records name/description/parent. Returns the graph path.
pub fn create_project(req: &CreateRequest, projects: &[ProjectEntry], plan: &str,
                      trace_bin: &Path, reg_path: &Path) -> Result<String, String> {
    let name = req.name.trim();
    if name.is_empty() { return Err("Give the project a name".into()); }
    let check = check_folder(&req.folder, projects);
    match check {
        FolderCheck::Empty        => return Err("Choose a folder".into()),
        FolderCheck::Missing      => return Err("That folder doesn't exist".into()),
        FolderCheck::NotDir       => return Err("That's a file, not a folder".into()),
        FolderCheck::AlreadyAdded => return Err("Already added".into()),
        FolderCheck::Fresh | FolderCheck::HasGraph { .. } => {}
    }
    if free_plan_blocks(plan, projects.len()) { return Err(FREE_PLAN_MSG.into()); }

    let folder = canon(&expand_tilde(&req.folder));
    if req.claude_rules {
        append_claude_rules(&folder).map_err(|e| format!("Couldn't write CLAUDE.md: {e}"))?;
    }
    if check == FolderCheck::Fresh {
        let out = std::process::Command::new(trace_bin)
            .args(["init", "--project", name])
            .current_dir(&folder)
            .output()
            .map_err(|e| format!("Couldn't run {}: {e}", trace_bin.display()))?;
        if !out.status.success() {
            let msg = String::from_utf8_lossy(&out.stderr).trim().to_string();
            let msg = if msg.is_empty() { String::from_utf8_lossy(&out.stdout).trim().to_string() } else { msg };
            return Err(format!("trace init failed: {msg}"));
        }
    }
    let graph = graph_path(&folder);
    if !graph.is_file() { return Err("trace init didn't create .trace/graph.json".into()); }

    let desc = req.description.trim();
    let entry = ProjectEntry {
        name: name.to_string(),
        path: folder.to_string_lossy().into_owned(),
        graph: graph.to_string_lossy().into_owned(),
        parent: req.parent.clone().filter(|p| !p.is_empty()),
        last_active: chrono::Utc::now().to_rfc3339(),
        color: None,
        icon: None,
        description: (!desc.is_empty()).then(|| desc.to_string()),
    };
    upsert_registry(reg_path, &entry)?;
    Ok(entry.graph)
}

/// `trace` CLI to run: the configured path, then PATH, then the usual install dirs.
pub fn find_trace_bin(configured: &str) -> PathBuf {
    let configured = configured.trim();
    if !configured.is_empty() && Path::new(configured).is_file() { return PathBuf::from(configured); }
    if let Some(paths) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&paths) {
            let c = dir.join("trace");
            if c.is_file() { return c; }
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        for c in [".local/bin/trace", ".cargo/bin/trace"] {
            let p = Path::new(&home).join(c);
            if p.is_file() { return p; }
        }
    }
    PathBuf::from("trace")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("trace-add-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn entry(path: &Path) -> ProjectEntry {
        ProjectEntry {
            name: "x".into(), path: path.to_string_lossy().into(),
            graph: path.join(".trace/graph.json").to_string_lossy().into(),
            parent: None, last_active: String::new(), color: None, icon: None, description: None,
        }
    }

    #[test]
    fn quoting_survives_spaces_quotes_and_dollars() {
        assert_eq!(shell_quote("My App"), "\"My App\"");
        assert_eq!(shell_quote(r#"a"b"#), r#""a\"b""#);
        assert_eq!(shell_quote("$HOME`x`\\"), r#""\$HOME\`x\`\\""#);
    }

    #[test]
    fn command_matches_the_documented_shape() {
        assert_eq!(init_command("/tmp/my app", "My App"),
            r#"cd "/tmp/my app" && trace init --project "My App""#);
    }

    #[test]
    fn default_name_is_the_folder_name() {
        assert_eq!(default_name(Path::new("/home/u/code/gta-vii/")), "gta-vii");
        assert_eq!(default_name(Path::new("/")), "");
    }

    #[test]
    fn dropped_file_uses_its_folder() {
        let d = tmp("drop");
        let f = d.join("notes.txt");
        std::fs::write(&f, "x").unwrap();
        assert_eq!(drop_target(&f), d);
        assert_eq!(drop_target(&d), d);
    }

    #[test]
    fn folder_checks() {
        let fresh = tmp("fresh");
        assert_eq!(check_folder("", &[]), FolderCheck::Empty);
        assert_eq!(check_folder("  ", &[]), FolderCheck::Empty);
        assert_eq!(check_folder(&fresh.join("nope").to_string_lossy(), &[]), FolderCheck::Missing);
        let file = fresh.join("f.txt");
        std::fs::write(&file, "x").unwrap();
        assert_eq!(check_folder(&file.to_string_lossy(), &[]), FolderCheck::NotDir);
        assert_eq!(check_folder(&fresh.to_string_lossy(), &[]), FolderCheck::Fresh);

        let existing = tmp("existing");
        std::fs::create_dir_all(existing.join(".trace")).unwrap();
        std::fs::write(existing.join(".trace/graph.json"),
            r#"{"nodes":{"a":{"node_type":"code"},"root_x":{"node_type":"agent"}}}"#).unwrap();
        assert_eq!(check_folder(&existing.to_string_lossy(), &[]), FolderCheck::HasGraph { nodes: 1 });
        // trailing slash and an already-registered path
        let with_slash = format!("{}/", existing.to_string_lossy());
        assert_eq!(check_folder(&with_slash, &[entry(&existing)]), FolderCheck::AlreadyAdded);
    }

    #[test]
    fn free_plan_allows_one_project() {
        assert!(!free_plan_blocks("free", 0));
        assert!(free_plan_blocks("free", 1));
        assert!(free_plan_blocks("", 1), "no plan set means Free");
        assert!(free_plan_blocks("Free", 2));
        assert!(!free_plan_blocks("pro", 7));
        assert!(!free_plan_blocks("team", 7));
    }

    #[test]
    fn claude_rules_never_write_through_a_symlink() {
        let d = tmp("claude-link");
        let outside = tmp("claude-link-target").join("bashrc");
        std::fs::write(&outside, "export PATH=/usr/bin\n").unwrap();
        std::os::unix::fs::symlink(&outside, d.join("CLAUDE.md")).unwrap();
        assert!(append_claude_rules(&d).is_err(), "must refuse a symlinked CLAUDE.md");
        assert_eq!(std::fs::read_to_string(&outside).unwrap(), "export PATH=/usr/bin\n");
        // a planted symlink at a temp-file name must not be followed either
        let d3 = tmp("claude-tmp-link");
        let victim = tmp("claude-tmp-victim").join("profile");
        std::fs::write(&victim, "keep me\n").unwrap();
        std::os::unix::fs::symlink(&victim, d3.join(".CLAUDE.md.trace-tmp")).unwrap();
        append_claude_rules(&d3).unwrap();
        assert_eq!(std::fs::read_to_string(&victim).unwrap(), "keep me\n");
        assert!(std::fs::read_to_string(d3.join("CLAUDE.md")).unwrap().contains("# Trace Protocol"));
        // a directory named CLAUDE.md is refused too
        let d2 = tmp("claude-dir");
        std::fs::create_dir(d2.join("CLAUDE.md")).unwrap();
        assert!(append_claude_rules(&d2).is_err());
    }

    #[test]
    fn claude_rules_are_appended_once() {
        let d = tmp("claude");
        assert!(append_claude_rules(&d).unwrap(), "creates CLAUDE.md");
        let first = std::fs::read_to_string(d.join("CLAUDE.md")).unwrap();
        assert!(first.contains("# Trace Protocol") && first.contains("trace push"));
        assert!(!append_claude_rules(&d).unwrap(), "second call is a no-op");
        assert_eq!(std::fs::read_to_string(d.join("CLAUDE.md")).unwrap(), first);

        let d2 = tmp("claude2");
        std::fs::write(d2.join("CLAUDE.md"), "# My notes\n").unwrap();
        assert!(append_claude_rules(&d2).unwrap());
        let s = std::fs::read_to_string(d2.join("CLAUDE.md")).unwrap();
        assert!(s.starts_with("# My notes\n") && s.contains("# Trace Protocol"), "keeps existing text");
    }

    fn fake_trace(dir: &Path, ok: bool) -> PathBuf {
        let bin = dir.join("fake-trace");
        let script = if ok {
            "#!/bin/sh\necho \"$@\" > args.txt\nmkdir -p .trace && echo '{\"nodes\":{}}' > .trace/graph.json\n"
        } else {
            "#!/bin/sh\necho 'boom: disk full' >&2\nexit 3\n"
        };
        // Written by a child `sh`, not this process: if a parallel test forked while we
        // held the file open for writing, exec'ing it would fail with ETXTBSY.
        let ok = std::process::Command::new("sh")
            .args(["-c", "printf '%s' \"$1\" > \"$2\" && chmod 755 \"$2\"", "sh", script])
            .arg(&bin)
            .status().unwrap();
        assert!(ok.success());
        bin
    }

    fn req(folder: &Path, name: &str) -> CreateRequest {
        CreateRequest { folder: folder.to_string_lossy().into(), name: name.into(),
            description: "Open world".into(), parent: Some("/p".into()), claude_rules: false }
    }

    fn reg_entries(reg: &Path) -> Vec<serde_json::Value> {
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(reg).unwrap()).unwrap();
        v["projects"].as_array().unwrap().clone()
    }

    #[test]
    fn registry_upsert_keeps_unknown_keys_and_updates_in_place() {
        let d = tmp("reg");
        let reg = d.join("projects.json");
        std::fs::write(&reg, r#"{"version":2,"projects":[{"name":"a","path":"/a","graph":"/a/.trace/graph.json","last_active":"t","pinned":true}]}"#).unwrap();
        let mut e = entry(Path::new("/a"));
        e.description = Some("hello".into());
        upsert_registry(&reg, &e).unwrap();
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&reg).unwrap()).unwrap();
        assert_eq!(v["version"], 2);
        let arr = v["projects"].as_array().unwrap();
        assert_eq!(arr.len(), 1);
        assert_eq!(arr[0]["description"], "hello");
        assert_eq!(arr[0]["pinned"], true);
        upsert_registry(&reg, &entry(Path::new("/b"))).unwrap();
        assert_eq!(reg_entries(&reg).len(), 2);
        // missing file is created
        let reg2 = d.join("sub/projects.json");
        upsert_registry(&reg2, &entry(Path::new("/c"))).unwrap();
        assert_eq!(reg_entries(&reg2).len(), 1);
    }

    #[test]
    fn create_runs_init_for_a_fresh_folder_and_saves_details() {
        let d = tmp("create");
        let folder = d.join("my game");
        std::fs::create_dir_all(&folder).unwrap();
        let reg = d.join("projects.json");
        let graph = create_project(&req(&folder, "My Game"), &[], "pro", &fake_trace(&d, true), &reg).unwrap();
        assert_eq!(std::fs::read_to_string(folder.join("args.txt")).unwrap().trim(), "init --project My Game");
        assert!(graph.ends_with("my game/.trace/graph.json"));
        let e = &reg_entries(&reg)[0];
        assert_eq!(e["name"], "My Game");
        assert_eq!(e["description"], "Open world");
        assert_eq!(e["parent"], "/p");
        assert_eq!(e["graph"], graph.as_str());
    }

    #[test]
    fn create_never_runs_init_on_an_existing_graph() {
        let d = tmp("existing-create");
        std::fs::create_dir_all(d.join(".trace")).unwrap();
        std::fs::write(d.join(".trace/graph.json"), r#"{"nodes":{"a":{}}}"#).unwrap();
        let reg = d.join("projects.json");
        // a trace binary that doesn't exist proves init isn't called
        create_project(&req(&d, "Old"), &[], "pro", Path::new("/nonexistent/trace"), &reg).unwrap();
        assert_eq!(std::fs::read_to_string(d.join(".trace/graph.json")).unwrap(), r#"{"nodes":{"a":{}}}"#);
        assert_eq!(reg_entries(&reg)[0]["name"], "Old");
    }

    #[test]
    fn create_refuses_and_leaves_nothing_behind() {
        let d = tmp("refuse");
        let reg = d.join("projects.json");
        let other = entry(Path::new("/elsewhere"));
        let err = create_project(&req(&d, "X"), &[other], "free", &fake_trace(&d, true), &reg).unwrap_err();
        assert!(err.contains("Free plan includes 1 project"), "{err}");
        let err = create_project(&req(&d, "  "), &[], "pro", &fake_trace(&d, true), &reg).unwrap_err();
        assert!(err.contains("name"), "{err}");
        let err = create_project(&req(&d.join("nope"), "X"), &[], "pro", &fake_trace(&d, true), &reg).unwrap_err();
        assert!(err.contains("doesn't exist"), "{err}");
        let err = create_project(&req(&d, "X"), &[entry(&d)], "pro", &fake_trace(&d, true), &reg).unwrap_err();
        assert_eq!(err, "Already added");
        let err = create_project(&req(&d, "X"), &[], "pro", &fake_trace(&d, false), &reg).unwrap_err();
        assert!(err.contains("boom: disk full"), "{err}");
        assert!(!reg.exists(), "no registry writes on failure");
    }

    #[test]
    fn create_writes_claude_rules_when_asked() {
        let d = tmp("create-rules");
        let mut r = req(&d, "R");
        r.claude_rules = true;
        create_project(&r, &[], "pro", &fake_trace(&d, true), &d.join("projects.json")).unwrap();
        assert!(std::fs::read_to_string(d.join("CLAUDE.md")).unwrap().contains("# Trace Protocol"));
    }
}
