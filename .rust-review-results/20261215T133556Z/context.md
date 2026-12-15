---
threat_model: BOTH
severity_filter: all
scope_subpath: "."
finding_scope_root: "."
context_roots: "."
has_unsafe: false
has_ffi: false
has_concurrency: false
has_async: false
has_packed_repr: false
has_fs_io: true
output_dir: /home/rene/Desktop/synapse/.rust-review-results/20261215T133556Z
cargo_manifest: workspace
cargo_manifest_path: ./Cargo.toml
---

## Purpose

Synapse is a local offline semantic knowledge graph CLI + GUI for Claude AI sessions. The CLI (`src/`) manages a JSON-based graph store; the egui GUI app (`app/src/`) visualises and navigates multi-project graphs with a force-directed layout.

## Scope

Full workspace (`finding_scope_root="."`). Findings outside this root are out of scope.  
- `src/` — `synapse` CLI binary (clap, serde_json, chrono, tiny_http)  
- `app/src/` — `synapse-app` GUI binary (egui 0.28, eframe 0.28, serde_json, chrono)  
- `mcp/` — Go MCP server (out of scope for rust-review)

## Entry points

- **CLI args** — parsed by `clap`; subcommands: `push`, `pull`, `list`, `request`, `score`, `status`, `context`, `handoff`, `init`
- **`~/.synapse/projects.json`** — registry file read/written by both CLI and GUI; parsed with `serde_json`
- **`.synapse/graph.json`** — per-project graph file; parsed with `serde_json`
- **`tiny_http`** — CLI exposes a local HTTP REST endpoint (port TBD); requests arrive from localhost (MCP server or user)
- **GUI file-watch** — GUI polls and re-reads `graph.json` on mtime change
- **GUI project detail panel** — renders node summaries, paths, timestamps from graph JSON

## Trust boundaries

- Files (`graph.json`, `projects.json`) are written by the CLI/MCP and read by the GUI; content is considered controlled but could be malformed or attacker-influenced if another process can write to `~/.synapse/`
- `tiny_http` server listens on localhost only; callers are the Go MCP server or the user
- No network egress from CLI or GUI

## Existing hardening

- No fuzzing harnesses found
- No MIRI runs found
- No `clippy::pedantic` found
- No `cargo-deny` / `cargo-audit` found
- No `#[deny(clippy::unwrap_used)]`
