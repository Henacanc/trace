#!/usr/bin/env bash
set -euo pipefail

REPO="henacanc/trace"
VERSION="${TRACE_VERSION:-latest}"
INSTALL_DIR="${TRACE_INSTALL_DIR:-$HOME/.local/bin}"

RED='\033[0;31m'; GREEN='\033[0;32m'; YELLOW='\033[1;33m'; CYAN='\033[0;36m'; RESET='\033[0m'
info()    { echo -e "${CYAN}[trace]${RESET} $*"; }
success() { echo -e "${GREEN}[trace]${RESET} $*"; }
warn()    { echo -e "${YELLOW}[trace]${RESET} $*"; }
die()     { echo -e "${RED}[trace] error:${RESET} $*" >&2; exit 1; }

# ── Detect OS + arch ──────────────────────────────────────────────────────

detect_platform() {
    local os arch
    case "$(uname -s)" in
        Linux)   os="linux"  ;;
        Darwin)  os="darwin" ;;
        *)       die "Unsupported OS: $(uname -s)" ;;
    esac
    case "$(uname -m)" in
        x86_64|amd64) arch="amd64"   ;;
        aarch64|arm64) arch="aarch64" ;;
        *)             die "Unsupported arch: $(uname -m)" ;;
    esac
    echo "${os}-${arch}"
}

# ── Download helper ───────────────────────────────────────────────────────

download() {
    local url="$1" dest="$2"
    if command -v curl &>/dev/null; then
        curl -fsSL "$url" -o "$dest"
    elif command -v wget &>/dev/null; then
        wget -qO "$dest" "$url"
    else
        die "curl or wget is required"
    fi
}

# ── Resolve latest version tag ────────────────────────────────────────────

resolve_version() {
    if [[ "$VERSION" == "latest" ]]; then
        local url="https://api.github.com/repos/${REPO}/releases/latest"
        VERSION=$(download "$url" - 2>/dev/null \
            | grep '"tag_name"' | sed 's/.*"tag_name": "\(.*\)".*/\1/')
        [[ -n "$VERSION" ]] || die "Could not resolve latest version. Set TRACE_VERSION=vX.Y.Z"
    fi
    info "Installing Trace ${VERSION}"
}

# ── Install binaries ──────────────────────────────────────────────────────

install_binaries() {
    local platform="$1"
    local base_url="https://github.com/${REPO}/releases/download/${VERSION}"

    mkdir -p "$INSTALL_DIR"

    for bin in trace trace-mcp; do
        local asset="${bin}-${platform}"
        local tmp
        tmp=$(mktemp)
        info "Downloading ${asset}…"
        download "${base_url}/${asset}" "$tmp" \
            || die "Failed to download ${base_url}/${asset}"
        chmod +x "$tmp"
        mv "$tmp" "${INSTALL_DIR}/${bin}"
        success "Installed ${INSTALL_DIR}/${bin}"
    done
}

# ── Ensure install dir is on PATH ─────────────────────────────────────────

ensure_path() {
    if ! echo "$PATH" | tr ':' '\n' | grep -qx "$INSTALL_DIR"; then
        warn "${INSTALL_DIR} is not on your PATH."
        warn "Add this to your shell profile (~/.bashrc / ~/.zshrc):"
        echo ""
        echo "  export PATH=\"${INSTALL_DIR}:\$PATH\""
        echo ""
    fi
}

# ── Configure CLAUDE.md ───────────────────────────────────────────────────

CLAUDE_MD_BLOCK='# Trace Protocol

**YOU MUST run trace push after every action. This is not optional.**

You are in a Trace-enabled session. The `trace` binary is in your PATH.
`graph.json` lives in the project root. Never read it directly — use the commands below.

## Session start

