---
stage: fp-judge
threat_model: BOTH
primaries_evaluated: 28
true_positives: 5
likely_tp: 9
likely_fp: 14
false_positives: 0
out_of_scope: 0
---

# FP-Judge Summary

## Verdict counts (primaries)

| Verdict | Count |
|---------|-------|
| TRUE_POSITIVE | 5 |
| LIKELY_TP | 9 |
| LIKELY_FP | 14 |
| FALSE_POSITIVE | 0 |
| OUT_OF_SCOPE | 0 |

## Per-primary verdicts

| ID | Bug class | Verdict | Severity | Rationale |
|----|-----------|---------|----------|-----------|
| ARITHOFL-001 | arithmetic-overflow | LIKELY_FP | — | Requires node_counter pre-seeded to u64::MAX - 1 in graph.json; ~1.8e19 HTTP pushes needed without local file tamper; implausible |
| ARITHOFL-002 | arithmetic-overflow | LIKELY_FP | — | Same analysis as ARITHOFL-001; CLI path, same-user, no privilege boundary |
| ARITHOFL-003 | arithmetic-overflow | LIKELY_FP | — | Same analysis as ARITHOFL-001; HTTP /api/handoff path cannot advance counter to MAX without prior file manipulation |
| ARITHOFL-004 | arithmetic-overflow | LIKELY_FP | — | Same analysis as ARITHOFL-001; CLI handoff path, same-user |
| CARGOLINT-001 | cargo-lint-config | TRUE_POSITIVE | LOW | Missing [lints] table; nothing enforces unsafe-free property of CLI handling network/file input |
| CARGOLINT-002 | cargo-lint-config | TRUE_POSITIVE | LOW | Missing [lints] table in GUI crate; same gap as CARGOLINT-001 |
| LOSSYSTR-001 | lossy-str-conversion | LIKELY_TP | LOW | Local actor with write access to shared scanned directory can create non-UTF-8 dirs causing registry collision or wrong graph opened |
| LOSSYSTR-002 | lossy-str-conversion | LIKELY_FP | — | Source is user's own CWD; same-user scenario, no privilege boundary |
| LOSSYSTR-003 | lossy-str-conversion | LIKELY_FP | — | Source is cwd-derived graph path; same-user; impact is minor last_active timestamp mismatch |
| MSRV-001 | msrv-mismatch | TRUE_POSITIVE | LOW | No rust-version declared; CI uses floating stable toolchain; undeclared MSRV allows silent compiler drift |
| MSRV-002 | msrv-mismatch | TRUE_POSITIVE | LOW | Same gap as MSRV-001 for GUI crate with known let-else minimum (Rust 1.65) |
| OOBIDX-001 | out-of-bounds-index | LIKELY_FP | — | Real GUI crash triggered by user deleting their own node; same-user, no privilege boundary; no remote trigger |
| OOBIDX-002 | out-of-bounds-index | LIKELY_TP | MEDIUM | HashMap::Index panics in release; find_graph_path ancestor walk means planted malformed graph.json crashes synapse serve |
| RESDISC-001 | result-discarded | LIKELY_FP | — | Real data-loss risk but no remote trigger; HTTP server does not call read_registry; same-user CLI/GUI race |
| RESDISC-002 | result-discarded | LIKELY_FP | — | Silently discarded fs::rename in CLI-only write_registry path; same-user, no privilege boundary |
| RESDISC-003 | result-discarded | LIKELY_FP | — | Discarded create_dir_all in CLI init path; same-user, low security relevance |
| RESDISC-004 | result-discarded | LIKELY_FP | — | Real bug (non-atomic GUI write can trigger RESDISC-001 wipe) but entirely same-user local chain |
| RESDISC-005 | result-discarded | LIKELY_FP | — | Silently discarded view.json write; local GUI, UI preferences only, no security impact |
| RESDISC-006 | result-discarded | TRUE_POSITIVE | LOW | Remotely reachable discarded respond() result; delivery failure causes unobserved client retry with duplicate nodes |
| RESDISC-007 | result-discarded | LIKELY_FP | — | Local GUI tray menu item append discard; no security boundary, UI reliability only |
| RESEXHAUST-001 | resource-exhaustion | LIKELY_TP | HIGH | Unbounded read_to_string on /api/push; CORS wildcard allows browser-originated OOM/slowloris from any web page |
| RESEXHAUST-002 | resource-exhaustion | LIKELY_TP | HIGH | Same as RESEXHAUST-001 for /api/handoff; meta.claudes also grows unboundedly |
| RESEXHAUST-003 | resource-exhaustion | LIKELY_TP | MEDIUM | O(N^2) degree_score scan; GET endpoints reachable via CORS; compound with RESEXHAUST-001 to grow graph first |
| STRSLICE-001 | str-slice-boundary | LIKELY_TP | HIGH | Byte slice &node.summary[..26] at render.rs:600; plantable via CORS POST with multibyte at byte 25-26; persistent GUI DoS |
| STRSLICE-002 | str-slice-boundary | LIKELY_TP | HIGH | Byte slice &node_id[..min(8)] at panel.rs:782; by field unvalidated (resolve_claude_id returns as-is); CORS-plantable agent root node crash |
| STRSLICE-003 | str-slice-boundary | LIKELY_TP | HIGH | Byte slice &id[..min(8)] at panel.rs:1071; two CORS POSTs plant agent name then connected node; crash on detail panel open |
| STRSLICE-004 | str-slice-boundary | LIKELY_FP | — | Real bug but projects.json color field has no remote write path; CLI sets color=None; requires manual edit |
| TOCTOU-001 | toctou | LIKELY_TP | MEDIUM | Symlink clobber via predictable graph.tmp in group-writable directory; victim overwrites arbitrary file with JSON content |

