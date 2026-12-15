---
id: MSRV-001
bug_class: msrv-mismatch
title: `synapse` CLI package declares no `rust-version` (MSRV)
location: Cargo.toml:5
function: (file-level)
confidence: High
worker: worker-11
fp_verdict: TRUE_POSITIVE
fp_rationale: "Real hardening gap: no rust-version declared, CI uses floating stable toolchain; undeclared MSRV allows silent compiler drift affecting which security fixes are included in shipped binary"
severity: LOW
attack_vector: Local
exploitability: Theoretical
severity_rationale: "Build-reproducibility gap: missing MSRV declaration allows silent toolchain drift in CI; no direct attacker-reachable impact but affects supply-chain hygiene"
---

## Description
The root `[package]` (`synapse`) has no `rust-version` field, there is no `[workspace.package] rust-version`, and no `rust-toolchain.toml`. The release CI builds with `dtolnay/rust-toolchain@stable` (floating). The minimum compiler the code actually needs is therefore undocumented and untested; users building with an older toolchain get confusing errors instead of Cargo's clear MSRV diagnostic, and the MSRV-aware resolver (resolver v3 / `package.rust-version`) cannot pick dependency versions compatible with a supported compiler.

## Code
```toml
[package]
name = "synapse"
version = "0.1.0"
edition = "2021"
# no rust-version
```

## Data flow
N/A — file-level finding (no attacker-controlled data flow)

## Reachability trace
N/A — file-level finding (no attacker-controlled data flow)

## Impact
Build-reproducibility / supply-chain hygiene: unpinned toolchain and dependency resolution not constrained by a declared MSRV; silent drift in which compiler (and therefore which security fixes) a shipped binary was built with.

## Mitigations checked
- `rust-toolchain.toml` / `rust-toolchain`: absent.
- `[workspace.package] rust-version`: absent.
- CI: `dtolnay/rust-toolchain@stable`, no `cargo +<msrv> check` job.

## Recommendation
Determine the real MSRV (e.g. `cargo msrv find`) and declare it, preferably workspace-wide:

```toml
[workspace.package]
rust-version = "1.xx"

[package]
rust-version.workspace = true
```

Add a CI job running `cargo +<msrv> check --workspace --locked`.
