---
id: ARITHOFL-004
bug_class: arithmetic-overflow
title: Unchecked node_counter increment in CLI handoff (debug panic, release wrap overwrites nodes)
location: src/main.rs:731
function: cmd_handoff
confidence: Medium
worker: worker-2
fp_verdict: LIKELY_FP
fp_rationale: "Same analysis as ARITHOFL-001: CLI handoff path only reaches overflow after graph.json node_counter is pre-seeded to near u64::MAX; implausible without prior local file write; no privilege boundary crossing in same-user scenario"
---

## Description
Same root cause as ARITHOFL-001, in the CLI `synapse handoff` command. A file-derived `node_counter` is incremented with plain `+= 1`. Release builds wrap to 0, and the new handoff node overwrites an existing node with the same `node_NNN` ID. Debug builds panic.

## Code
```rust
let mut graph = load_graph(path)?;
...
graph.meta.node_counter += 1;
let id = node_id(graph.meta.node_counter);
...
graph.nodes.insert(id.clone(), handoff_node);
```

## Data flow
- **Source:** `meta.node_counter` in `graph.json`
- **Sink:** `graph.meta.node_counter += 1` at `src/main.rs:731`
- **Validation:** none

## Reachability trace
`main → Commands::Handoff → cmd_handoff → node_counter += 1`

## Impact
Silent loss of graph nodes (release) or a CLI crash (debug). Requires a tampered `graph.json`.

## Mitigations checked
- No `overflow-checks`; no `checked_add`; no collision check.

## Recommendation
Use `checked_add(1)` and reject colliding IDs.
