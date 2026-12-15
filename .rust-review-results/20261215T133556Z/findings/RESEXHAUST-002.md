---
id: RESEXHAUST-002
bug_class: resource-exhaustion
title: Unbounded HTTP request body read into memory in /api/handoff
location: src/main.rs:1069
function: route_handoff
confidence: High
worker: worker-2
fp_verdict: LIKELY_TP
fp_rationale: "Same as RESEXHAUST-001: unbounded read_to_string on /api/handoff; CORS wildcard allows browser-originated OOM/slowloris; additionally the meta.claudes list grows unboundedly and persists to graph.json"
severity: HIGH
attack_vector: Both
exploitability: Reliable
severity_rationale: "Remote OOM/slowloris DoS on single-threaded server; CORS simple POST reachable from browser; persisted meta.claudes growth degrades every later load_graph call and GUI layout work"
---

## Description
Same pattern as `/api/push`: `route_handoff` reads the full request body with `read_to_string` and no size cap on the serial, single-threaded `tiny_http` loop. `from`, `to`, and `summary` are attacker-sized strings. `to` is pushed into `graph.meta.claudes`, and `from`/`to` are embedded in `summary`/`detail` and saved to `graph.json`. The wildcard CORS header allows cross-site simple POSTs from a browser.

## Code
```rust
let mut body = String::new();
request.as_reader().read_to_string(&mut body)?;   // no cap
let req: HandoffReq = serde_json::from_str(&body).context("Invalid JSON body")?;
...
if !graph.meta.claudes.contains(&req.to) {
    graph.meta.claudes.push(req.to.clone());        // unbounded growth, persisted
}
```

## Data flow
- **Source:** HTTP POST body to `/api/handoff`
- **Sink:** `read_to_string` at `src/main.rs:1069`; persisted via `save_graph`
- **Validation:** none

## Reachability trace
`main → cmd_serve → incoming_requests loop → ("POST","/api/handoff") → route_handoff → read_to_string`

## Impact
OOM or blocking of the single-threaded API server. Persistent growth of `graph.json` (and of `meta.claudes`, which the GUI turns into root nodes and layout work) degrades every later load.

## Mitigations checked
- Localhost default bind; bypassable via browser cross-origin simple requests because of `Access-Control-Allow-Origin: *`.
- No body size limit, timeout, or concurrency.

## Recommendation
Apply `Read::take(MAX_BODY)`, reject oversized `Content-Length`, bound field lengths and the number of agents, and remove the wildcard CORS header.
