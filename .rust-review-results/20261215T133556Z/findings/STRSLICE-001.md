---
id: STRSLICE-001
bug_class: str-slice-boundary
title: Byte slice node.summary[..26] panics on multibyte summary in selected-node label chip
location: app/src/render.rs:600
function: paint_canvas
confidence: High
worker: worker-3
fp_verdict: LIKELY_TP
fp_rationale: "Confirmed: &node.summary[..26] byte slice at render.rs:600; summary reaches this via CORS-accessible POST /api/push (Access-Control-Allow-Origin: *); a browser-sent text/plain POST with multibyte at byte 25-26 persists in graph.json causing GUI panic on node selection; commit f86f9e2 missed this site"
severity: HIGH
attack_vector: Both
exploitability: Reliable
severity_rationale: "Remotely plantable panic via CORS simple POST; payload persists in graph.json giving persistent GUI DoS every time the poisoned node is selected; standard CORS attack from any web page the user visits while serve is running"
---

## Description
The selected-node label chip shortens a summary by checking its *byte* length (`node.summary.len() > 28`) and then byte-slicing `&node.summary[..26]`. If byte 26 falls inside a multi-byte UTF-8 character, `str` indexing panics ("byte index 26 is not a char boundary"). Commit `f86f9e2` ("replace byte-boundary string slices with char-safe truncation") was meant to remove this pattern, and the rest of the GUI now uses `chars().take(n)` (home.rs:580, 1131; panel.rs:285, 498, 693). This site was missed.

The summary can be planted from a remote web origin. The CLI's HTTP API (`synapse serve`) sends `Access-Control-Allow-Origin: *` (`src/main.rs:918`) and has no authentication. `route_push` reads the body with `serde_json::from_str` without checking `Content-Type`. A browser page can therefore send a "simple" cross-origin `POST /api/push` with `Content-Type: text/plain` (no preflight) and a body such as `{"type":"code","summary":"aaaaaaaaaaaaaaaaaaaaaaaaaéxxxxx"}`, where 25 ASCII bytes are followed by `é` at bytes 25-26. The summary is stored unchanged in `graph.json`. The GUI then reloads it and panics when the node is selected. Agents and local tools can produce the same thing with ordinary non-ASCII summaries (accents, CJK, emoji, `→` as used in the handoff summaries).

## Code
```rust
// app/src/render.rs:594-603
if let Some(sel_id) = sel {
    if let Some(&sp) = pos_map.get(sel_id) {
        if let Some(node) = graph.nodes.get(sel_id) {
            if !sel_id.starts_with("root_") {
                let type_name = format!("{:?}", node.node_type).to_lowercase();
                let summary_short = if node.summary.len() > 28 {
                    format!("{}…", &node.summary[..26])   // byte index, not char boundary
                } else {
                    node.summary.clone()
                };
```

## Data flow
- **Source:** `summary` field from `POST /api/push` (`route_push`, `src/main.rs:931-981`), `synapse push --summary`, or `graph.json` directly.
- **Sink:** `&node.summary[..26]` at `app/src/render.rs:600`.
- **Validation:** byte-length check only. No `is_char_boundary` and no char-based truncation.

## Reachability trace
Web page → `POST http://127.0.0.1:7384/api/push` (text/plain, CORS `*`) → `route_push` → `save_graph`. GUI `update` → mtime poll → `reload_graph` → user clicks the node (`render.rs:357`) → selected-label chip → `&node.summary[..26]` panic.

## Impact
The GUI crashes every time the poisoned node is selected. Because the data persists in `graph.json`, the crash comes back after every restart, giving a persistent GUI DoS.

## Mitigations checked
- The HTTP server binds to 127.0.0.1 by default, but CORS `*` plus the lack of a Content-Type check leaves it open to drive-by browser requests.
- No `catch_unwind` in the egui loop.
- Other truncations in the GUI were fixed to be char-safe; this one was not.

## Recommendation
Use `node.summary.chars().count() > 28` with `node.summary.chars().take(26).collect::<String>()`, or find a boundary with `floor_char_boundary`/`char_indices`. Separately, drop `Access-Control-Allow-Origin: *` and require `Content-Type: application/json` on the API.
