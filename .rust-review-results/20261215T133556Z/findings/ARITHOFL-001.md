---
id: ARITHOFL-001
bug_class: arithmetic-overflow
title: Unchecked node_counter increment from graph.json in /api/push (debug panic, release wrap overwrites nodes)
location: src/main.rs:963
function: route_push
confidence: Medium
worker: worker-2
fp_verdict: LIKELY_FP
fp_rationale: "Triggering requires node_counter near u64::MAX in graph.json; pure remote attack needs ~1.8e19 pushes (infeasible); local cross-user scenario via ancestor graph.json walk is contrived; unlike OOBIDX-002, debug-only panic and release wrap affect attacker-planted nodes, not victim production data"
---

## Description
`graph.meta.node_counter` is deserialized directly from `graph.json` as a `u64` and incremented with plain `+= 1`. The workspace sets no `overflow-checks`, so a debug build panics when the counter is `u64::MAX`, and a release build wraps it to `0` without any error. After the wrap, IDs restart at `node_000`, `node_001`, … and `graph.nodes.insert(id, …)` **silently replaces** existing nodes with those IDs, destroying recorded history (including `safeguard` nodes). This is a release-silent wrap on an identifier-allocation counter.

## Code
```rust
let mut graph = load_graph(path)?;            // node_counter from file, unvalidated
...
graph.meta.node_counter += 1;                 // overflow: panic (debug) / wrap to 0 (release)
let id = node_id(graph.meta.node_counter);
...
graph.nodes.insert(id.clone(), Node { ... }); // overwrites existing node with same id
save_graph(&graph, path)?;
```

## Data flow
- **Source:** `meta.node_counter` in `.synapse/graph.json`
- **Sink:** `graph.meta.node_counter += 1` at `src/main.rs:963`
- **Validation:** none (no range check, no collision check before `insert`)

## Reachability trace
`cmd_serve → ("POST","/api/push") → route_push → load_graph → node_counter += 1`

## Impact
Debug builds: a panic kills the whole `synapse serve` process (persistent DoS until the file is fixed). Release builds: a silent wrap, after which each push overwrites a prior node, so graph integrity is lost (audit records such as safeguard nodes can be erased). Triggering it requires writing `node_counter` near `u64::MAX` into `graph.json` (a local file-tamper precondition).

## Mitigations checked
- `overflow-checks` not set in `Cargo.toml`; release wraps.
- No `checked_add`; no `contains_key` check before insert.

## Recommendation
Use `graph.meta.node_counter.checked_add(1).context("node counter overflow")?`, and refuse to insert when `graph.nodes.contains_key(&id)`.
