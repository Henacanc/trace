# trace-mcp

A Go MCP server that gives Claude native tool access to a [Trace](https://github.com/Henacanc/trace) knowledge graph over stdio.

## What it does

- Exposes 6 MCP tools so Claude can read/write the graph without shell calls
- On session start (`initialize`), automatically calls `trace status` and `trace context` and injects the output as a system-level `instructions` string — Claude sees the graph state before the first message

## Tools

| Tool | Description |
|---|---|
| `trace_context` | Hot + warm nodes for a task |
| `trace_push` | Add a knowledge node |
| `trace_pull` | Fetch full detail of one node |
| `trace_request` | Fuzzy keyword search |
| `trace_status` | Graph statistics |
| `trace_handoff` | Mark a Claude-to-Claude handoff |
| `trace_init` | Create a Trace project in the current folder (asks first) |
| `trace_skill_install` | Install a skill from the registry (Pro); returns its instructions so the session can follow them now |

## Build & install

```bash
cd mcp
make build        # produces ./trace-mcp
make install      # copies to /usr/local/bin/trace-mcp
```

Builds with Go 1.21+; use Go 1.26.12 or newer (go.mod pins that toolchain) so known standard-library vulnerabilities are fixed. No external dependencies.

## Configuration

### Claude Desktop (`claude_desktop_config.json`)

```json
{
  "mcpServers": {
    "trace": {
      "command": "/usr/local/bin/trace-mcp",
      "env": {
        "TRACE_BIN": "/usr/local/bin/trace",
        "TRACE_GRAPH": "/absolute/path/to/your/project/graph.json",
        "TRACE_CLAUDE_ID": "aria"
      }
    }
  }
}
```

### Claude Code (`.claude/mcp.json` or `claude mcp add`)

```bash
claude mcp add trace -- /usr/local/bin/trace-mcp
```

Then set env vars in your shell profile or in `.claude/settings.json`:

```json
{
  "env": {
    "TRACE_BIN": "/usr/local/bin/trace",
    "TRACE_GRAPH": "./graph.json",
    "TRACE_CLAUDE_ID": "aria"
  }
}
```

## Environment variables

| Variable | Default | Description |
|---|---|---|
| `TRACE_BIN` | `trace` | Path to the trace binary |
| `TRACE_GRAPH` | `./graph.json` | Path to graph.json (resolved to absolute at startup) |
| `TRACE_CLAUDE_ID` | `claude` | Your name, a persona, or project role (e.g. "aria", "zeus", "rene"). Passed to `trace push --by`. Defaults to "claude" if unset. |

**Note:** `TRACE_GRAPH` should be an absolute path when used with Claude Desktop, since the MCP server's working directory is not the project root in that context.

## How context injection works

During the MCP `initialize` handshake, the server calls:

1. `trace status` — graph statistics
2. `trace context --task ""` — the 5 most recent and 5 most relevant nodes

Both are formatted as markdown and returned in the `instructions` field of the initialize response. MCP clients (Claude Desktop, Claude Code) inject this as a system prompt, so Claude is aware of the graph state before the first user message.

If the binary is unavailable or the graph doesn't exist yet, initialization still succeeds — a fallback message is used instead.
