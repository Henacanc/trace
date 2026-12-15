---
id: CARGOLINT-001
bug_class: cargo-lint-config
title: Unsafe-free `synapse` CLI crate does not forbid `unsafe_code` (no [lints] table)
location: Cargo.toml:5
function: (file-level)
confidence: High
worker: worker-11
fp_verdict: TRUE_POSITIVE
fp_rationale: "Real hardening gap: no [lints] table, no #![forbid(unsafe_code)], no CI clippy step; nothing enforces the current unsafe-free property of the CLI that handles network and file input"
severity: LOW
attack_vector: Local
exploitability: Theoretical
severity_rationale: "Defense-in-depth gap: missing lint enforcement allows silent introduction of unsafe into attacker-influenced code paths; no current unsafe blocks but no compile-time lock-in"
---

## Description
The `synapse` CLI package (`src/main.rs`, which parses `graph.json` and serves a `tiny_http` endpoint) contains **zero** `unsafe` blocks/fns/impls (`rg '\bunsafe\b' src` returns nothing). It is therefore a crate that is unsafe-free by design, yet nothing enforces that property: there is no `[lints]` table in the package or a `[workspace.lints]` table, no `#![forbid(unsafe_code)]` / `#![deny(unsafe_code)]` crate attribute in `src/main.rs`, no `clippy.toml`, no `.cargo/config.toml` RUSTFLAGS, and the release CI (`.github/workflows/release.yml`) runs only `cargo build --release` with no clippy/lint step. A future change could introduce `unsafe` into the code that handles attacker-influenced JSON and HTTP input without any compile-time signal.

## Code
```toml
# Cargo.toml
[workspace]
members = [".", "app"]
resolver = "2"

[package]
name = "synapse"
version = "0.1.0"
edition = "2021"
...
[profile.release]
opt-level = 3
strip = true
# no [lints] / [workspace.lints] section
```

Crate root `src/main.rs` has no `#![forbid(unsafe_code)]`; the only lint attributes in the workspace are two `#[allow(dead_code)]` in `app/src`.

## Data flow
N/A — file-level finding (no attacker-controlled data flow)

## Reachability trace
N/A — file-level finding (no attacker-controlled data flow)

## Impact
Hardening gap only: the memory-safety guarantee of the CLI (which handles `graph.json`, `projects.json`, and localhost HTTP requests) is not locked in. Introduction of `unsafe` would not be flagged by the build or CI.

## Mitigations checked
- `[lints]` / `[workspace.lints]`: absent.
- `#![forbid(unsafe_code)]` / `#![deny(...)]` crate attributes: absent (`rg '#!\['` empty).
- `clippy.toml`, `.cargo/config.toml` RUSTFLAGS: absent.
- CI: release workflow only; no `cargo clippy -D warnings` step.

## Recommendation
Add a workspace-wide lint table and inherit it:

```toml
[workspace.lints.rust]
unsafe_code = "forbid"
unused_must_use = "deny"

[workspace.lints.clippy]
unwrap_used = "warn"   # optional: surfaces panic-on-untrusted-input sites

[lints]
workspace = true
```

Alternatively add `#![forbid(unsafe_code)]` at the top of `src/main.rs`, and add a `cargo clippy --workspace -- -D warnings` CI step.
