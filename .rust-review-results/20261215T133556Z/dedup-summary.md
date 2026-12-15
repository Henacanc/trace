---
stage: dedup-judge
total_findings_in: 29
working_set_size: 29
unparseable_locations: 0
multi_locations: 0
tier1_merges: 0
tier2_merges: 0
tier3_merges: 1
primaries_after_dedup: 28
related_groups: 7
---

# Dedup Summary

## Location parse health

| Class | Count | Example IDs |
|-------|-------|-------------|
| parseable (`path:line`) | 29 | ARITHOFL-001, CARGOLINT-001, LOSSYSTR-001, OOBIDX-001, RESDISC-001, ... |
| markdown-link (recovered) | 0 | — |
| multi-location (skipped Tier 1) | 0 | — |
| unparseable (skipped Tier 1) | 0 | — |

All 29 findings had cleanly parseable `path:line` locations. Four findings (CARGOLINT-001, CARGOLINT-002, MSRV-001, MSRV-002) carry `function: (file-level)` and were excluded from Tier 2 and Tier 3 same-function buckets.

## Tier 1 — exact-location same-class merges (deterministic)

No merges. Every `(path, line, bug_class)` triple is unique across all 29 findings.

Notable collisions that were correctly NOT merged (different `bug_class` in Tier 1):
- `src/main.rs:601` — OOBIDX-002 (`out-of-bounds-index`) vs UNWRAP-001 (`unwrap-on-untrusted`) — same line, different class → Tier 1 keeps separate, Tier 3 handles.
- `Cargo.toml:5` — CARGOLINT-001 (`cargo-lint-config`) vs MSRV-001 (`msrv-mismatch`) — same line, different class → kept separate.
- `app/Cargo.toml:1` — CARGOLINT-002 (`cargo-lint-config`) vs MSRV-002 (`msrv-mismatch`) — same line, different class → kept separate.

## Tier 2 — same construct in same function (snippet-confirmed)

No merges.

One bucket had two candidates: `(src/main.rs, write_registry, result-discarded)` → RESDISC-002 (line 58, `let _ = fs::rename(...)`) and RESDISC-003 (line 53, `let _ = fs::create_dir_all(...)`). Lines differ by 5, same function, same bug class — but the snippets describe **two different discarded calls** (different call expressions), not the same source construct. Rule: different constructs → do not merge.

## Tier 3 — cross-class same-bug merges (LLM-confirmed)

| Primary | Merged IDs | Function | Merged classes | Rationale |
|---------|------------|----------|----------------|-----------|
| OOBIDX-002 | UNWRAP-001 | degree_score | unwrap-on-untrusted | Both describe the identical `graph.nodes[node_id].connects.len()` expression at `src/main.rs:601`. The defect is that `HashMap::Index` panics when `node.id` (passed as the key) does not match the actual map key — one worker labeled it `out-of-bounds-index`, the other `unwrap-on-untrusted` (the implicit `.expect` in `Index`). Same line, same construct, same root cause, same trigger (`graph.json` key/id mismatch). Classic labeling disagreement about one defect. |

Buckets examined but NOT merged:
- `(src/main.rs, route_push)`: ARITHOFL-001 (line 963, `node_counter += 1`) vs RESEXHAUST-001 (line 948, `read_to_string`) — 15-line gap, entirely different constructs and defects.
- `(src/main.rs, route_handoff)`: ARITHOFL-003 (line 1088) vs RESEXHAUST-002 (line 1069) — same analysis, 19-line gap.
- `(src/main.rs, degree_score)`: RESEXHAUST-003 (line 602, full O(N²) scan) is a separate defect from the OOBIDX-002/UNWRAP-001 merge (line 601, key-mismatch panic) — different constructs, different root causes.

## Tier 4 — Related (NOT merged — cross-reference only)

| Pattern | Finding IDs | Notes |
|---------|-------------|-------|
| Unchecked `node_counter += 1` on file-derived u64 across all push/handoff paths | ARITHOFL-001, ARITHOFL-002, ARITHOFL-003, ARITHOFL-004 | Same root cause repeated in 4 functions (route_push, cmd_push, route_handoff, cmd_handoff); shared fix: `checked_add(1)` + collision check |
| Missing `[lints]`/`unsafe_code = forbid` across both workspace packages | CARGOLINT-001, CARGOLINT-002 | Different packages (synapse CLI, synapse-app GUI); single workspace-level fix covers both |
| Missing `rust-version` declaration across both workspace packages | MSRV-001, MSRV-002 | Different packages; single workspace fix via `[workspace.package] rust-version` covers both |
| `to_string_lossy()` used for filesystem paths stored in registry across multiple functions | LOSSYSTR-001, LOSSYSTR-002, LOSSYSTR-003 | Same conversion pattern in scan_subprojects, cmd_init, cmd_push; shared fix: reject non-UTF-8 at registration time |
| Discarded `io::Result` on persisted-state writes across CLI and GUI | RESDISC-001, RESDISC-002, RESDISC-003, RESDISC-004, RESDISC-005, RESDISC-006, RESDISC-007 | 7 distinct sites; architectural pattern, not duplicates; individual severity varies (High to Low) |
| Byte-index string slices on node summary/id fields across GUI render/panel/home | STRSLICE-001, STRSLICE-002, STRSLICE-003, STRSLICE-004 | 4 distinct slice sites in render.rs, panel.rs (×2), home.rs; commit f86f9e2 fixed others but missed these |
| Unbounded HTTP body reads and O(N²) graph scan on single-threaded server | RESEXHAUST-001, RESEXHAUST-002, RESEXHAUST-003 | Related resource-exhaustion family (body size in route_push, route_handoff; algorithmic in degree_score); different constructs, all kept separate |

## Bug-class counts (primaries only, after dedup)

| Bug class | Count | Primary IDs |
|-----------|-------|-------------|
| arithmetic-overflow | 4 | ARITHOFL-001, ARITHOFL-002, ARITHOFL-003, ARITHOFL-004 |
| cargo-lint-config | 2 | CARGOLINT-001, CARGOLINT-002 |
| lossy-str-conversion | 3 | LOSSYSTR-001, LOSSYSTR-002, LOSSYSTR-003 |
| msrv-mismatch | 2 | MSRV-001, MSRV-002 |
| out-of-bounds-index | 2 | OOBIDX-001, OOBIDX-002 |
| result-discarded | 7 | RESDISC-001, RESDISC-002, RESDISC-003, RESDISC-004, RESDISC-005, RESDISC-006, RESDISC-007 |
| resource-exhaustion | 3 | RESEXHAUST-001, RESEXHAUST-002, RESEXHAUST-003 |
| str-slice-boundary | 4 | STRSLICE-001, STRSLICE-002, STRSLICE-003, STRSLICE-004 |
| toctou | 1 | TOCTOU-001 |
| **Total** | **28** | |
