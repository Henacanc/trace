# Coverage gate — worker-7 (cluster error-handling-1)

| Pass prefix | Bug class            | Outcome |
|-------------|----------------------|---------|
| RESDISC     | result-discarded     | filed: RESDISC-001, RESDISC-002, RESDISC-003, RESDISC-004, RESDISC-005, RESDISC-006, RESDISC-007 |
| DROPPANIC   | drop-panic           | cleared (no `impl ... Drop for` anywhere in workspace; rg seed returned empty) |
| LOSSYFROM   | lossy-from-into      | cleared (no From/Into impls; all narrowing `as` casts are display-only float→u8 colour/alpha (saturating), plus widening usize→u64 and palette `idx as i32`) |
| LOSSYSTR    | lossy-str-conversion | filed: LOSSYSTR-001, LOSSYSTR-002, LOSSYSTR-003 |

Notes:
- RESDISC: all 10 `let _ =` sites inspected. `app/src/panel.rs:23` (returns `bool`) and `app/src/panel.rs:587` (`let _ = graph;` unused-var suppression) are not Result/must_use, so not filed. `app/src/main.rs:44` (`create_dir_all`) is covered inside RESDISC-005 (same function). `app/src/main.rs:805` is covered inside RESDISC-007. I did not run `cargo check` for statement-position `unused_must_use` warnings. The bare-statement form was only covered by inspecting `rg` results.
- LOSSYSTR: `app/src/main.rs:274` / `:370` and `app/src/panel.rs:247` use lossy path strings only as a GUI lookup key, a view-state hash key, or a dead comparison, so they are display/cosmetic and not filed.
