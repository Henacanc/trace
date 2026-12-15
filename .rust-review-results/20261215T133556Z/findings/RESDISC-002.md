---
id: RESDISC-002
bug_class: result-discarded
title: write_registry discards fs::rename result; registry updates silently lost
location: src/main.rs:58
function: write_registry
confidence: High
worker: worker-7
fp_verdict: LIKELY_FP
fp_rationale: "Real discard on a persisted sink causing silent registry update failure; same-user local CLI path only; HTTP server does not call write_registry; no privilege boundary crossing"
---

## Description
`write_registry` persists `~/.synapse/projects.json` by writing a `.tmp` file and renaming it over the original. The `fs::rename` result is dropped with `let _ =`. A failed `fs::write` of the tmp file is also handled only by `.is_ok()`, with no report. The function returns `()`, so callers (`cmd_init`, `scan_subprojects`, `update_last_active`) cannot find out that the registry was not updated. `synapse init` prints "Initialized Synapse graph" even when the project never reached the registry, so the GUI will not show it. A failed rename also leaves a stale `projects.tmp` behind.

## Code
```rust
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
```

## Data flow
- **Source:** registry mutation in `register_project_with_parent` / `update_last_active`
- **Sink:** `fs::rename` → persisted `projects.json`
- **Validation:** none. The `io::Result` is discarded.

## Reachability trace
`main → cmd_init → register_project → register_project_with_parent → write_registry → let _ = fs::rename`

## Impact
A persisted-state write failure goes unreported. The registry and the per-project graphs fall out of sync (the project exists on disk but not in the registry), and the user sees a success message. This is an integrity and availability issue for the registry, not memory safety.

## Mitigations checked
- No logging, no return value, no comment saying the discard is intentional.
- `save_graph` (src/main.rs:374), by contrast, propagates the same operations correctly with `?`.

## Recommendation
Return `anyhow::Result<()>` from `write_registry` and propagate it with `?`, as `save_graph` already does, including the `create_dir_all` and `fs::write` results.
