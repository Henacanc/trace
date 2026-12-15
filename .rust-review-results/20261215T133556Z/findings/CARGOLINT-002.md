---
id: CARGOLINT-002
bug_class: cargo-lint-config
title: Unsafe-free `synapse-app` GUI crate does not forbid `unsafe_code` (no [lints] table)
location: app/Cargo.toml:1
function: (file-level)
confidence: High
worker: worker-11
fp_verdict: TRUE_POSITIVE
fp_rationale: "Same hardening gap as CARGOLINT-001 for the GUI crate; no [lints] table, no crate-level forbid; GUI parses user-visible graph.json and projects.json with no unsafe enforcement"
severity: LOW
attack_vector: Local
exploitability: Theoretical
severity_rationale: "Defense-in-depth gap: missing lint enforcement on GUI crate that reads attacker-influenced JSON files; no current unsafe blocks but nothing prevents their introduction"
---

## Description
The `synapse-app` egui GUI package (`app/src/*.rs`, which reads `~/.synapse/projects.json` and per-project `graph.json` files that may be attacker-influenced if another local process can write `~/.synapse/`) contains **zero** `unsafe` code (`rg '\bunsafe\b' app/src` returns nothing). The crate is unsafe-free, but nothing enforces it: `app/Cargo.toml` has no `[lints]` table (and no `lints.workspace = true` — the root manifest has no `[workspace.lints]` either), `app/src/main.rs` has no `#![forbid(unsafe_code)]`, there is no `clippy.toml` or RUSTFLAGS config, and CI has no clippy step.

## Code
```toml
# app/Cargo.toml
[package]
name = "synapse-app"
version = "0.1.0"
edition = "2021"
...
[features]
tray = ["dep:tray-icon"]
# no [lints] section
```

The only lint attributes in the crate are `#[allow(dead_code)]` at `app/src/icons.rs:93` and `app/src/home.rs:1204`.

## Data flow
N/A — file-level finding (no attacker-controlled data flow)

## Reachability trace
N/A — file-level finding (no attacker-controlled data flow)

## Impact
Hardening gap only: the GUI's memory-safety guarantee while parsing/rendering untrusted-ish JSON graph files is not locked in; `unsafe` could be introduced silently.

## Mitigations checked
- `[lints]` in `app/Cargo.toml` / `[workspace.lints]` in root: absent.
- `#![forbid(unsafe_code)]` in `app/src/main.rs`: absent.
- `clippy.toml`, `.cargo/config.toml`: absent.
- CI: no lint step.

## Recommendation
Add to `app/Cargo.toml`:

```toml
[lints]
workspace = true
```

together with a root `[workspace.lints.rust] unsafe_code = "forbid"` (see CARGOLINT-001), or add `#![forbid(unsafe_code)]` to `app/src/main.rs`.
