# Synapse Protocol

**YOU MUST run synapse push after every action. This is not optional.**

You are in a Synapse-enabled session. The `synapse` binary is in your PATH.
`graph.json` lives in the project root. Never read it directly — use the commands below.

## Session start

```
synapse status
synapse context --task "<what you're about to do>"
```

## Before starting any task

```
synapse context --task "<specific task description>"
```

Read the returned `hot` and `warm` nodes to understand relevant prior work before writing a line.

## After EVERY action that changes anything

After every tool use that writes a file, runs a command, makes an edit, or reaches a decision — push immediately. No asking, no waiting.

```
synapse push \
  --type <type> \
  --summary "<max 15 words>" \
  --detail "<full explanation>" \
  --connects <related_node_id> \
  --by <your-name>
```

**Node types:**
- `code` — A code change, file edit, or implementation step
- `decision` — An architectural or design decision made
- `research` — Something investigated or discovered about the codebase/system
- `error` — A bug, failure, or unexpected behavior encountered
- `discovery` — A non-error finding worth remembering (surprising behavior, hidden constraint)
- `plan` — A plan, spec, or roadmap for upcoming work
- `handoff` — A context-limit handoff to the next agent
- `safeguard` — A refusal, safety boundary, or policy limit encountered — always visible
- `plan_change` — A revision or pivot to an existing plan
- `context_limit` — Approaching or hitting context window limits (auto-pushed by MCP at 80%)
- `model_switch` — A model or provider change mid-session
- `human` — A human intervention, correction, or decision
- `benchmark` — A performance measurement or comparison result

Use `--detail -` to pipe long detail text from stdin.

## Finding specific information

```
synapse request --query "<keywords>"    # top 5 fuzzy matches
synapse score   --task  "<description>" # ranked by keyword + recency + connectivity
synapse pull <node_id>                  # full detail for one node
synapse list                            # all nodes, sorted by ID
```

## Rules

1. Summaries must be **under 15 words** — synapse warns if exceeded
2. Use `--detail` for full context; summaries are for navigation only
3. **Never read graph.json directly** — always use synapse commands
4. At context/token limit: push a handoff node, then stop
5. When picking up a handoff: `synapse list` → `synapse pull <handoff_id>` → `synapse context`
6. Set `SYNAPSE_CLAUDE_ID` to your **role** in the project — not a random name. This makes the graph self-documenting: anyone reading it instantly knows who did what.
   ```
   SYNAPSE_CLAUDE_ID="backend"   # Rust CLI, graph schema, REST API
   SYNAPSE_CLAUDE_ID="frontend"  # egui app, home screen, render, sim
   SYNAPSE_CLAUDE_ID="mcp"       # Go MCP server, stdio transport
   SYNAPSE_CLAUDE_ID="reviewer"  # code review, audit
   SYNAPSE_CLAUDE_ID="devops"    # CI, releases, infrastructure
   ```
   `--by` can be omitted once `SYNAPSE_CLAUDE_ID` is set in environment.
7. Prefer `synapse context` over `synapse request` at session start — it's token-efficient

## Handoff protocol (at context limit)

```bash
# Step 1 — push a summary of where things stand
synapse push \
  --type handoff \
  --summary "Handoff: <what comes next in ≤15 words>" \
  --detail "State: <current state>
Next: <concrete next steps>
Blockers: <anything blocking progress>" \
  --by <your-name>

# Step 2 — mark the transfer
synapse handoff --from <your-name> --to <next-name>
```

## Picking up a handoff

```bash
synapse status
synapse list
synapse pull <handoff_node_id>
synapse context --task "<continuation description>"
```

**Did you just do something? Push a node. Right now. Every time.**
