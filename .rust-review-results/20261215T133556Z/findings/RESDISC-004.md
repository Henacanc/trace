---
id: RESDISC-004
bug_class: result-discarded
title: GUI delete_from_registry discards non-atomic fs::write result while UI drops project anyway
location: app/src/main.rs:103
function: delete_from_registry
confidence: High
worker: worker-7
fp_verdict: LIKELY_FP
fp_rationale: "Real bug: non-atomic GUI write can trigger RESDISC-001 registry wipe when CLI reads truncated file; but entire chain is same-user local GUI+CLI, no remote trigger, no privilege boundary crossing; note for human review: combine with RESDISC-001 fix"
---

## Description
When the user deletes a project in the GUI home view, `delete_from_registry` rewrites `~/.synapse/projects.json` in place with a plain `std::fs::write` and discards the result with `let _ =`. This has two consequences:
1. If the write fails, the caller (app/src/main.rs:603-605) still removes the project from `self.projects` / `self.project_graphs`. The UI shows the project as deleted, but it comes back on the next registry reload. Disk and UI disagree, and no error is shown.
2. Unlike the CLI's tmp+rename, `fs::write` truncates the file and then writes it. A crash or partial write, or a concurrent CLI `read_registry` during the write, sees a truncated or invalid `projects.json`. The CLI's `read_registry` (src/main.rs:44-47, RESDISC-001) silently turns that into an empty registry and then overwrites the file. The unchecked, non-atomic write is therefore a trigger for whole-registry loss.

## Code
```rust
fn delete_from_registry(graph_path: &str) {
    ...
    if let Ok(out) = serde_json::to_string_pretty(&v) {
        let _ = std::fs::write(&path, out);
    }
}
// caller, app/src/main.rs:602
home::HomeAction::DeleteProject(gp) => {
    delete_from_registry(&gp);
    self.projects.retain(|p| p.graph != gp);
    self.project_graphs.remove(&gp);
```

## Data flow
- **Source:** GUI "delete project" action (`home::HomeAction::DeleteProject`)
- **Sink:** `std::fs::write(projects.json)`, result discarded
- **Validation:** none

## Reachability trace
`SynapseApp::update → home view → HomeAction::DeleteProject(gp) → delete_from_registry → let _ = std::fs::write`

## Impact
A persisted-state write failure goes unreported, and the UI state no longer matches disk. Combined with the CLI's error-swallowing reader, a torn write can lead to loss of the entire project registry.

## Mitigations checked
- No logging, no comment accepting the discard, no atomic rename.

## Recommendation
Write to a tmp file and `rename`. Return `Result` and only update in-memory state on success; otherwise show or log the error.
