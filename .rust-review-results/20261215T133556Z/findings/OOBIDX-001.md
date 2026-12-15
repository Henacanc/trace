---
id: OOBIDX-001
bug_class: out-of-bounds-index
title: Stale sim edge indices after node delete index past nodes/forces in ForceSimulation::step
location: app/src/sim.rs:66
function: step
confidence: High
worker: worker-3
fp_verdict: LIKELY_FP
fp_rationale: "Real bug causing GUI crash, but triggered only by user deleting their own node in their own GUI; local GUI action, same-user, no privilege boundary crossing; no remote trigger path; note for human review: easy to trigger in normal use and merits fixing"
---

## Description
`ForceSimulation` stores edges as `(usize, usize)` positions into `self.nodes`. The GUI "Delete node" action in `detail_panel` removes the node from the sim with `app.sim.nodes.retain(|n| n.id != node_id)` (`app/src/panel.rs:1054`), but it never calls `rebuild_edges`. This shrinks `self.nodes` by one and shifts every later element down, while `self.edges` keeps the old indices.

`step()` runs 5 times per frame whenever the window is focused (`app/src/main.rs:454`). It indexes `self.nodes[*j]`, `self.nodes[*i]`, `forces[*i]` and `forces[*j]` directly with those stale indices. Edges are only rebuilt when `reload_graph()` notices the mtime change, which happens on the 2-second poll (`main.rs:428-447`). Until then, any edge that touches the old last index (`n_old - 1 == n_new`) indexes out of bounds and panics, which kills the GUI. Even when nothing panics, edges now point at the wrong nodes.

Sim node order comes from `HashMap::keys()` order, so it is effectively random. Any node with an edge can be last, which makes the panic likely in normal use on graphs with edges.

## Code
```rust
// app/src/panel.rs:1041-1058 (root cause)
if delete_node {
    if let Some(ref mut graph) = app.graph {
        graph.nodes.remove(&node_id);
        ...
    }
    app.selected = None;
    // Remove from sim
    app.sim.nodes.retain(|n| n.id != node_id);   // nodes shrink, edges NOT rebuilt
    ...
}

// app/src/sim.rs:48-73 (sink)
let n = self.nodes.len();
let mut forces = vec![Vec2::ZERO; n];
...
let edges = self.edges.clone();
for (i, j) in &edges {
    let d = self.nodes[*j].pos - self.nodes[*i].pos;     // OOB when *i or *j == old len-1
    ...
    if !self.nodes[*i].fixed { forces[*i] += dir * f; }
    if !self.nodes[*j].fixed { forces[*j] -= dir * f; }
}
```

## Data flow
- **Source:** User clicks "Delete node" in the detail panel (`app/src/panel.rs:1021-1025`, confirmed delete leads to `delete_node = true`).
- **Sink:** `self.nodes[*j]` / `forces[*i]` indexing in `ForceSimulation::step` at `app/src/sim.rs:66,71,72`.
- **Validation:** none. `step()` does not check `i < n` / `j < n`, and the delete path does not call `rebuild_edges`.

## Reachability trace
`SynapseApp::update` → `panel::detail_panel` (delete) → `app.sim.nodes.retain(...)` → next frame `SynapseApp::update` → `self.sim.step()` (`main.rs:454`) → `self.nodes[*j]` panics.

## Impact
The GUI process panics with "index out of bounds" and the user loses the window. It is easy to trigger by deleting any node in a graph that has edges. Before a panic, edges can also be applied to the wrong node pairs.

## Mitigations checked
- No bounds check in `step()`.
- `reload_graph()` rebuilds edges, but only after the 2 s mtime poll, while `step()` runs every frame.
- No `catch_unwind` around the egui update loop.
- No tests cover delete followed by `step`.

## Recommendation
After removing the node in the delete path, call `app.sim.rebuild_edges(&edge_pairs)` using the edge pairs from the updated graph, or add a `ForceSimulation::remove_node(id)` that rebuilds edges itself. As defence in depth, use `self.nodes.get(*i)` / `get(*j)` in `step()` and skip edges whose index is out of range.
