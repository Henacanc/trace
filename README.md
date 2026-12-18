# Trace

A local, offline semantic knowledge graph for Claude CLI sessions.

Instead of reading a flat context file, Claude instances push and pull discrete knowledge
nodes to a shared `graph.json`. Multiple Claude instances share the same graph. Humans
can visualize it in a browser. Nothing leaves the machine.

## Install

```bash
cargo build --release
cp target/release/trace /usr/local/bin/trace
# or: make install
```

## Quick start

```bash
trace init --project "my-project"
export TRACE_CLAUDE_ID="backend"   # set to your ROLE, not a random name

trace push --type plan --summary "Start the auth module" \
  --detail "Build JWT auth with refresh tokens, RS256 signing"

trace-app     # the desktop app: see the graph live
```

## Commands

| Command | Description |
|---|---|
| `trace init --project <name>` | Initialize graph.json |
| `trace push` | Add a node (see flags below) |
| `trace pull <node_id>` | Show full node detail + back-links |
| `trace request --query "<keywords>"` | Fuzzy keyword search, top 5 |
| `trace score --task "<description>"` | Ranked by keyword + recency + connectivity |
| `trace context --task "<description>"` | Compact JSON context for session start |
| `trace status` | Graph statistics |
| `trace list` | All nodes, one-line summaries |
| `trace handoff --from <id> --to <id>` | Mark a Claude-to-Claude handoff |
| `trace export --format markdown` | Export full graph as markdown |
| `trace serve [--port 8765]` | Start the visualizer |
| `trace skill list` / `info <name>` | Browse the skills registry |
| `trace skill install <name>` / `remove <name>` | Add or remove a skill in this project (install is Pro) |

### Push flags

```
--type        code | decision | research | error | discovery | plan | handoff
--summary     One-line description, max 15 words
--detail      Full text (use - to read from stdin for long content)
--connects    Node ID this node follows from (repeatable)
--by          Your role in the project: "backend", "frontend", "mcp", "reviewer", "devops"
              (or set $TRACE_CLAUDE_ID — role names make the graph self-documenting)
--tags        Keywords (repeatable)
```

## Node types

| Type | Color | Meaning |
|---|---|---|
| `code` | Blue | Code was written, changed, or deleted |
| `decision` | Orange | A choice was made — why and what |
| `research` | Green | Information gathered or understood |
| `error` | Red | Something broke, failed, or was wrong |
| `discovery` | Yellow | Something unexpected was found |
| `plan` | Purple | Future work scoped or outlined |
| `handoff` | White | Context transferred between instances |

## Multi-Claude workflow

```bash
# Instance A starts — set TRACE_CLAUDE_ID to any meaningful name
trace init --project "myapp"
export TRACE_CLAUDE_ID=aria          # a persona, your name, a project role
trace push --type plan --summary "implement auth" --detail "..."

# Instance B joins with its own identity
export TRACE_CLAUDE_ID=zeus
trace status                             # sees aria's work instantly
trace context --task "continue auth"     # gets relevant nodes

# aria hits context limit
trace push --type handoff --summary "Handoff: wire up refresh tokens" --detail "..."
trace handoff --from aria --to zeus

# zeus picks up
trace pull node_NNN      # the handoff node
trace context --task "implement refresh tokens"
```

## Visualizer

Run `trace-app`, the desktop app (built with `cargo build --release -p trace-app`).

- Click any node for full detail and back-links
- Filter by type, Claude instance, or status
- Nodes glow brighter when recently updated
- Pan and zoom the graph freely
- Reloads when the graph file changes

## Skills

Skills are instructions for your agents from the [Trace skills registry](https://github.com/Henacanc/trace-skills):
`postgres`, `docker`, `git-workflow`. `trace skill install postgres` writes
`.trace/skills/postgres/` and adds `@.trace/skills/postgres/CLAUDE.md` to the project's
CLAUDE.md, inside a block that `trace skill remove` takes back out. New Claude Code
sessions in the project load it.

- Installing is part of Pro; listing, `info` and removing work on every plan.
- Only `.md` and `.txt` files are installed, nothing is run, and every file must match
  the sha256 and size in the registry's index before anything is written.
- `trace skill info <name>` prints exactly what a skill tells your agents. Read it
  before installing.
- `TRACE_SKILLS_REGISTRY` points at another registry (https, or http on this computer).

## Environment

```bash
TRACE_CLAUDE_ID=aria   # your name, a persona, a project role — any string works
                         # omit --by on every push; defaults to "claude" if unset
```

## Stack

- Language: Rust (single binary, no runtime)
- Storage: `graph.json` — plain JSON, human-readable
- UI: `trace-app`, a native egui desktop app
- No cloud, no database, no server, no network calls

## Cloned before v0.1.4?

The git history was rewritten on 2026-12-17 to strip compiled binaries, so every commit
up to and including v0.1.4 has a new hash. A clone made before then can't pull or push cleanly:
delete it and clone again.

```bash
git clone https://github.com/henacanc/trace.git
```
