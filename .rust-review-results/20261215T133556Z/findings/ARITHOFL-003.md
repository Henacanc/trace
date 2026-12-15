---
id: ARITHOFL-003
bug_class: arithmetic-overflow
title: Unchecked node_counter increment in /api/handoff (debug panic, release wrap overwrites nodes)
location: src/main.rs:1088
function: route_handoff
confidence: Medium
worker: worker-2
fp_verdict: LIKELY_FP
fp_rationale: "Same analysis as ARITHOFL-001: requires pre-seeded near-MAX counter in graph.json; HTTP trigger cannot advance counter to u64::MAX without prior local file manipulation; no attacker-reachable path under realistic threat model"
---

## Description
Same root cause as ARITHOFL-001, in the HTTP `/api/handoff` handler. `graph.meta.node_counter += 1` on a file-derived `u64` with no range check. In debug builds this panics and kills `synapse serve`. In release builds it wraps to 0, and the handoff node then overwrites an existing node through `graph.nodes.insert`.

## Code
```rust
let mut graph = load_graph(path)?;
...
graph.meta.node_counter += 1;
let id = node_id(graph.meta.node_counter);
...
graph.nodes.insert(id.clone(), Node { ... node_type: NodeType::Handoff, ... });
```

## Data flow
- **Source:** `meta.node_counter` in `graph.json`
- **Sink:** `graph.meta.node_counter += 1` at `src/main.rs:1088`
- **Validation:** none

## Reachability trace
`cmd_serve → ("POST","/api/handoff") → route_handoff → node_counter += 1`

## Impact
Debug: the server process crashes. Release: nodes are silently overwritten. Requires a tampered `graph.json`.

## Mitigations checked
- No `overflow-checks` in profiles; no `checked_add`.

## Recommendation
Use `checked_add(1)` with error propagation, and check for ID collisions before inserting.
