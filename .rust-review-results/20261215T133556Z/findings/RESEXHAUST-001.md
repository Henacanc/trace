---
id: RESEXHAUST-001
bug_class: resource-exhaustion
title: Unbounded HTTP request body read into memory in /api/push on single-threaded server
location: src/main.rs:948
function: route_push
confidence: High
worker: worker-2
fp_verdict: LIKELY_TP
fp_rationale: "Confirmed: read_to_string with no cap on single-threaded server; Access-Control-Allow-Origin: * allows browser-originated simple POST (text/plain, no preflight) from any web page the user visits to send a GB-sized body causing OOM or slowloris"
severity: HIGH
attack_vector: Both
exploitability: Reliable
severity_rationale: "Remote OOM/slowloris DoS: single-threaded server blocks on unbounded body read; CORS wildcard makes localhost endpoint reachable from browser with no user interaction beyond visiting a malicious page; oversized nodes also persist to disk amplifying cost on every future load"
---

## Description
`route_push` reads the entire HTTP request body into a `String` with `read_to_string` and no size limit. `tiny_http` does not enforce a maximum body size (and supports chunked transfer encoding, so `Content-Length` need not be declared). The `serve` loop processes `server.incoming_requests()` sequentially on a single thread, so one client can (a) send a multi-GB body to exhaust RAM, or (b) trickle a body slowly to block every other request (slowloris). The parsed `detail`/`summary`/`tags` fields are also persisted unbounded to `graph.json`, and every subsequent request re-reads and re-parses the entire file (`load_graph`), amplifying the cost on all later requests and in the GUI that polls the file.

The server sends `Access-Control-Allow-Origin: *` and does not check `Content-Type`, so a POST with `Content-Type: text/plain` (a CORS "simple request", no preflight) from any web page the local user visits reaches this handler — the localhost bind does not keep browser-originated requests out.

## Code
```rust
fn route_push(request: &mut tiny_http::Request, path: &Path) -> Result<String> {
    ...
    let mut body = String::new();
    request.as_reader().read_to_string(&mut body)?;          // no cap
    let req: PushReq = serde_json::from_str(&body).context("Invalid JSON body")?;
    ...
    graph.nodes.insert(id.clone(), Node { ..., detail: req.detail, ... });
    save_graph(&graph, path)?;                                 // persisted unbounded
```

## Data flow
- **Source:** HTTP POST body to `/api/push` (any localhost client, or any web origin via CORS simple request)
- **Sink:** `request.as_reader().read_to_string(&mut body)` at `src/main.rs:948`; then `save_graph` persisting the data
- **Validation:** none; no body-size, field-length, or node-count limit

## Reachability trace
`main → cmd_serve → for request in server.incoming_requests() → ("POST","/api/push") → route_push → read_to_string`

## Impact
Memory exhaustion / OOM kill of the `synapse serve` process; a single slow connection blocks all other API clients (serial loop); persisted oversized nodes make every later `load_graph` (CLI, server, GUI poll) slow and memory-heavy, giving a persistent DoS until `graph.json` is hand-edited.

## Mitigations checked
- Bind defaults to `127.0.0.1`, but `--host` is configurable and `Access-Control-Allow-Origin: *` plus lack of Content-Type checks allow browser-originated cross-site POSTs.
- No `Read::take` limit, no timeout, no worker pool.
- No fuzzing/sanitizer coverage.

## Recommendation
Wrap the reader with `request.as_reader().take(MAX_BODY)` (e.g. 1 MiB) and reject with 413 when `request.body_length()` exceeds the limit; cap `summary`/`detail`/`tags`/`connects` lengths; require `Content-Type: application/json`; drop the wildcard CORS header; handle requests on a bounded thread pool with read timeouts.
