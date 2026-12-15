---
id: STRSLICE-002
bug_class: str-slice-boundary
title: Byte slice node_id[..min(8)] in detail panel header panics on multibyte root_<agent> ids
location: app/src/panel.rs:782
function: detail_panel
confidence: High
worker: worker-3
fp_verdict: LIKELY_TP
fp_rationale: "Confirmed: resolve_claude_id accepts any by string without validation; by field flows directly into graph.meta.claudes and GUI creates root_{name} node IDs; CORS-accessible POST plants by=ab€ giving root id root_ab€ where byte 8 is mid-char, panicking at panel.rs:782 when user clicks agent root node"
severity: HIGH
attack_vector: Both
exploitability: Reliable
severity_rationale: "Remotely plantable panic via CORS simple POST with multibyte by field; agent root node appears on canvas and clicking it persistently crashes the GUI; payload persists in graph.json across restarts"
---

## Description
The detail panel header shows a short node ID with `&node_id[..node_id.len().min(8)]`, a byte slice. When byte 8 falls inside a multi-byte UTF-8 character, the slice panics.

Node IDs are not always `node_NNN`. The GUI's `ensure_root_nodes` (`app/src/graph.rs:223-226`) creates a node `root_{name}` for every entry in `graph.meta.claudes`. Those agent names are free-form strings taken from the HTTP `by` field (`route_push`, `src/main.rs:951-967`), the handoff `to` field (`route_handoff`, line 1085), `--by`, or `SYNAPSE_CLAUDE_ID`. With `by = "ab€"` the root id is `root_ab€`: bytes 0-4 are `root_`, 5 is `a`, 6 is `b`, and 7-9 are `€`, so byte 8 is not a char boundary. Root nodes are drawn and returned by `hit_test` (`render.rs:30-36` iterates all `sim.nodes`), so clicking the agent's root node selects it and opens `detail_panel`, which panics.

The HTTP API sends `Access-Control-Allow-Origin: *` with no auth and does not check `Content-Type`. Any web page can therefore plant the agent name with a no-preflight `text/plain` `POST /api/push` such as `{"type":"code","summary":"x","by":"ab€"}`.

## Code
```rust
// app/src/panel.rs:713-714
pub fn detail_panel(ui: &mut Ui, app: &mut SynapseApp) {
    let Some(node_id) = app.selected.clone() else { return; };
...
// app/src/panel.rs:782-783
ui.label(RichText::new(&node_id[..node_id.len().min(8)])   // byte index 8 may split a char
    .monospace().size(9.5).color(Color32::from_white_alpha(55)));
```

## Data flow
- **Source:** HTTP `POST /api/push` `by` field, or `POST /api/handoff` `to`, which goes into `graph.meta.claudes` and from there into `ensure_root_nodes` → `root_{name}`. Also `--by`, `SYNAPSE_CLAUDE_ID`, or `graph.json` node keys directly.
- **Sink:** `&node_id[..node_id.len().min(8)]` at `app/src/panel.rs:782`.
- **Validation:** only `min(len)` bounds the length. There is no char-boundary check.

## Reachability trace
Web page or local process → `route_push` (adds `by` to `meta.claudes`) → GUI `reload_graph` → `ensure_root_nodes` inserts `root_ab€` → user clicks the agent root on the canvas (`render.rs:357`, `hit_test`) → `detail_panel` → panic at line 782.

## Impact
The GUI crashes whenever the agent's root node is selected. The bad agent name stays in `graph.json`, so the crash happens again after every restart.

## Mitigations checked
- None. Commit `f86f9e2` changed other truncations to `chars().take(n)` but left this one.
- No `catch_unwind` in the egui loop.

## Recommendation
Use `let short: String = node_id.chars().take(8).collect();`, the same pattern already used at panel.rs:693. Also validate agent names (ASCII `[A-Za-z0-9_-]`) at the API and CLI boundary.
