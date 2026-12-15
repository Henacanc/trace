---
id: LOSSYSTR-002
bug_class: lossy-str-conversion
title: cmd_init registers canonicalized cwd-derived paths via to_string_lossy
location: src/main.rs:439
function: cmd_init
confidence: Low
worker: worker-7
fp_verdict: LIKELY_FP
fp_rationale: "Source is the user's own CWD/canonicalized path; non-UTF-8 path only appears if the user themselves is working in a non-UTF-8 directory, which is a same-user self-inflicted scenario with no privilege boundary crossing"
---

## Description
`synapse init` derives the graph path from the current working directory (`find_graph_path` → `current_dir()`), canonicalizes it (resolving symlinks), and writes both the project path (line 437) and the graph path (line 439) into `~/.synapse/projects.json` with `to_string_lossy()`. If any component of the canonical path is not valid UTF-8 (including a component reached through a symlink), the stored registry `path`/`graph` contains U+FFFD and no longer refers to the real file. The registry uses `path` as a dedup key and `graph` as a filesystem path that the GUI opens, so the entry either points to nothing or, if a sibling directory with the literal U+FFFD name exists, to a different project. Different non-UTF-8 project directories can also collapse to the same key.

## Code
```rust
    let abs_graph = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let abs_proj  = abs_graph.parent()
        .and_then(|p| p.parent())
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|| ".".to_string());
    register_project(project, &abs_proj, &abs_graph.to_string_lossy());
```

## Data flow
- **Source:** process cwd / filesystem path components (`std::env::current_dir`, `canonicalize`)
- **Sink:** registry `path`/`graph` strings, used as the dedup key (src/main.rs:69) and as the GUI file-open path
- **Validation:** none

## Reachability trace
`main → find_graph_path → cmd_init → to_string_lossy → register_project → write_registry`

## Impact
Low. A misregistered project or registry key collision means the GUI shows nothing for the project, or another project's graph.

## Mitigations checked
- None. The `canonicalize` error is also swallowed with `unwrap_or_else`.

## Recommendation
Reject non-UTF-8 paths explicitly (`abs_graph.to_str().context("non-UTF-8 path")?`) instead of silently substituting.
