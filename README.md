# Synapse

A local, offline semantic knowledge graph for Claude CLI sessions.

Instead of reading a flat context file, Claude instances push and pull discrete knowledge
nodes to a shared `graph.json`. Multiple Claude instances share the same graph. Humans
can visualize it in a browser. Nothing leaves the machine.

## Install

```bash
cargo build --release
cp target/release/synapse /usr/local/bin/synapse
# or: make install
```

## Quick start

```bash
synapse init --project "my-project"
export SYNAPSE_CLAUDE_ID="backend"   # set to your ROLE, not a random name

synapse push --type plan --summary "Start the auth module" \
  --detail "Build JWT auth with refresh tokens, RS256 signing"

synapse serve   # opens http://localhost:8765/ui/ in your browser
```

## Commands

| Command | Description |
|---|---|
| `synapse init --project <name>` | Initialize graph.json |
| `synapse push` | Add a node (see flags below) |
| `synapse pull <node_id>` | Show full node detail + back-links |
| `synapse request --query "<keywords>"` | Fuzzy keyword search, top 5 |
| `synapse score --task "<description>"` | Ranked by keyword + recency + connectivity |
| `synapse context --task "<description>"` | Compact JSON context for session start |
| `synapse status` | Graph statistics |
| `synapse list` | All nodes, one-line summaries |
| `synapse handoff --from <id> --to <id>` | Mark a Claude-to-Claude handoff |
| `synapse export --format markdown` | Export full graph as markdown |
| `synapse serve [--port 8765]` | Start the visualizer |

### Push flags

```
--type        code | decision | research | error | discovery | plan | handoff
--summary     One-line description, max 15 words
--detail      Full text (use - to read from stdin for long content)
--connects    Node ID this node follows from (repeatable)
--by          Your role in the project: "backend", "frontend", "mcp", "reviewer", "devops"
              (or set $SYNAPSE_CLAUDE_ID — role names make the graph self-documenting)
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
# Instance A starts — set SYNAPSE_CLAUDE_ID to any meaningful name
synapse init --project "myapp"
export SYNAPSE_CLAUDE_ID=aria          # a persona, your name, a project role
synapse push --type plan --summary "implement auth" --detail "..."

# Instance B joins with its own identity
export SYNAPSE_CLAUDE_ID=zeus
synapse status                             # sees aria's work instantly
synapse context --task "continue auth"     # gets relevant nodes

# aria hits context limit
synapse push --type handoff --summary "Handoff: wire up refresh tokens" --detail "..."
synapse handoff --from aria --to zeus

# zeus picks up
synapse pull node_NNN      # the handoff node
synapse context --task "implement refresh tokens"
```

## Visualizer

Run `synapse serve` and open `http://localhost:8765/ui/`

- Click any node for full detail and back-links
- Filter by type, Claude instance, or status
- Nodes glow brighter when recently updated
- Pan and zoom the graph freely
- Auto-refreshes every 5 seconds

## Environment

```bash
SYNAPSE_CLAUDE_ID=aria   # your name, a persona, a project role — any string works
                         # omit --by on every push; defaults to "claude" if unset
```

## Stack

- Language: Rust (single binary, no runtime)
- Storage: `graph.json` — plain JSON, human-readable
- UI: `ui/index.html` — single file, D3.js from CDN, no build step
- No cloud, no database, no server, no network calls
