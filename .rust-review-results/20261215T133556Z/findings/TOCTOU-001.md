---
id: TOCTOU-001
bug_class: toctou
title: save_graph checks predictable graph.tmp with exists() then writes it with symlink-following, non-exclusive fs::write
location: src/main.rs:380
function: save_graph
confidence: Medium
worker: worker-13
fp_verdict: LIKELY_TP
fp_rationale: "Confirmed: fs::write follows symlinks, exists() check is advisory and ignored; local actor with write access to graph directory (group-writable team dirs, or ancestor dirs from find_graph_path walk) can plant graph.tmp symlink to any file the victim can write, causing JSON overwrite; HTTP trigger path available after local setup"
severity: MEDIUM
attack_vector: Local
exploitability: Difficult
severity_rationale: "Confused-deputy file corruption: attacker plants symlink, victim's synapse save overwrites arbitrary writable file with JSON content; requires write access to graph directory; corruption of dotfiles or configs; concurrent write race additionally risks corrupted graph.json causing persistent CLI/server DoS"
---

## Description
`save_graph` derives a fixed, predictable temp path (`<graph dir>/graph.tmp`) and checks it with `tmp.exists()`. That check is the only creation-safety guard. It is meant to detect "another write may be in flight", but it only prints a warning. Execution then always continues to `fs::write(&tmp, ...)`, a separate syscall that opens with `O_CREAT|O_TRUNC`, follows symlinks, and does not use `create_new`/`O_EXCL`. The check and the use are not atomic and the check result is ignored, so:

1. **Symlink clobber.** A principal who can write to the graph's directory can pre-plant `graph.tmp` (or swap it in after the `exists()` call) as a symlink to any file the victim user can write. The next save truncates that file and overwrites it with the serialized graph JSON. The subsequent `rename(tmp, path)` moves the symlink itself, so the victim never sees an error.
2. **Concurrent writers.** Two savers (CLI `synapse push` from several agents, which CLAUDE.md requires after every action, plus `synapse serve` handling `/api/push`) can both pass the check. They then truncate and write the same `graph.tmp` and race their `rename` calls. One update is lost, or a truncated or interleaved JSON file gets renamed into `graph.json`. Every later `load_graph` then fails with a parse error, which is a persistent DoS of the knowledge graph.

`find_graph_path` makes the write directory less controlled than it looks. It walks every ancestor of the CWD and accepts a bare legacy `graph.json` in any parent, so the directory holding `graph.tmp` can be a shared parent directory that the user did not choose explicitly.

## Code
```rust
fn save_graph(graph: &Graph, path: &Path) -> Result<()> {
    let tmp = path.with_extension("tmp");
    if tmp.exists() {                                   // check (line 376)
        eprintln!("Warning: graph.tmp already exists — another write may be in flight");
    }                                                   // ...result ignored
    let content = serde_json::to_string_pretty(graph)?;
    fs::write(&tmp, content)                            // use (line 380): O_CREAT|O_TRUNC, follows symlinks
        .with_context(|| format!("Failed to write {}", tmp.display()))?;
    fs::rename(&tmp, path)                              // renames whatever is at tmp
        .with_context(|| format!("Failed to rename {} → {}", tmp.display(), path.display()))
}
```

```rust
fn find_graph_path() -> PathBuf {
    ...
    loop {
        let new_path = dir.join(".synapse").join("graph.json");
        if new_path.exists() { return new_path; }
        let legacy = dir.join("graph.json");             // any ancestor's graph.json is accepted
        if legacy.exists() { return legacy; }
        match dir.parent() { Some(p) => dir = p, None => break }
    }
    ...
}
```

## Data flow
- **Source:** the filesystem entry `graph.tmp` in the graph directory. Another local principal with write access to that directory controls it, as do concurrent synapse writers. Saves are triggered by the CLI and by unauthenticated HTTP `POST /api/push` and `POST /api/handoff`.
- **Sink:** `fs::write(&tmp, content)` at `src/main.rs:380`, followed by `fs::rename(&tmp, path)` at `src/main.rs:382`.
- **Validation:** only `tmp.exists()` at `src/main.rs:376`, whose result is discarded. There is no `OpenOptions::create_new`, no `O_NOFOLLOW`, no unique temp name, and no lock.

## Reachability trace
- CLI: `main → find_graph_path → cmd_push / cmd_handoff / cmd_init → save_graph → fs::write(tmp)`
- HTTP: `cmd_serve` (no authentication) `→ route_push / route_handoff → save_graph → fs::write(tmp)`. Any local process can trigger a save on demand by POSTing to `127.0.0.1:7384`.

## Impact
- If an attacker can write into the graph directory (a group-writable shared project directory, or an ancestor directory picked up by the legacy `graph.json` walk), they can make the victim overwrite any file the victim can write with JSON content. That corrupts dotfiles or configs, which is an integrity loss and a DoS.
- Even without an attacker, concurrent saves race on the same temp file. That causes lost updates, or a corrupted `graph.json` that makes every subsequent synapse command fail.

## Mitigations checked
- `fs.protected_symlinks=1` (the Linux/Debian default) blocks following another user's symlink only in world-writable sticky directories such as `/tmp`. It does not protect group-writable or otherwise shared non-sticky project directories.
- `fs.protected_regular` likewise applies only to sticky world-writable directories.
- The `exists()` warning is advisory only, so it does not stop the write.
- The HTTP server has no authentication, so nothing limits who can trigger saves.
- No file locking (`flock`), and no unique temp name (e.g. `tempfile::NamedTempFile::new_in`).

## Recommendation
Create the temp file atomically with a unique name in the same directory. Use `tempfile::NamedTempFile::new_in(dir)` followed by `persist(path)`, or `OpenOptions::new().write(true).create_new(true)` with a random suffix and `O_NOFOLLOW`. Treat an existing temp file as an error rather than a warning. Serialize concurrent writers with an advisory lock (`fs2`/`fd-lock`) held across the load→modify→save sequence. Consider dropping the ancestor legacy `graph.json` fallback, or limiting it to directories owned by the current user.
