---
id: RESDISC-001
bug_class: result-discarded
title: read_registry swallows read/parse errors, causing the next write to wipe projects.json
location: src/main.rs:45
function: read_registry
confidence: High
worker: worker-7
fp_verdict: LIKELY_FP
fp_rationale: "Real bug with serious data-loss impact, but no REMOTE trigger (HTTP server does not call read_registry); same-user CLI/GUI race condition with no privilege boundary crossing; note for human review: data-loss risk is real and deserves a fix outside the security threat model"
---

## Description
`read_registry` turns every I/O and JSON parse failure into `Registry::default()` (an empty project list) by chaining `.ok()` and `.unwrap_or_default()`. The error is never inspected, logged, or propagated. Every caller then changes the registry and calls `write_registry`, which atomically replaces `~/.synapse/projects.json` with the in-memory copy. So if `projects.json` is briefly unreadable or malformed, the next `synapse init` (`register_project`), `scan_subprojects`, or `synapse push` (`update_last_active`, but only when a matching entry exists) overwrites the file with a registry that holds only the newly registered project(s). Every other registered project, along with its color, icon, and description metadata, is permanently lost.

Ways the file can become malformed:
- the GUI's `delete_from_registry` (app/src/main.rs:103) writes `projects.json` in place with a plain, non-atomic `fs::write`, so a concurrent CLI read can see a truncated file;
- a crash or disk-full during that non-atomic GUI write;
- any other local process that can write `~/.synapse/` (trust boundary noted in context);
- a schema mismatch, e.g. a field type the CLI's `ProjectEntry` rejects.

## Code
```rust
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
...
fn register_project_with_parent(name: &str, proj_path: &str, graph: &str, parent: Option<String>) {
    let mut reg = read_registry();          // empty on any error
    ...
        reg.projects.push(ProjectEntry { ... });
    ...
    write_registry(&reg);                   // overwrites projects.json
}
```

## Data flow
- **Source:** contents of `~/.synapse/projects.json` (shared with the GUI, and writable by other local processes)
- **Sink:** `write_registry` → `fs::rename(tmp, projects.json)` at src/main.rs:58
- **Validation:** none. The read/parse error is dropped by `.ok()` and replaced with an empty default.

## Reachability trace
`main → cmd_init → register_project → register_project_with_parent → read_registry (error swallowed) → write_registry`; also `cmd_init → scan_subprojects → register_project_with_parent`.

## Impact
Silent, permanent data loss of the whole project registry, i.e. integrity loss on a persisted sink. A local attacker, or just a GUI/CLI write race, can make the next CLI invocation destroy every other project entry. The user gets no error message.

## Mitigations checked
- `write_registry` uses tmp+rename, which protects against torn CLI writes but not against writing back a wrongly empty registry.
- No backup of the previous `projects.json` is kept.
- No logging of the parse failure.

## Recommendation
Make `read_registry` return `Result<Registry>`. Treat "file missing" as empty, but propagate read/parse errors, or at least refuse to write back after a failed parse (for example, rename the bad file to `projects.json.corrupt` before starting fresh). Make the GUI writer atomic as well.
