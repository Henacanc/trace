---
id: MSRV-002
bug_class: msrv-mismatch
title: `synapse-app` GUI package declares no `rust-version` despite let-else usage
location: app/Cargo.toml:1
function: (file-level)
confidence: High
worker: worker-11
fp_verdict: TRUE_POSITIVE
fp_rationale: "Real hardening gap: app/Cargo.toml has no rust-version; uses let-else (Rust 1.65+) and egui/eframe 0.28 requiring a recent compiler; undeclared MSRV causes silent toolchain drift and dependency resolution issues"
severity: LOW
attack_vector: Local
exploitability: Theoretical
severity_rationale: "Build-reproducibility gap: missing MSRV on GUI crate with known language-feature minimum (1.65); no direct attacker impact but affects supply-chain hygiene and reproducibility"
---

## Description
`app/Cargo.toml` has no `rust-version` field (and does not inherit one; the workspace root declares none). The crate uses `let ... else` (stabilized in Rust 1.65), e.g. `app/src/render.rs:398` and `:444-448`, and depends on egui/eframe 0.28, which themselves require a fairly recent compiler. None of this is declared, so builds on older toolchains fail with opaque errors and dependency resolution is not MSRV-constrained. No `rust-toolchain.toml` pins a toolchain either.

## Code
```toml
# app/Cargo.toml
[package]
name = "synapse-app"
version = "0.1.0"
edition = "2021"
# no rust-version
```

```rust
// app/src/render.rs:398 — requires Rust >= 1.65 (let-else)
let Some(graph) = app.graph.as_ref() else {
```

## Data flow
N/A — file-level finding (no attacker-controlled data flow)

## Reachability trace
N/A — file-level finding (no attacker-controlled data flow)

## Impact
Build-reproducibility / supply-chain hygiene: the minimum supported compiler is undocumented and untested; no MSRV-aware dependency resolution.

## Mitigations checked
- `rust-toolchain.toml`: absent.
- Workspace `rust-version`: absent.
- CI: floating `stable` toolchain only.

## Recommendation
Declare `rust-version` (at least `1.65` for let-else; likely higher given egui/eframe 0.28 — verify with `cargo msrv find`), ideally via `rust-version.workspace = true`, and add a `cargo +<msrv> check` CI job.
