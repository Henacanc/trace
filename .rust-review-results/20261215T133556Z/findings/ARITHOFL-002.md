---
id: ARITHOFL-002
bug_class: arithmetic-overflow
title: Unchecked node_counter increment in CLI push (debug panic, release wrap overwrites nodes)
location: src/main.rs:494
function: cmd_push
confidence: Medium
worker: worker-2
fp_verdict: LIKELY_FP
fp_rationale: "Same analysis as ARITHOFL-001: local file-tamper precondition to reach u64::MAX; CLI path only triggers after graph.json is pre-seeded with near-MAX counter; same-user scenario, no privilege boundary crossing"
---

## Description
Same root cause as ARITHOFL-001, in the CLI `synapse push` path. `node_counter` comes from `graph.json` without validation and is incremented with `+= 1`. Under default profiles (no `overflow-checks`) a release build wraps to 0, and the following inserts overwrite existing `node_000`/`node_001`/… entries. A debug build panics.

## Code
```rust
let mut graph = load_graph(path)?;
...
graph.meta.node_counter += 1;
let id = node_id(graph.meta.node_counter);
...
graph.nodes.insert(id.clone(), n);
save_graph(&graph, path)?;
```

## Data flow
- **Source:** `meta.node_counter` in `graph.json` (found by walking up from CWD in `find_graph_path`)
- **Sink:** `graph.meta.node_counter += 1` at `src/main.rs:494`
- **Validation:** none

## Reachability trace
`main → Commands::Push → cmd_push → load_graph → node_counter += 1`

## Impact
Silent overwriting of existing graph nodes in release builds, or a CLI panic in debug builds. Requires a tampered or malformed `graph.json`.

## Mitigations checked
- No `overflow-checks`, no `checked_add`, no collision check.

## Recommendation
Use `checked_add(1)` and return an error on overflow; reject inserts whose ID already exists.
