---
stage: final-report
threat_model: BOTH
severity_filter: all
total_primaries: 28
reported_findings: 14
---

# Rust Security Review — Final Report

**Threat Model:** BOTH (Remote + Local Unprivileged)
**Severity Filter:** all
**Primaries (after dedup):** 28
**Reported:** 14 (after FP filtering; 14 LIKELY_FP excluded — see `fp-summary.md`)

## Severity distribution (reported)

| Severity | Count |
|----------|-------|
| CRITICAL | 0 |
| HIGH     | 5 |
| MEDIUM   | 3 |
| LOW      | 6 |

The remaining 14 primaries were LIKELY_FP (see `fp-summary.md` for per-finding rationales and human-review notes on RESDISC-001/004, OOBIDX-001, and ARITHOFL-001–004).

---

## HIGH (5)

### RESEXHAUST-001 — Unbounded HTTP body read in /api/push; OOM and slowloris on single-threaded server

- **Location:** `src/main.rs:948` (`route_push`)
- **Attack vector:** Both (Remote via CORS browser request; Local via direct HTTP POST)
- **Exploitability:** Reliable
- **FP verdict:** LIKELY_TP — `read_to_string` with no size cap confirmed in source; Access-Control-Allow-Origin: * confirmed at src/main.rs:919; browser-originated simple POST (text/plain, no preflight required) reaches this handler`
- **Severity rationale:** Remote OOM/slowloris DoS on single-threaded server; CORS wildcard makes localhost endpoint reachable from browser with no user interaction beyond visiting a malicious page; oversized nodes also persist to disk amplifying cost on every future load_graph

#### Description

`route_push` reads the entire HTTP request body into a `String` with `request.as_reader().read_to_string(&mut body)` and no size limit. The server's response header `Access-Control-Allow-Origin: *` (confirmed at `src/main.rs:919`) combined with the absence of a `Content-Type` check means any web page the user visits can send a cross-origin `POST http://127.0.0.1:7384/api/push` with `Content-Type: text/plain` (a CORS "simple request" requiring no preflight) and an arbitrarily large body. The `cmd_serve` loop is a plain `for mut request in server.incoming_requests()` with no thread pool and no `catch_unwind`, so a single large body either OOM-kills the process or blocks all other API clients while it reads (slowloris pattern).

Oversized `summary` and `detail` fields are also saved verbatim to `graph.json`, meaning every subsequent `load_graph` call (CLI, server, GUI 2-second poll) must re-read and re-parse the inflated file, amplifying the DoS persistently until the file is hand-edited.

#### Code

```rust
fn route_push(request: &mut tiny_http::Request, path: &Path) -> Result<String> {
    let mut body = String::new();
    request.as_reader().read_to_string(&mut body)?;   // no size cap
    let req: PushReq = serde_json::from_str(&body)?;
    ...
    graph.nodes.insert(id.clone(), Node { summary: req.summary, detail: req.detail, ... });
    save_graph(&graph, path)?;   // persists unbounded content
```

```
// src/main.rs:919
let cors: tiny_http::Header = "Access-Control-Allow-Origin: *".parse().unwrap();
```

#### Data flow

**Source:** HTTP POST body from any localhost client, or any web origin via CORS simple request (text/plain, no preflight) → **Sink:** `read_to_string` buffer → `save_graph` → `graph.json` on disk.

#### Impact

Memory exhaustion or OOM kill of the `synapse serve` process; a trickle connection blocks the serial request loop for all MCP server and agent clients. Oversized node data persists across restarts, making the DoS chronic. No mitigation is in place: no `Read::take` limit, no body-length check, no timeout, no worker thread.

#### Recommendation

```rust
let max_body: u64 = 1 << 20;  // 1 MiB
if request.body_length().map_or(false, |n| n > max_body as usize) {
    bail!("body too large");
}
request.as_reader().take(max_body).read_to_string(&mut body)?;
```

