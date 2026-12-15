---
id: UNWRAP-001
bug_class: unwrap-on-untrusted
title: HashMap index panics when a graph.json node's id differs from its map key
location: src/main.rs:601
function: degree_score
confidence: Medium
worker: worker-2
merged_into: OOBIDX-002
---

## Description
`degree_score` indexes `graph.nodes[node_id]` with `node.id` (the `id` field inside the node value), but the map is keyed by the JSON object key. `HashMap`'s `Index` impl is `get(..).expect("key not found")`. Nothing in `load_graph` checks that `nodes[k].id == k`, so a `graph.json` where any node's inner `id` does not match its key (hand-edited, written by another tool or the Go MCP server, or tampered with by another local process that can write the project directory) makes `degree_score` panic. This is an implicit unwrap on file-derived data.

## Code
```rust
fn degree_score(node_id: &str, graph: &Graph) -> u64 {
    let out = graph.nodes[node_id].connects.len() as u64;   // panics: key not found
    ...
}
fn score_for_task(node: &Node, tokens: &[&str], graph: &Graph) -> u64 {
    ... + degree_score(&node.id, graph)                       // node.id, not the map key
}
```
Example `graph.json` fragment that triggers it:
```json
"nodes": { "node_001": { "id": "node_XYZ", "type": "code", ... } }
```

## Data flow
- **Source:** `.synapse/graph.json` (or legacy `graph.json` found by walking up from CWD), parsed by `load_graph`
- **Sink:** `graph.nodes[node_id]` at `src/main.rs:601`
- **Validation:** none; key/id consistency is never checked

## Reachability trace
`cmd_serve → route_search / route_context → score_for_task → degree_score → Index::index → panic`; also `cmd_score` and `cmd_context` from the CLI.

## Impact
A panic inside `cmd_serve` unwinds out of the request loop and terminates the whole `synapse serve` process, so one malformed graph file causes a persistent DoS of the API. It also crashes `synapse context`/`synapse score`, which agents are told to run at the start of every session. `find_graph_path` walks up parent directories, so a `graph.json` planted in a parent directory (e.g. a shared or world-writable ancestor) is picked up too.

## Mitigations checked
- No `#[deny(clippy::indexing_slicing)]`.
- No `catch_unwind` around request handling.

## Recommendation
Use `graph.nodes.get(node_id).map_or(0, |n| n.connects.len())`, or simply `node.connects.len()` by passing the `&Node`. Optionally validate key/id consistency in `load_graph`.
