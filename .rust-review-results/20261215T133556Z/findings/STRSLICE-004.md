---
id: STRSLICE-004
bug_class: str-slice-boundary
title: Hex color parse byte-slices h[0..2] after byte-length check; multibyte color panics home screen
location: app/src/home.rs:754
function: project_accent
confidence: Medium
worker: worker-3
fp_verdict: LIKELY_FP
fp_rationale: "Real bug but source is projects.json color field; CLI always sets color to None; no HTTP API endpoint writes the color field; trigger requires manual edit of projects.json or another same-user process; no remote attack path and no cross-user privilege boundary"
---

## Description
`project_accent` parses the optional `color` field of a registry `ProjectEntry`. It strips `#`, checks `h.len() == 6`, which counts *bytes*, and then slices `&h[0..2]`, `&h[2..4]` and `&h[4..6]`. A 6-byte string that contains a multi-byte character panics. For example, `"aéb12"` has `é` at bytes 1-2, so `&h[0..2]` ends mid-char. `"a€bc"` also panics. The `from_str_radix` error handling never runs because the slice panics first.

## Code
```rust
// app/src/home.rs:746-763
fn project_accent(proj: &ProjectEntry, is_active: bool, has_sg: bool) -> Color32 {
    ...
    if let Some(ref hex) = proj.color {
        let h = hex.trim_start_matches('#');
        if h.len() == 6 {                                   // byte length
            if let (Ok(r), Ok(g), Ok(b)) = (
                u8::from_str_radix(&h[0..2], 16),            // panics if byte 2 is mid-char
                u8::from_str_radix(&h[2..4], 16),
                u8::from_str_radix(&h[4..6], 16),
            ) {
```

## Data flow
- **Source:** the `color` field of `~/.synapse/projects.json` (`ProjectEntry.color`, `app/src/main.rs:74`), read by `load_registry()` on startup and on every registry mtime change (`main.rs:432-436`).
- **Sink:** `&h[0..2]` / `&h[2..4]` / `&h[4..6]` at `app/src/home.rs:754-756`.
- **Validation:** byte-length check only.

## Reachability trace
`SynapseApp::update` → `load_registry()` → home view → `paint_home` → `paint_card` → `project_accent` → panic. This runs for every project card on every frame.

## Impact
The GUI panics as soon as the home screen draws the card, and it keeps crashing on every launch while the registry entry is present, a persistent DoS. The CLI never writes `color` (`src/main.rs:81` sets `None`), so the trigger needs a tampered or hand-edited `projects.json`. Any process running as the user, including tools that edit the registry, can do this.

## Mitigations checked
- No `is_char_boundary` / `is_ascii` check. No `catch_unwind`.

## Recommendation
Add `h.is_ascii()` (or `h.bytes().all(|b| b.is_ascii_hexdigit())`) to the guard before slicing, or parse with `u32::from_str_radix(h, 16)` and extract bytes with shifts.