Additionally: cap `summary` (e.g. 300 chars), `detail` (e.g. 64 KiB), `tags` count, and `connects` count. Require `Content-Type: application/json`. Remove `Access-Control-Allow-Origin: *` or restrict to MCP server origin.

---

### RESEXHAUST-002 — Unbounded HTTP body read in /api/handoff; unbounded meta.claudes growth

- **Location:** `src/main.rs:1069` (`route_handoff`)
- **Attack vector:** Both
- **Exploitability:** Reliable
- **FP verdict:** LIKELY_TP — same pattern as RESEXHAUST-001; additionally meta.claudes list grows without bound and persists to graph.json
- **Severity rationale:** Remote OOM/slowloris DoS on single-threaded server; persisted meta.claudes growth degrades every later load_graph call and GUI layout work (each entry becomes a root node)

#### Description

`route_handoff` has the same unbounded `read_to_string` pattern as `route_push`. The `to` field is additionally pushed into `graph.meta.claudes` without a length or count cap. The GUI's `ensure_root_nodes` creates one `root_{name}` sim node for every entry in `meta.claudes`, so an attacker can grow both the `claudes` list and the number of sim nodes arbitrarily with repeated handoff requests, degrading the GUI's force-layout and rendering on every frame.

#### Code

```rust
let mut body = String::new();
request.as_reader().read_to_string(&mut body)?;   // no cap
let req: HandoffReq = serde_json::from_str(&body)?;
...
if !graph.meta.claudes.contains(&req.to) {
    graph.meta.claudes.push(req.to.clone());   // unbounded growth, persisted
}
```

#### Impact

Same OOM/slowloris as RESEXHAUST-001, plus persistent GUI degradation as the root-node count grows. The `contains` check is O(N) so the check itself slows down with list growth.

#### Recommendation

Apply the same `Read::take(max_body)` cap. Additionally limit `meta.claudes` to a reasonable maximum (e.g. 100 entries) and validate agent names (e.g. `[A-Za-z0-9_-]{1,64}`).

---

### STRSLICE-001 — Byte-slice `node.summary[..26]` panics on multibyte summary; persistent GUI DoS via CORS

- **Location:** `app/src/render.rs:600` (`paint_canvas`)
- **Attack vector:** Both
- **Exploitability:** Reliable
- **FP verdict:** LIKELY_TP — `&node.summary[..26]` byte slice confirmed; multibyte-safe commit f86f9e2 missed this site; resolve_claude_id/route_push accept arbitrary Unicode summary
- **Severity rationale:** Remotely plantable panic via CORS simple POST; payload persists in graph.json giving persistent GUI DoS every time the poisoned node is selected

#### Description

The selected-node label chip computes `&node.summary[..26]` after a byte-length guard (`node.summary.len() > 28`). This is a byte index into a UTF-8 string. If byte 26 falls inside a multi-byte character the slice panics with "byte index 26 is not a char boundary". Commit `f86f9e2` ("replace byte-boundary string slices with char-safe truncation") fixed the same pattern at `home.rs:580`, `home.rs:1131`, `panel.rs:285`, `panel.rs:498`, and `panel.rs:693`, but missed `render.rs:600`.

An attacker can plant the trigger data remotely. The API server responds with `Access-Control-Allow-Origin: *` and does not check `Content-Type`. A `POST http://127.0.0.1:7384/api/push` with `Content-Type: text/plain` body `{"type":"code","summary":"aaaaaaaaaaaaaaaaaaaaaaaaaaaéxxxx"}` (25 ASCII bytes followed by `é` = UTF-8 bytes 0xC3 0xA9) is a CORS simple request requiring no preflight and is sent by any web page the user visits. The `route_push` handler stores `summary` verbatim in `graph.json`. Once stored, the GUI panics on every subsequent launch when the user clicks the poisoned node.

#### Code