```
trace status
trace context --task "<what you'\''re about to do>"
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
5. `--by` can be omitted if `TRACE_CLAUDE_ID` is set'

configure_claude_md() {
    local target="${1:-CLAUDE.md}"
    if [[ -f "$target" ]]; then
        if grep -q "Trace Protocol" "$target" 2>/dev/null; then
            info "${target} already has Trace Protocol block — skipping"
            return
        fi
        info "Appending Trace Protocol block to ${target}"
        printf '\n\n%s\n' "$CLAUDE_MD_BLOCK" >> "$target"
    else
        info "Creating ${target}"
        printf '%s\n' "$CLAUDE_MD_BLOCK" > "$target"
    fi
    success "Configured ${target}"
}

# ── Shared MCP entry writer ───────────────────────────────────────────────

_write_mcp_entry() {
    local config_path="$1" mcp_bin="$2" trace_bin="$3"
    local config_dir
    config_dir="$(dirname "$config_path")"
    mkdir -p "$config_dir"

    if [[ ! -f "$config_path" ]]; then
        info "Creating ${config_path}"
        printf '{\n  "mcpServers": {\n    "trace": {"type":"stdio","command":"%s","env":{"TRACE_BIN":"%s"}}\n  }\n}\n' \
            "$mcp_bin" "$trace_bin" > "$config_path"
        success "Created MCP config: ${config_path}"
        return
    fi

    if grep -q '"trace"' "$config_path" 2>/dev/null; then
        info "MCP server 'trace' already in ${config_path} — skipping"
        return
    fi

    if command -v python3 &>/dev/null; then
        python3 - "$config_path" "$mcp_bin" "$trace_bin" <<'PYEOF'
import json, sys
path, mcp_bin, trace_bin = sys.argv[1], sys.argv[2], sys.argv[3]
with open(path) as f:
    cfg = json.load(f)
cfg.setdefault("mcpServers", {})["trace"] = {
    "type": "stdio",
    "command": mcp_bin,
    "env": {"TRACE_BIN": trace_bin}
}
with open(path, "w") as f:
    json.dump(cfg, f, indent=2)
PYEOF
        success "Updated MCP config: ${config_path}"
    else
        warn "python3 not found — add manually to ${config_path}:"
        printf '  "mcpServers": { "trace": {"type":"stdio","command":"%s","env":{"TRACE_BIN":"%s"}} }\n' \
            "$mcp_bin" "$trace_bin"
    fi
}

# ── Configure Claude Code CLI (~/.claude/settings.json) ───────────────────

configure_claude_code_mcp() {
    local mcp_bin="${INSTALL_DIR}/trace-mcp"
    local trace_bin="${INSTALL_DIR}/trace"
    local config_path="$HOME/.claude/settings.json"

    if [[ ! -d "$HOME/.claude" ]]; then
        info "~/.claude not found — Claude Code CLI not installed, skipping"
        return
    fi

    _write_mcp_entry "$config_path" "$mcp_bin" "$trace_bin"
}

# ── Configure Claude Desktop (claude_desktop_config.json) ─────────────────

configure_mcp() {
    local mcp_bin="${INSTALL_DIR}/trace-mcp"
    local trace_bin="${INSTALL_DIR}/trace"
    local config_path

    case "$(uname -s)" in
        Darwin)  config_path="$HOME/Library/Application Support/Claude/claude_desktop_config.json" ;;
        Linux)   config_path="$HOME/.config/Claude/claude_desktop_config.json" ;;
        *)       warn "Cannot auto-configure Claude Desktop MCP for this OS"; return ;;
    esac

    _write_mcp_entry "$config_path" "$mcp_bin" "$trace_bin"
}

# ── Main ─────────────────────────────────────────────────────────────────

main() {
    echo ""
    echo -e "${CYAN}  Trace — semantic knowledge graph for AI sessions${RESET}"
    echo ""

    local platform
    platform=$(detect_platform)
    info "Platform: ${platform}"

    resolve_version

    install_binaries "$platform"
    ensure_path

    # Configure current project's CLAUDE.md if we're in a git repo
    if git rev-parse --git-dir &>/dev/null 2>&1; then
        configure_claude_md "CLAUDE.md"
    else
        info "Not in a git repo — skipping CLAUDE.md"
    fi

    configure_claude_code_mcp
    configure_mcp

    # Auto-init if we're in a git repo with no existing graph
    if git rev-parse --git-dir &>/dev/null 2>&1; then
        if [[ ! -f ".trace/graph.json" ]] && [[ ! -f "graph.json" ]]; then
            local project_name
            project_name=$(basename "$(git rev-parse --show-toplevel)")
            info "Initializing graph for project '${project_name}'"
            "${INSTALL_DIR}/trace" init --project "$project_name" \
                && success "Graph initialized at .trace/graph.json"
        else
            info "Graph already exists — skipping init"
        fi
    fi

    echo ""
    success "Trace ${VERSION} installed!"
    echo ""
    echo "  Next steps:"
    echo "    Restart Claude Code to load the trace MCP server"
    echo "    Then in any project: trace push --type plan --summary 'Starting session' --by you"
    echo ""
    echo "  Docs: https://github.com/${REPO}#readme"
    echo ""
}

main "$@"
