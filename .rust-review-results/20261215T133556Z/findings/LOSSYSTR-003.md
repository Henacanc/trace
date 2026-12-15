---
id: LOSSYSTR-003
bug_class: lossy-str-conversion
title: cmd_push uses lossy graph path string as registry lookup key
location: src/main.rs:524
function: cmd_push
confidence: Low
worker: worker-7
fp_verdict: LIKELY_FP
fp_rationale: "Source is the cwd-derived graph path; only triggered if user runs synapse push from a non-UTF-8 path; same-user scenario, no privilege boundary; impact is incorrect last_active timestamp update on wrong registry entry"
---

## Description
After saving a node, `cmd_push` calls `update_last_active(&path.to_string_lossy())`, and `update_last_active` finds the registry entry with `e.graph == graph`. Because the key comes from a lossy conversion, a non-UTF-8 graph path can match the wrong registry entry when two projects collapse to the same U+FFFD string. In that case the other project's `last_active` is updated and the registry is rewritten. It can also fail to match at all.

## Code
```rust
    save_graph(&graph, path)?;
    update_last_active(&path.to_string_lossy());
...
fn update_last_active(graph: &str) {
    let mut reg = read_registry();
    if let Some(entry) = reg.projects.iter_mut().find(|e| e.graph == graph) {
        entry.last_active = now_iso();
        write_registry(&reg);
    }
}
```

## Data flow
- **Source:** cwd-derived graph path (`find_graph_path`)
- **Sink:** registry lookup key in `update_last_active` (src/main.rs:113)
- **Validation:** none

## Reachability trace
`main → find_graph_path → cmd_push → update_last_active(to_string_lossy)`

## Impact
Low: the wrong project's activity timestamp is updated, or none is. This is a minor integrity issue in GUI ordering and active-status display.

## Mitigations checked
- None.

## Recommendation
Compare `Path`/`OsStr` values (e.g. `Path::new(&e.graph) == path`), or reject non-UTF-8 paths at registration time.