```rust
// app/src/render.rs:594-603
let summary_short = if node.summary.len() > 28 {
    format!("{}…", &node.summary[..26])   // byte index — panics on multibyte char at boundary
} else {
    node.summary.clone()
};
```

```rust
// src/main.rs:918-919 (confirmed)
let cors: tiny_http::Header = "Access-Control-Allow-Origin: *".parse().unwrap();
```

#### Data flow

Web page → `POST http://127.0.0.1:7384/api/push` (text/plain CORS simple request) → `route_push` stores `summary` in `graph.json` → GUI mtime poll reloads graph → user selects the node → `paint_canvas` → `&node.summary[..26]` panics.

#### Impact

The GUI process panics and terminates. Because the data persists in `graph.json`, the panic recurs on every restart when the user clicks the same node. The attacker requires the user to visit a malicious page while `synapse serve` is running (a realistic scenario given the CLAUDE.md protocol tells agents to run `synapse serve` at the start of every session).

#### Recommendation

```rust
let summary_short = if node.summary.chars().count() > 28 {
    format!("{}…", node.summary.chars().take(26).collect::<String>())
} else {
    node.summary.clone()
};
```

The same `chars().take(n).collect::<String>()` pattern is already used at `panel.rs:693`. Also cap `summary` length at the API boundary and remove the wildcard CORS header.

---

### STRSLICE-002 — Byte-slice `node_id[..min(8)]` in detail panel panics on multibyte agent root node IDs

- **Location:** `app/src/panel.rs:782` (`detail_panel`)
- **Attack vector:** Both
- **Exploitability:** Reliable
- **FP verdict:** LIKELY_TP — `resolve_claude_id` confirmed to return `by` field verbatim with zero validation; CORS-accessible POST plants multibyte agent name creating root_ab€ node ID where byte 8 is mid-char
- **Severity rationale:** Remotely plantable panic via CORS simple POST with multibyte by field; agent root node appears on canvas and clicking it persistently crashes the GUI

#### Description

The detail panel header shortens the selected node's ID with `&node_id[..node_id.len().min(8)]`, a byte slice. Node IDs created by the GUI's `ensure_root_nodes` have the form `root_{agent}` where `agent` comes from `graph.meta.claudes`. Those names originate in the `by` field of `POST /api/push` and the `to` field of `POST /api/handoff`. The `resolve_claude_id` function (confirmed at `src/main.rs:392-397`) returns the `by` parameter as-is with no character filtering. With `by = "ab€"`, the root node ID is `root_ab€`: bytes 0–4 are `root_`, 5 is `a`, 6 is `b`, 7–9 are `€` (3 bytes), so byte 8 falls mid-char. Clicking the agent's root node on the canvas selects it and opens `detail_panel`, which panics at line 782.

#### Code

```rust
// src/main.rs:392-396 (resolve_claude_id — no validation)
fn resolve_claude_id(by: Option<String>) -> Result<String> {
    if let Some(id) = by {
        return Ok(id);  // returned as-is
    }
    Ok(std::env::var("SYNAPSE_CLAUDE_ID").unwrap_or_else(|_| "claude".to_string()))
}

// app/src/panel.rs:782
ui.label(RichText::new(&node_id[..node_id.len().min(8)])  // byte index 8 may split a char
    .monospace().size(9.5).color(Color32::from_white_alpha(55)));
```

#### Data flow

Web page → `POST /api/push` with `by="ab€"` (CORS simple request) → `route_push` stores `"ab€"` in `meta.claudes` → `ensure_root_nodes` creates node with id `root_ab€` → user clicks root node on canvas → `detail_panel` → `&node_id[..8]` panics.

#### Impact

Persistent GUI DoS: the bad agent name stays in `graph.json`, so the GUI crashes again after every restart when the user clicks the agent root node. Agent root nodes are drawn on the canvas for every entry in `meta.claudes` and are likely to be clicked during normal graph exploration.

#### Recommendation

