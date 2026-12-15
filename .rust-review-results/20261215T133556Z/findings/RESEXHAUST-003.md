---
id: RESEXHAUST-003
bug_class: resource-exhaustion
title: Quadratic degree_score scan per node on every /api/context and /api/search request
location: src/main.rs:602
function: degree_score
confidence: Medium
worker: worker-2
fp_verdict: LIKELY_TP
fp_rationale: "Confirmed: O(N * (N + edges)) per request with no caching; GET endpoints reachable via CORS simple request from browser; compound with RESEXHAUST-001 to grow graph then amplify CPU cost per scoring request"
severity: MEDIUM
attack_vector: Both
exploitability: Difficult
severity_rationale: "Remote CPU-exhaustion DoS on single-threaded server requiring graph growth (compound with RESEXHAUST-001); GET requests reachable from browser; .min(10) caps score, not the scan work; difficult because impact requires a large graph"
---

## Description
`score_for_task` is called once per node in the graph, and each call runs `degree_score`, which scans **all** nodes and their `connects` lists to count in-edges. So each `/api/context` and `/api/search` request costs O(N * (N + total_edges)). An attacker can grow N and the edge count without limit through `/api/push` (and every pushed node may carry a large `connects` list of existing IDs, since each entry only has to exist). Both endpoints are GET requests reachable cross-origin (wildcard CORS, no preflight for simple GET), and the server is single-threaded, so a few requests against a large graph keep the CPU busy and stall all other clients. `score_node` also builds a lowercase copy of each node's full `detail` for every request.

## Code
```rust
fn degree_score(node_id: &str, graph: &Graph) -> u64 {
    let out = graph.nodes[node_id].connects.len() as u64;
    let inn = graph.nodes.values()                       // full scan per node
        .filter(|n| n.connects.iter().any(|c| c == node_id))
        .count() as u64;
    (out + inn).min(10)
}

fn score_for_task(node: &Node, tokens: &[&str], graph: &Graph) -> u64 {
    score_node(node, tokens) as u64 * 100
        + recency_score(&node.timestamp) * 10
        + degree_score(&node.id, graph)
}
// route_search / route_context:
let mut scored = graph.nodes.values().map(|n| (score_for_task(n, &tokens, &graph), n)).collect();
```

## Data flow
- **Source:** node count and `connects` lists, attacker-grown via `POST /api/push` (unbounded); query via `GET /api/search?q=` or `/api/context?task=`
- **Sink:** nested iteration in `degree_score` at `src/main.rs:602`
- **Validation:** none; no node-count, connects-length, or time budget

## Reachability trace
`cmd_serve → ("GET","/api/search") → route_search → score_for_task (per node) → degree_score (full scan)`; the same applies to `route_context`, `cmd_score`, and `cmd_context`.

## Impact
CPU exhaustion of the single-threaded API server (availability DoS for the MCP server and agents that depend on it); the CLI `context`/`score` commands, which the project tells agents to run at session start, also slow down.

## Mitigations checked
- `.min(10)` caps the score, not the work.
- No caching of back-link counts; no request timeout.

## Recommendation
Precompute in-degree once per request (one pass building a `HashMap<&str, usize>`, as `app/src/graph.rs::back_links` does), cap `connects` length and node count on push, and add rate limiting or a timeout.
