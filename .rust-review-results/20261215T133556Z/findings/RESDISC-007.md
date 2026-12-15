---
id: RESDISC-007
bug_class: result-discarded
title: Tray menu append() results discarded; Quit/Open items can silently be missing
location: app/src/main.rs:804
function: build_tray
confidence: Low
worker: worker-7
fp_verdict: LIKELY_FP
fp_rationale: "Local GUI startup path; discarded tray menu item append result means Quit/Open items may silently be missing; no security boundary, no attacker-reachable trigger; pure UI reliability issue"
---

## Description
The tray setup discards the `Result` of `menu.append(&open_item)` (line 804) and `menu.append(&quit_item)` (line 805). If either fails, the tray icon is still built and returned as `Some`, with its "Open Window" or "Quit" item missing, and nothing is logged. Errors elsewhere in the same function (`Icon::from_rgba`, `TrayIconBuilder::build`) are logged with `eprintln!`, so this discard is inconsistent with the surrounding code.

## Code
```rust
    let menu = Menu::new();
    let _ = menu.append(&open_item);
    let _ = menu.append(&quit_item);
```

## Data flow
- **Source:** GUI startup
- **Sink:** `tray_icon::menu::Menu::append` → `Result<(), menu::Error>` discarded
- **Validation:** none

## Reachability trace
`main → SynapseApp::new → tray setup → menu.append`

## Impact
Low: tray controls are silently missing, and the user may be unable to quit or reopen from the tray.

## Mitigations checked
- No comment accepting the discard.

## Recommendation
Handle the error the same way as the neighbouring calls: log it and return `(None, None, None)`.