```rust
// panel.rs:782 — replace byte slice with char-safe version
let short_id: String = node_id.chars().take(8).collect();
ui.label(RichText::new(&short_id).monospace()...);
```

Also validate `by` / agent names at the API boundary: reject values containing non-ASCII characters or exceeding a reasonable length before storing in `meta.claudes`.

---

### STRSLICE-003 — Byte-slice `id[..min(8)]` in `link_row_clickable` panics on multibyte connected-node IDs

- **Location:** `app/src/panel.rs:1071` (`link_row_clickable`)
- **Attack vector:** Both
- **Exploitability:** Reliable
- **FP verdict:** LIKELY_TP — same CORS-plantable vector as STRSLICE-002; two POSTs create agent root node and a node connected to it; opening either's detail panel triggers panic in link_row_clickable
- **Severity rationale:** Remotely plantable via two CORS simple POSTs; GUI crashes when detail panel is opened on any node linked to/from the multibyte-id root node; persistent across restarts

#### Description

`link_row_clickable` renders every entry in the "CONNECTS TO" and "REFERENCED BY" sections of the detail panel. It slices the id with `&id[..id.len().min(8)]`, a byte slice. The `id` values come from `node.connects` and `back_links`, which can include `root_{agent}` IDs created from free-form agent names.

Using the same CORS push as STRSLICE-002 to plant `by="ab€"` and then pushing a second node with `connects:["root_ab€"]`, two trigger paths open: (1) opening the second node's detail panel renders the out-link `root_ab€` via `link_row_clickable`, and (2) opening the agent root node's panel renders the in-link. Both panic at line 1071. The fix in commit `f86f9e2` left this site unchanged while fixing `panel.rs:693` and others.

#### Code

```rust
// app/src/panel.rs:1070-1072
fn link_row_clickable(ui: &mut Ui, id: &str, graph: &graph::Graph) -> Option<String> {
    let short_id = &id[..id.len().min(8)];   // panics if byte 8 is mid-char
```

#### Impact

Same persistent GUI DoS as STRSLICE-002 with an additional trigger path (any node connected to the poisoned root). The two-step CORS attack requires only two HTTP requests.

#### Recommendation

```rust
let short_id: String = id.chars().take(8).collect();
```

The same pattern already exists at `panel.rs:693`. Address the root cause by validating agent names at the API layer (see STRSLICE-002 recommendation).

---

## MEDIUM (3)

### OOBIDX-002 — HashMap `Index` panic when `graph.json` key/id disagree; kills `synapse serve` (+ merged UNWRAP-001)

- **Location:** `src/main.rs:601` (`degree_score`)
- **Attack vector:** Local
- **Exploitability:** Difficult
- **Also affects:** UNWRAP-001 (merged; both describe the same `graph.nodes[node_id]` defect)
- **FP verdict:** LIKELY_TP — `graph.nodes[node_id]` confirmed at line 601; find_graph_path ancestor walk means planted graph.json with key/id mismatch crashes the server in both debug and release
- **Severity rationale:** Local cross-user DoS via planted graph.json in ancestor/shared directory; HashMap::Index panics in both debug and release builds, killing the single-threaded serve process persistently

**Description:** `degree_score` looks up `graph.nodes[node_id]` using `node.id` (the field inside the value), not the HashMap key. `HashMap::Index` calls `.expect("key not found")` and panics when the key is absent. `load_graph` never validates that `nodes[k].id == k`. A `graph.json` with any node where the JSON object key differs from the inner `id` field (e.g. hand-edited, written by a tool, or planted by another user) triggers the panic on the first `/api/context`, `/api/search`, `synapse score`, or `synapse context` invocation. Because `find_graph_path` walks up ancestor directories accepting any `graph.json` or `.synapse/graph.json` it finds, a user with write access to a shared parent directory can plant a malformed file that another user's synapse picks up. The single-threaded server has no `catch_unwind`, so the panic kills the process and the DoS is persistent until the file is fixed.

