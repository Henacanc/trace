#!/usr/bin/env bash
set -euo pipefail

REPO="henacanc/synapse"
VERSION="${SYNAPSE_VERSION:-latest}"
INSTALL_DIR="${SYNAPSE_INSTALL_DIR:-$HOME/.local/bin}"

RED='\033[0;31m'; GREEN='\033[0;32m'; YELLOW='\033[1;33m'; CYAN='\033[0;36m'; RESET='\033[0m'
info()    { echo -e "${CYAN}[synapse]${RESET} $*"; }
success() { echo -e "${GREEN}[synapse]${RESET} $*"; }
warn()    { echo -e "${YELLOW}[synapse]${RESET} $*"; }
die()     { echo -e "${RED}[synapse] error:${RESET} $*" >&2; exit 1; }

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
        [[ -n "$VERSION" ]] || die "Could not resolve latest version. Set SYNAPSE_VERSION=vX.Y.Z"
    fi
    info "Installing Synapse ${VERSION}"
}

# ── Install binaries ──────────────────────────────────────────────────────

install_binaries() {
    local platform="$1"
    local base_url="https://github.com/${REPO}/releases/download/${VERSION}"

    mkdir -p "$INSTALL_DIR"

    for bin in synapse synapse-mcp; do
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

CLAUDE_MD_BLOCK='# Synapse Protocol

**YOU MUST run synapse push after every action. This is not optional.**

You are in a Synapse-enabled session. The `synapse` binary is in your PATH.
`graph.json` lives in the project root. Never read it directly — use the commands below.

## Session start

```
synapse status
synapse context --task "<what you'\''re about to do>"
```

## Before starting any task

```
synapse context --task "<specific task description>"
```

## After EVERY action that changes anything

```
synapse push \
  --type <code|decision|research|error|discovery|plan|handoff> \
  --summary "<max 15 words>" \
  --detail "<full explanation>" \
  --connects <related_node_id> \
  --by <your-name>
```

## Finding specific information

```
synapse request --query "<keywords>"
synapse score   --task  "<description>"
synapse pull <node_id>
synapse list
```

## Rules

1. Summaries must be **under 15 words**
2. Use `--detail` for full context
3. **Never read graph.json directly**
4. At context/token limit: push a handoff node, then stop
5. `--by` can be omitted if `SYNAPSE_CLAUDE_ID` is set'

configure_claude_md() {
    local target="${1:-CLAUDE.md}"
    if [[ -f "$target" ]]; then
        if grep -q "Synapse Protocol" "$target" 2>/dev/null; then
            info "${target} already has Synapse Protocol block — skipping"
            return
        fi
        info "Appending Synapse Protocol block to ${target}"
        printf '\n\n%s\n' "$CLAUDE_MD_BLOCK" >> "$target"
    else
        info "Creating ${target}"
        printf '%s\n' "$CLAUDE_MD_BLOCK" > "$target"
    fi
    success "Configured ${target}"
}

# ── Configure claude_desktop_config.json ──────────────────────────────────

configure_mcp() {
    local mcp_bin="${INSTALL_DIR}/synapse-mcp"
    local config_path

    case "$(uname -s)" in
        Darwin)  config_path="$HOME/Library/Application Support/Claude/claude_desktop_config.json" ;;
        Linux)   config_path="$HOME/.config/Claude/claude_desktop_config.json" ;;
        *)       warn "Cannot auto-configure MCP for this OS"; return ;;
    esac

    local config_dir
    config_dir="$(dirname "$config_path")"
    mkdir -p "$config_dir"

    local entry
    entry=$(printf '{"command":"%s","args":[],"env":{}}' "$mcp_bin")

    if [[ -f "$config_path" ]]; then
        if grep -q '"synapse"' "$config_path" 2>/dev/null; then
            info "MCP server 'synapse' already in ${config_path} — skipping"
            return
        fi
        # Merge: insert into mcpServers object using python3 (portable)
        if command -v python3 &>/dev/null; then
            python3 - "$config_path" "$mcp_bin" <<'PYEOF'
import json, sys
path, mcp_bin = sys.argv[1], sys.argv[2]
with open(path) as f:
    cfg = json.load(f)
cfg.setdefault("mcpServers", {})["synapse"] = {
    "command": mcp_bin, "args": [], "env": {}
}
with open(path, "w") as f:
    json.dump(cfg, f, indent=2)
PYEOF
            success "Updated MCP config: ${config_path}"
        else
            warn "python3 not found — cannot auto-merge MCP config."
            warn "Add manually to ${config_path}:"
            echo "  \"mcpServers\": { \"synapse\": ${entry} }"
        fi
    else
        info "Creating ${config_path}"
        printf '{\n  "mcpServers": {\n    "synapse": %s\n  }\n}\n' "$entry" > "$config_path"
        success "Created MCP config: ${config_path}"
    fi
}

# ── Main ─────────────────────────────────────────────────────────────────

main() {
    echo ""
    echo -e "${CYAN}  Synapse — semantic knowledge graph for AI sessions${RESET}"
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

    configure_mcp

    echo ""
    success "Synapse ${VERSION} installed!"
    echo ""
    echo "  Next steps:"
    echo "    cd your-project"
    echo "    synapse init"
    echo "    synapse push --type plan --summary 'Starting session' --by you"
    echo ""
    echo "  Docs: https://github.com/${REPO}#readme"
    echo ""
}

main "$@"
