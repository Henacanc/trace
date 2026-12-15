---
id: RESDISC-005
bug_class: result-discarded
title: save_view_state discards fs::write result for persisted view state
location: app/src/main.rs:48
function: save_view_state
confidence: Medium
worker: worker-7
fp_verdict: LIKELY_FP
fp_rationale: "Silently discarded write of pan/zoom view state; local GUI path only; no security impact; same-user; reader tolerates corrupt state via .ok(); purely a UI-preferences reliability issue"
---

## Description
`save_view_state` writes the per-project canvas pan/zoom to `~/.synapse/<hash>/view.json` and drops both the `create_dir_all` result (line 44) and the `fs::write` result (line 48) with `let _ =`. The write is a non-atomic truncate-then-write, so a torn write leaves invalid JSON. `load_view_state` then silently falls back via `.ok()?`. Failures are never reported.

## Code
```rust
fn save_view_state(graph_path: &str, pan: egui::Vec2, zoom: f32) {
    let path = view_state_path(graph_path);
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let state = CanvasViewState { pan_x: pan.x, pan_y: pan.y, zoom };
    if let Ok(json) = serde_json::to_string(&state) {
        let _ = std::fs::write(&path, json);
    }
}
```

## Data flow
- **Source:** GUI pan/zoom state on project switch (app/src/main.rs:370)
- **Sink:** `std::fs::write(view.json)`, result discarded
- **Validation:** none

## Reachability trace
`SynapseApp::switch_project → save_view_state → let _ = std::fs::write`

## Impact
Low: UI preferences are silently lost. It is still a confirmed discard on a persisted sink.

## Mitigations checked
- Reader tolerates corrupt state (`.ok()?`), so there is no crash.

## Recommendation
Log the error (`if let Err(e) = ... { eprintln!(...) }`) or add a comment explicitly accepting best-effort persistence. Use tmp+rename.
