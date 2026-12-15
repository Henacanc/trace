---
id: RESDISC-006
bug_class: result-discarded
title: HTTP server discards request.respond() io::Result
location: src/main.rs:1223
function: cmd_serve
confidence: Low
worker: worker-7
fp_verdict: TRUE_POSITIVE
fp_rationale: "Remotely reachable discarded result: respond() failure after a mutating write (push/handoff) means client never receives new node ID and may retry creating duplicate nodes; unobserved delivery failure on remote network sink"
severity: LOW
attack_vector: Remote
exploitability: Theoretical
severity_rationale: "Remote but negligible impact: response delivery failure causes unobserved client retry with duplicate node creation; no memory safety or privilege impact; server already wrote the node successfully"
---

## Description
The `synapse serve` tiny_http loop sends every response with `let _ = request.respond(...)`, discarding the `io::Result`. For mutating endpoints (`/api/push`, `/api/handoff`) the graph has already been saved. If the response write fails, neither the server nor any log records that the client never received the new node ID, and the client (MCP server) may retry and create duplicate nodes.

## Code
```rust
        let _ = request.respond(http_response(status, body));
    }
    Ok(())
}
```

## Data flow
- **Source:** localhost HTTP request (MCP server or user)
- **Sink:** `tiny_http::Request::respond` → network socket
- **Validation:** none. The result is discarded.

## Reachability trace
`main → cmd_serve → server loop → request.respond`

## Impact
Low. Delivery failures on a network sink go unobserved, with possible client retries and duplicate pushes. There is no memory-safety or privilege impact.

## Mitigations checked
- No comment accepting the discard, no logging.

## Recommendation
`if let Err(e) = request.respond(...) { eprintln!("respond failed: {e}"); }`