**Recommendation:** Use `graph.nodes.get(node_id).map_or(0, |n| n.connects.len())`. Better: pass `node.connects.len()` directly in `score_for_task` to avoid the second lookup entirely. Optionally validate key/id consistency in `load_graph` and log mismatches.

---

### RESEXHAUST-003 — O(N²) `degree_score` scan on every `/api/context` and `/api/search` request

- **Location:** `src/main.rs:602` (`degree_score`)
- **Attack vector:** Both
- **Exploitability:** Difficult
- **FP verdict:** LIKELY_TP — full-graph scan per node confirmed in degree_score; GET endpoints reachable via CORS from browser; compound with RESEXHAUST-001 to grow graph
- **Severity rationale:** Remote CPU-exhaustion DoS on single-threaded server; requires attacker-grown graph (compound with RESEXHAUST-001); difficult because impact scales with graph size

**Description:** `score_for_task` calls `degree_score` once per node. `degree_score` does a full scan of all nodes and their `connects` lists (O(N) per call), making the total cost O(N × (N + E)) per request. Each `/api/context` and `/api/search` request rebuilds the full ranking from scratch. These are GET requests and qualify as CORS simple requests (no preflight), so a browser page can trigger them freely. Combined with RESEXHAUST-001's unbounded node creation, an attacker can first grow N arbitrarily and then issue repeated GET requests to hold the CPU. The `.min(10)` cap on the score value does not reduce the scan work. The CLI `synapse context` and `synapse score` commands, which CLAUDE.md instructs agents to run at session start, are also affected.

**Recommendation:** Precompute in-degree once per request with a single pass: `let in_degree: HashMap<&str, usize> = graph.nodes.values().flat_map(|n| n.connects.iter().map(|c| c.as_str())).fold(HashMap::new(), |mut m, c| { *m.entry(c).or_default() += 1; m });`. Add a node-count cap in `route_push` and rate-limit or add request timeouts to the serve loop.

---

### TOCTOU-001 — Predictable `graph.tmp` written without O_EXCL or O_NOFOLLOW; symlink clobber and concurrent-write race

- **Location:** `src/main.rs:380` (`save_graph`)
- **Attack vector:** Local
- **Exploitability:** Difficult
- **FP verdict:** LIKELY_TP — fs::write follows symlinks confirmed; exists() check advisory and ignored in code; find_graph_path ancestor walk means graph directory can be in a group-writable shared location
- **Severity rationale:** Confused-deputy file corruption: attacker plants symlink, victim's synapse save overwrites arbitrary writable file with JSON content; requires write access to graph directory; additionally, concurrent saves race on the same temp file risking corrupted graph.json

**Description:** `save_graph` derives a fixed temp path `graph.tmp` in the graph directory, checks whether it exists (advisory only — the result is not used to abort the write), then calls `fs::write(&tmp, content)` which opens with `O_CREAT|O_TRUNC` and follows symlinks. If another local principal with write access to the graph directory pre-plants `graph.tmp` as a symlink to any file the victim user can write (e.g. `~/.bashrc`, `~/.ssh/config`), the victim's synapse silently overwrites that file with serialized graph JSON on the next save. `find_graph_path` accepts a `graph.json` in any ancestor directory, so the vulnerable directory can be a team-shared or world-writable ancestor rather than the user's private `~/.synapse/`. Additionally, two concurrent saves (e.g. `synapse push` from multiple agents alongside `synapse serve` handling `/api/push`) race on the same `graph.tmp` and can produce a corrupted or truncated `graph.json`, causing a persistent parse-error DoS.

**Recommendation:** Create the temp file atomically with a unique name: use `tempfile::NamedTempFile::new_in(dir)` followed by `persist(path)`, or `OpenOptions::new().write(true).create_new(true).open(tmp_with_random_suffix)`. Add an advisory lock (`fd-lock`) held across the load→modify→save sequence to serialize concurrent writers. Consider restricting `find_graph_path` ancestor walk to directories owned by the current user.

