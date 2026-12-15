---
id: LOSSYSTR-001
bug_class: lossy-str-conversion
title: scan_subprojects stores read_dir paths via to_string_lossy as registry keys and file paths
location: src/main.rs:100
function: scan_subprojects
confidence: Medium
worker: worker-7
fp_verdict: LIKELY_TP
fp_rationale: "A local actor with write access to a shared parent directory can create non-UTF-8 named subdirs causing registry-key collision or wrong graph.json opened by GUI; crosses user boundary in multi-user shared directory scenarios"
severity: LOW
attack_vector: Local
exploitability: Difficult
severity_rationale: "Limited integrity impact: incorrect project shown in GUI or project deregistered; requires attacker access to shared scanned directory and ability to create non-UTF-8 filenames (Linux-possible)"
---

## Description
`scan_subprojects` enumerates the immediate subdirectories of the project directory with `read_dir`. For each one that contains `.synapse/graph.json`, it converts the `PathBuf`s to `String` with `to_string_lossy()` and stores them in the registry as `path` (the dedup key) and `graph` (a filesystem path the GUI later opens). Any directory name that is not valid UTF-8 has its bytes replaced with U+FFFD. Two effects follow:
1. **Dedup-key collision:** `register_project_with_parent` looks up existing entries with `e.path == proj_path`. Two distinct non-UTF-8 sibling directories (e.g. `a\xff` and `a\xfe`) both become `a\u{FFFD}`, so the second one is merged into the first entry and never registered.
2. **Wrong filesystem path:** the GUI builds `PathBuf::from(&p.graph)` (app/src/main.rs:357, `switch_project`, `reload_all_projects`) and reads that path. The lossy string points to a file that does not exist, or to a different one if a directory with the literal U+FFFD name exists, which a local user can create. The GUI can then show a different project's graph under that project's entry.

## Code
```rust
fn scan_subprojects(dir: &str) {
    let parent_path = dir;
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            ...
            let sub_path = entry.path();
            let graph_path = sub_path.join(".synapse").join("graph.json");
            if graph_path.exists() {
                ...
                let graph_str = graph_path.to_string_lossy().to_string();
                let sub_str   = sub_path.to_string_lossy().to_string();
                register_project_with_parent(&sub_name, &sub_str, &graph_str, Some(parent_path.to_string()));
```

## Data flow
- **Source:** filesystem directory entry names from `read_dir` (untrusted; any local user with write access to the tree can create them)
- **Sink:** registry `path` (dedup key, src/main.rs:69) and `graph` (later opened by the GUI via `PathBuf::from`)
- **Validation:** none. There is no `to_str()` check; non-UTF-8 is silently replaced.

## Reachability trace
`main → cmd_init → scan_subprojects → to_string_lossy → register_project_with_parent → write_registry`; the GUI then reads the stored path in `load_registry → reload_all_projects / switch_project → graph::load(PathBuf::from(&p.graph))`.

## Impact
Registry entries can collide or point to the wrong path. A project can be silently dropped from the registry, or the GUI can open a different (attacker-created) `graph.json` than the one discovered. This is an integrity issue, limited to local filesystem names.

## Mitigations checked
- `sub_name` uses `to_str()` with a fallback to `"project"`, which is also lossy.
- The registry schema is `String`, so it cannot represent non-UTF-8 paths.

## Recommendation
Skip, or warn on, entries whose path is not valid UTF-8 (`sub_path.to_str().ok_or(..)`). Alternatively, store paths in a lossless encoding (e.g. `OsStr` bytes, base64) and never use the lossy string as a key or file path.
