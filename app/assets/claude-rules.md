# Trace Protocol

**YOU MUST run trace push after every action. This is not optional.**

You are in a Trace-enabled session. The `trace` binary is in your PATH.
`graph.json` lives in the project root. Never read it directly — use the commands below.

## Session start

```
trace status
trace context --task "<what you're about to do>"
```

## Before starting any task

```
trace context --task "<specific task description>"
```

## After EVERY action that changes anything

```
trace push \
  --type <code|decision|research|error|discovery|plan|handoff> \
  --summary "<max 15 words>" \
  --detail "<full explanation>" \
  --connects <related_node_id> \
  --by <your-name>
```

## When you refuse something or hit a guardrail

Push a `safeguard` node, and say which model hit it. Set what you know, skip the rest:

```
TRACE_MODEL=<your model id, e.g. claude-sonnet-4-6> \
TRACE_EFFORT=<your effort level, e.g. high> \
TRACE_PROVIDER=<e.g. Anthropic> \
trace push --type safeguard --summary "<max 15 words>" --detail "<what was refused and why>"
```

Over MCP, pass `model`, `effort` and `provider` to `trace_push`. Safeguards the MCP server
pushes on its own use its TRACE_MODEL / TRACE_EFFORT / TRACE_PROVIDER environment.

## Finding specific information

```
trace request --query "<keywords>"
trace score   --task  "<description>"
trace pull <node_id>
trace list
```

## Rules

1. Summaries must be **under 15 words**
2. Use `--detail` for full context
3. **Never read graph.json directly**
4. At context/token limit: push a handoff node, then stop
5. `--by` can be omitted if `TRACE_CLAUDE_ID` is set
