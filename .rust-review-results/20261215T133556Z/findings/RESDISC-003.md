---
id: RESDISC-003
bug_class: result-discarded
title: write_registry discards create_dir_all result, silently skipping first-time registry creation
location: src/main.rs:53
function: write_registry
confidence: Medium
worker: worker-7
fp_verdict: LIKELY_FP
fp_rationale: "Silently discarded create_dir_all in local CLI path; no remote trigger; same-user scenario; impact is first-time init failure with no error message, low security relevance"
---

## Description
`write_registry` discards the `io::Result` of `fs::create_dir_all(~/.synapse)`. If the directory cannot be created (for example `HOME` is unset, so `registry_path()` falls back to `./.synapse`, or there are permission problems or a file named `.synapse` already exists), the following tmp write fails. That failure is also swallowed by `.is_ok()`, so the registry is never created and nothing is reported.

## Code
```rust
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
```

## Data flow
- **Source:** `HOME` env var / filesystem state
- **Sink:** `fs::create_dir_all` for the persisted registry directory
- **Validation:** none

## Reachability trace
`main → cmd_init → register_project → register_project_with_parent → write_registry`

## Impact
Silent failure to persist the registry, so projects never appear in the GUI. Low impact on its own, but it is a confirmed discard on a persisted sink.

## Mitigations checked
- None. No comment, no log.

## Recommendation
`fs::create_dir_all(parent).with_context(...)?` after converting `write_registry` to return `Result`.