## Common FP patterns observed

- **Local-only arithmetic overflow requiring pre-seeded near-MAX counter** — ARITHOFL-001 through ARITHOFL-004: the increment is real but requires an adversarially crafted graph.json with node_counter at ~u64::MAX; pure remote attack needs 1.8e19 pushes; judged LIKELY_FP because cross-user ancestor-walk attack is contrived compared to OOBIDX-002 which uses the same vector but panics unconditionally in release without any special counter value
- **Same-user CLI/GUI result discards** — RESDISC-001 through RESDISC-005, RESDISC-007: seven distinct sites where I/O results are silently dropped; real reliability bugs but HTTP server does not invoke the registry/view-state paths, and all are same-user local operations with no privilege boundary crossing
- **Same-user GUI or local-trigger-only bugs** — LOSSYSTR-002/003 (CWD-derived paths), OOBIDX-001 (user deletes own node), STRSLICE-004 (projects.json color with no HTTP write path): real code bugs with no cross-user attack path and no REMOTE trigger

## Areas that need deeper analysis (human follow-up recommended)

- **RESDISC-001 + RESDISC-004 (registry wipe risk):** The read_registry-silently-returns-empty pattern combined with the GUI's non-atomic fs::write creates a realistic same-user race where a GUI crash mid-write causes the next CLI invocation to wipe the entire ~/.synapse/projects.json. While outside the attacker threat model (same-user), this is a significant data integrity risk in normal operation. Recommend: make read_registry propagate errors and make delete_from_registry use tmp+rename.
- **OOBIDX-001 (GUI crash on node delete):** Triggered by any user deleting a node in a graph with edges (normal operation). app.sim.nodes.retain() removes the node but rebuild_edges is never called; the next sim.step() panics with an index-out-of-bounds. Easy to trigger and merits an immediate fix (call rebuild_edges after retain, or add bounds-checked get() in step()).
- **ARITHOFL-001 through ARITHOFL-004 (node_counter unchecked):** While judged LIKELY_FP due to the near-MAX precondition, the fix is trivial (checked_add + contains_key guard) and eliminates both the debug panic and the release silent-wrap. Recommend fixing opportunistically alongside OOBIDX-002.
