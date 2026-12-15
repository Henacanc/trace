---
id: OOBIDX-002
bug_class: out-of-bounds-index
title: HashMap Index on node.id field panics when graph.json key and id disagree (kills HTTP server)
location: src/main.rs:601
function: degree_score
confidence: Medium
worker: worker-3
also_known_as: [UNWRAP-001]
locations:
  - src/main.rs:601
fp_verdict: LIKELY_TP
fp_rationale: "Both framings (out-of-bounds-index / unwrap-on-untrusted) confirm same defect: graph.nodes[node_id] panics in release build when graph.json key/id disagree; find_graph_path ancestor walk means another user writing a malformed graph.json in a shared directory can crash Alice's server via any GET /api/context request"
severity: MEDIUM
attack_vector: Local
exploitability: Difficult
severity_rationale: "Local cross-user DoS: HashMap::Index panics in both debug and release, killing the single-threaded synapse serve process persistently; requires write access to an ancestor directory the victim's synapse picks up via find_graph_path ancestor walk"
---

## Description
`Graph.nodes` is a `HashMap<String, Node>` keyed by the JSON object key in `graph.json`. Each `Node` also carries its own `id` field. `score_for_task` passes `&node.id` (the field) to `degree_score`, and `degree_score` looks it up with `graph.nodes[node_id]`. The `Index` impl on `HashMap` panics with "key not found" when the key is missing.

`load_graph` never checks that each node's key matches its `node.id`. A `graph.json` such as `{"nodes":{"node_001":{"id":"node_999",...}}}` therefore panics on the first scoring call. The file can be malformed, tampered with, or hand-edited, and the context says files under the project or `~/.synapse` may be influenced by other processes.

## Code
```rust
// src/main.rs:600-606
fn degree_score(node_id: &str, graph: &Graph) -> u64 {
    let out = graph.nodes[node_id].connects.len() as u64;   // panics if no key == node.id
    ...
}

// src/main.rs:609-613
fn score_for_task(node: &Node, tokens: &[&str], graph: &Graph) -> u64 {
    ... + degree_score(&node.id, graph)
}
```

## Data flow
- **Source:** `graph.json` contents, deserialized by `load_graph` (`src/main.rs:359-372`) with no key/id consistency check.
- **Sink:** `graph.nodes[node_id]` at `src/main.rs:601`.
- **Validation:** none.

## Reachability trace
- HTTP: `cmd_serve` → `GET /api/context` → `route_context` (`src/main.rs:998`) → `score_for_task` → `degree_score` → panic. The same happens through `GET /api/search` → `route_search` (`src/main.rs:1046`).
- CLI: `synapse score` (`cmd_score`, line 821) and `synapse context` (`cmd_context`, line 846).

## Impact
`cmd_serve` handles requests on a single thread in a plain `for request in server.incoming_requests()` loop with no `catch_unwind`. One panic in a handler ends the whole HTTP API process, so the MCP server and other clients lose service until it is restarted. Every later `score`/`context`/search call also fails as long as the bad file is present, which makes the DoS persistent.

## Mitigations checked
- No key/id validation in `load_graph`.
- No `catch_unwind` around route handlers.
- Nodes created by `route_push`, `route_handoff`, `cmd_push` and the GUI `ensure_root_nodes` always use key == id, so the mismatch needs a tampered or hand-edited file. That limits the trigger to local write access to the graph file.

## Recommendation
Use `graph.nodes.get(node_id).map_or(0, |n| n.connects.len())`. Better still, pass the map key into scoring instead of `node.id`, or normalise and validate `node.id == key` in `load_graph`.
