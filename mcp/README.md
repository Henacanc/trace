# synapse-mcp

A Go MCP server that gives Claude native tool access to a [Synapse](https://github.com/Henacanc/synapse) knowledge graph over stdio.

## What it does

- Exposes 6 MCP tools so Claude can read/write the graph without shell calls
- On session start (`initialize`), automatically calls `synapse status` and `synapse context` and injects the output as a system-level `instructions` string — Claude sees the graph state before the first message

## Tools

| Tool | Description |
|---|---|
| `synapse_context` | Hot + warm nodes for a task |
| `synapse_push` | Add a knowledge node |
| `synapse_pull` | Fetch full detail of one node |
| `synapse_request` | Fuzzy keyword search |
| `synapse_status` | Graph statistics |
| `synapse_handoff` | Mark a Claude-to-Claude handoff |

## Build & install

```bash
cd mcp
make build        # produces ./synapse-mcp
make install      # copies to /usr/local/bin/synapse-mcp
```

Requires Go 1.21+. No external dependencies.

## Configuration

### Claude Desktop (`claude_desktop_config.json`)

```json
{
  "mcpServers": {
    "synapse": {
      "command": "/usr/local/bin/synapse-mcp",
      "env": {
        "SYNAPSE_BIN": "/usr/local/bin/synapse",
        "SYNAPSE_GRAPH": "/absolute/path/to/your/project/graph.json",
        "SYNAPSE_CLAUDE_ID": "aria"
      }
    }
  }
}
```

### Claude Code (`.claude/mcp.json` or `claude mcp add`)

```bash
claude mcp add synapse -- /usr/local/bin/synapse-mcp
```

Then set env vars in your shell profile or in `.claude/settings.json`:

```json
{
  "env": {
    "SYNAPSE_BIN": "/usr/local/bin/synapse",
    "SYNAPSE_GRAPH": "./graph.json",
    "SYNAPSE_CLAUDE_ID": "aria"
  }
}
```

## Environment variables

| Variable | Default | Description |
|---|---|---|
| `SYNAPSE_BIN` | `synapse` | Path to the synapse binary |
| `SYNAPSE_GRAPH` | `./graph.json` | Path to graph.json (resolved to absolute at startup) |
| `SYNAPSE_CLAUDE_ID` | `claude` | Your name, a persona, or project role (e.g. "aria", "zeus", "rene"). Passed to `synapse push --by`. Defaults to "claude" if unset. |

**Note:** `SYNAPSE_GRAPH` should be an absolute path when used with Claude Desktop, since the MCP server's working directory is not the project root in that context.

## How context injection works

During the MCP `initialize` handshake, the server calls:

1. `synapse status` — graph statistics
2. `synapse context --task ""` — the 5 most recent and 5 most relevant nodes

Both are formatted as markdown and returned in the `instructions` field of the initialize response. MCP clients (Claude Desktop, Claude Code) inject this as a system prompt, so Claude is aware of the graph state before the first user message.

If the binary is unavailable or the graph doesn't exist yet, initialization still succeeds — a fallback message is used instead.