---

## LOW (6)

### CARGOLINT-001 — `synapse` CLI crate missing `[lints]` table; `unsafe_code` not forbidden (`Cargo.toml:5`)

- **Location:** `Cargo.toml:5`
- **Attack vector:** Local
- **Exploitability:** Theoretical
- **FP verdict:** TRUE_POSITIVE — no `[lints]` table, no `#![forbid(unsafe_code)]`, no CI clippy step confirmed
- **Severity rationale:** Defense-in-depth gap: missing lint enforcement allows silent introduction of unsafe into CLI that handles network and file input

No `[workspace.lints]` table and no `[lints]` section exist in either `Cargo.toml` or `app/Cargo.toml`. The `synapse` CLI binary currently contains zero `unsafe` blocks, but nothing enforces this property at compile time. A future change introducing `unsafe` into code that processes attacker-influenced `graph.json` or HTTP input would not be flagged by the build or CI (the release workflow runs only `cargo build --release`). **Fix:** Add `[workspace.lints.rust] unsafe_code = "forbid"` to the root `Cargo.toml` and `[lints] workspace = true` to both package manifests; add a `cargo clippy --workspace -- -D warnings` CI step.

---

### CARGOLINT-002 — `synapse-app` GUI crate missing `[lints]` table (`app/Cargo.toml:1`)

- **Location:** `app/Cargo.toml:1`
- **Attack vector:** Local
- **Exploitability:** Theoretical
- **FP verdict:** TRUE_POSITIVE — same gap as CARGOLINT-001 for the GUI crate
- **Severity rationale:** Defense-in-depth gap: GUI crate reads attacker-influenced JSON files with no compile-time unsafe enforcement

Same pattern as CARGOLINT-001. **Fix:** Add `[lints] workspace = true` to `app/Cargo.toml` together with the workspace-level `unsafe_code = "forbid"` from CARGOLINT-001.

---

### LOSSYSTR-001 — `scan_subprojects` stores `read_dir` paths via `to_string_lossy`; non-UTF-8 dirs cause registry collision or wrong graph opened (`src/main.rs:100`)

- **Location:** `src/main.rs:100` (`scan_subprojects`)
- **Attack vector:** Local
- **Exploitability:** Difficult
- **FP verdict:** LIKELY_TP — to_string_lossy confirmed; local actor with write access to shared scanned directory can create non-UTF-8 dirs causing registry-key collision or wrong graph opened
- **Severity rationale:** Limited integrity impact: incorrect project shown in GUI or project deregistered; requires attacker access to shared scanned directory and ability to create non-UTF-8 filenames (possible on Linux)

`scan_subprojects` converts each discovered subdirectory path to `String` via `to_string_lossy()`, replacing non-UTF-8 bytes with U+FFFD. Two distinct non-UTF-8 sibling directories (e.g. `a\xff` and `a\xfe`) both become `a\u{FFFD}`, colliding the dedup key. The lossy `graph` path stored in the registry then points to a file that does not exist, or to a different project if a directory with the literal replacement character exists. A local actor with write access to a shared parent directory can exploit this. **Fix:** Use `entry.path().to_str().ok_or_else(|| ...)` and skip or reject entries whose path is not valid UTF-8.

---

### MSRV-001 — `synapse` CLI package declares no `rust-version` / MSRV (`Cargo.toml:5`)

- **Location:** `Cargo.toml:5`
- **Attack vector:** Local
- **Exploitability:** Theoretical
- **FP verdict:** TRUE_POSITIVE — no `rust-version` in package or workspace, CI uses floating `dtolnay/rust-toolchain@stable`
- **Severity rationale:** Build-reproducibility gap: missing MSRV allows silent compiler drift affecting which security fixes are included in shipped binary

