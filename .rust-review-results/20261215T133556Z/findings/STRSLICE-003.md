---
id: STRSLICE-003
bug_class: str-slice-boundary
title: Byte slice id[..min(8)] in link_row_clickable panics on multibyte linked node ids
location: app/src/panel.rs:1071
function: link_row_clickable
confidence: Medium
worker: worker-3
fp_verdict: LIKELY_TP
fp_rationale: "Confirmed: &id[..id.len().min(8)] byte slice at panel.rs:1071 in link_row_clickable; second CORS POST can push a node with connects=[root_ab€] triggering panic when either node's detail panel is opened and links section renders link_row_clickable with the multibyte id"
severity: HIGH
attack_vector: Both
exploitability: Reliable
severity_rationale: "Remotely plantable via two CORS simple POSTs (plant agent name, then connect); GUI crashes when detail panel is opened on any node linked to/from the multibyte-id root node; persistent across restarts"
---

## Description
`link_row_clickable` renders every "CONNECTS TO" and "REFERENCED BY" entry in the detail panel. It computes `let short_id = &id[..id.len().min(8)];`, which is a byte slice and panics if byte 8 is not a UTF-8 char boundary.

The ids come from `node.connects`, which is filtered to existing keys (`panel.rs:965-968`), and from `back_links`. Multibyte ids already exist in normal use: the GUI creates `root_{agent}` nodes from free-form agent names (`graph.rs:223-226`). `route_push` accepts any `connects` entry that is an existing key (`src/main.rs:958-962`). An attacker can therefore:

1. Plant agent `ab€` with one `POST /api/push` `{"by":"ab€",...}`. The GUI then creates and saves `root_ab€`.
2. Push a node with `"connects":["root_ab€"]`.

Opening the detail panel for either the new node (out link) or the root (in link) calls `link_row_clickable("root_ab€")`. Byte 8 falls inside `€`, so it panics. Hand-written `graph.json` keys and `connects` with non-ASCII ids reach it the same way.

## Code
```rust
// app/src/panel.rs:1070-1072
fn link_row_clickable(ui: &mut Ui, id: &str, graph: &graph::Graph) -> Option<String> {
    let short_id = &id[..id.len().min(8)];     // panics if byte 8 is mid-char
    if let Some(n) = graph.nodes.get(id) {
```

## Data flow
- **Source:** `connects` / `back_links` ids. These originate in `graph.json`, `POST /api/push` `connects` (CORS `*`, no auth, no Content-Type check), and GUI-created `root_{agent}` ids.
- **Sink:** `&id[..id.len().min(8)]` at `app/src/panel.rs:1071`.
- **Validation:** length is clamped, but there is no char-boundary check.

## Reachability trace
`SynapseApp::update` → `panel::detail_panel` (`main.rs:694`) → links section (`panel.rs:978-993`) → `link_row_clickable(ui, id, ...)` → panic.

## Impact
The GUI crashes whenever the detail panel is opened on a node linked to or from a multibyte-id node. The data persists, so the crash repeats.

## Mitigations checked
- None. No `catch_unwind`. Other sites in the same file use `chars().take(n)`, but this one does not.

## Recommendation
Replace with `let short_id: String = id.chars().take(8).collect();`. Also restrict agent names and node ids to ASCII at the CLI and API boundary.