The root `[package]` has no `rust-version` field and there is no `[workspace.package] rust-version` or `rust-toolchain.toml`. CI uses a floating `stable` toolchain. This means the minimum supported compiler is undeclared and untested; builds on older toolchains fail with opaque errors, and dependency resolution is not MSRV-constrained. **Fix:** Determine the real MSRV (`cargo msrv find`), add `rust-version = "1.xx"` to `[workspace.package]`, and add a `cargo +<msrv> check --workspace --locked` CI job.

---

### MSRV-002 — `synapse-app` GUI package declares no `rust-version` despite `let-else` usage (`app/Cargo.toml:1`)

- **Location:** `app/Cargo.toml:1`
- **Attack vector:** Local
- **Exploitability:** Theoretical
- **FP verdict:** TRUE_POSITIVE — `let ... else` confirmed at render.rs:398 (requires Rust 1.65+); egui/eframe 0.28 also requires a recent compiler; no `rust-version` declared
- **Severity rationale:** Build-reproducibility gap: known language-feature minimum (Rust 1.65 for let-else) undeclared; silent toolchain drift and dependency resolution issues

`app/Cargo.toml` has no `rust-version` and does not inherit one. The crate uses `let ... else` (stabilized Rust 1.65) and depends on egui/eframe 0.28 which requires a modern compiler. **Fix:** Add `rust-version.workspace = true` to `app/Cargo.toml` together with the workspace MSRV declaration from MSRV-001.

---

### RESDISC-006 — HTTP server discards `request.respond()` `io::Result`; delivery failures unobserved (`src/main.rs:1223`)

- **Location:** `src/main.rs:1223` (`cmd_serve`)
- **Attack vector:** Remote
- **Exploitability:** Theoretical
- **FP verdict:** TRUE_POSITIVE — remotely reachable discarded result; respond() failure after a mutating write means client never receives new node ID and may retry creating duplicate nodes
- **Severity rationale:** Remote but negligible impact: response delivery failure causes unobserved client retry with duplicate node creation; no memory safety or privilege impact

Every HTTP response is sent with `let _ = request.respond(...)`, discarding the `io::Result`. For mutating endpoints (`/api/push`, `/api/handoff`) the graph has already been saved. If the response write fails, the MCP server receives no acknowledgement, the node ID is never returned to the caller, and the client may retry, creating a duplicate node with a new ID. No log entry records the failure. **Fix:** `if let Err(e) = request.respond(...) { eprintln!("respond failed: {e}"); }` — matching the error-handling style already used for Icon/TrayIcon failures in the GUI.

---

## Scope notes

- The Go MCP server (`mcp/`) is out of scope for this Rust review; the CORS wildcard finding (RESEXHAUST-001/002, STRSLICE-001/002/003) affects the trust relationship between the HTTP server and browser-originated requests that the MCP server did not intend to allow.
- `graph.json` and `projects.json` are considered controlled but potentially attacker-influenced (documented in context.md). OOBIDX-002 and TOCTOU-001 demonstrate that this trust boundary is not enforced at the code level.
- The ancestor-walk in `find_graph_path` (legacy `graph.json` support) expands the attack surface for OOBIDX-002 and TOCTOU-001 beyond the user's own `~/.synapse/` directory.
- 14 findings were LIKELY_FP under the BOTH threat model, primarily because they are same-user local bugs with no privilege boundary crossing. Several (RESDISC-001/004, OOBIDX-001, ARITHOFL-001–004) are real bugs that merit fixing outside the security threat model — see `fp-summary.md` for per-finding notes.

## Artifacts

- `findings/*.md` — individual finding files (frontmatter carries `fp_verdict`, `severity`, `merged_into`, `also_known_as`)
- `fp-summary.md` — FP-judge summary with verdict counts and human-review notes
- `dedup-summary.md` — dedup summary (1 Tier-3 merge: UNWRAP-001 → OOBIDX-002)
- `REPORT.sarif` — SARIF 2.1.0 machine-readable export of the same findings
