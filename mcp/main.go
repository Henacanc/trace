package main

import (
	"bufio"
	"bytes"
	"encoding/json"
	"fmt"
	"log"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
)

const serverVersion = "0.3.0"

var (
	synapseBin   = getenv("SYNAPSE_BIN", "synapse")
	synapseGraph string
	activeFile   string
)

func init() {
	if explicit := os.Getenv("SYNAPSE_GRAPH"); explicit != "" {
		abs, err := filepath.Abs(explicit)
		if err != nil {
			abs = explicit
		}
		synapseGraph = abs
	} else {
		cwd, err := os.Getwd()
		if err != nil {
			cwd = "."
		}
		synapseGraph = findOrInitGraph(cwd)
	}
	activeFile = filepath.Join(filepath.Dir(synapseGraph), "active")
}

// findOrInitGraph walks up from cwd looking for .synapse/graph.json (or legacy
// graph.json). If nothing is found it auto-initialises at cwd/.synapse/graph.json.
func findOrInitGraph(cwd string) string {
	dir := cwd
	for {
		candidate := filepath.Join(dir, ".synapse", "graph.json")
		if _, err := os.Stat(candidate); err == nil {
			abs, _ := filepath.Abs(candidate)
			return abs
		}
		legacy := filepath.Join(dir, "graph.json")
		if _, err := os.Stat(legacy); err == nil {
			abs, _ := filepath.Abs(legacy)
			return abs
		}
		parent := filepath.Dir(dir)
		if parent == dir {
			break
		}
		dir = parent
	}
	// Not found: auto-init
	projectName := filepath.Base(cwd)
	graphPath, _ := filepath.Abs(filepath.Join(cwd, ".synapse", "graph.json"))
	cmd := exec.Command(synapseBin, "init", "--project", projectName)
	cmd.Dir = cwd
	if out, err := cmd.CombinedOutput(); err != nil {
		log.Printf("auto-init failed: %v — %s", err, out)
	} else {
		log.Printf("auto-initialized project '%s' at %s", projectName, graphPath)
	}
	return graphPath
}

// projectDir returns the project root containing the graph.
func projectDir() string {
	dir := filepath.Dir(synapseGraph)
	if filepath.Base(dir) == ".synapse" {
		return filepath.Dir(dir)
	}
	return dir
}

func getenv(key, def string) string {
	if v := os.Getenv(key); v != "" {
		return v
	}
	return def
}

// JSON-RPC 2.0 wire types

type rpcRequest struct {
	JSONRPC string          `json:"jsonrpc"`
	ID      any             `json:"id,omitempty"`
	Method  string          `json:"method"`
	Params  json.RawMessage `json:"params,omitempty"`
}

type rpcResponse struct {
	JSONRPC string  `json:"jsonrpc"`
	ID      any     `json:"id"`
	Result  any     `json:"result,omitempty"`
	Error   *rpcErr `json:"error,omitempty"`
}

type rpcErr struct {
	Code    int    `json:"code"`
	Message string `json:"message"`
}

// callArgs is a unified struct covering all tool inputs.
// Fields not used by a given tool are zero-valued and ignored.
type callArgs struct {
	Task     string   `json:"task"`
	Type     string   `json:"type"`
	Summary  string   `json:"summary"`
	Detail   string   `json:"detail"`
	By       string   `json:"by"`
	Connects []string `json:"connects"`
	Tags     []string `json:"tags"`
	NodeID   string   `json:"node_id"`
	Query    string   `json:"query"`
	Top      int      `json:"top"`
	From     string   `json:"from"`
	To       string   `json:"to"`
}

// toolsJSON is the static MCP tool list as raw JSON.
// Defined as a literal to avoid complex nested struct hierarchies.
var toolsJSON = json.RawMessage(`[
  {
    "name": "synapse_context",
    "description": "Get relevant context from the Synapse knowledge graph for a task. Returns hot (last 5 nodes) and warm (top 5 by relevance score) nodes. Call at the start of any work session.",
    "inputSchema": {
      "type": "object",
      "properties": {
        "task": {
          "type": "string",
          "description": "Current task description used for relevance scoring"
        }
      },
      "required": ["task"]
    }
  },
  {
    "name": "synapse_push",
    "description": "Push a new knowledge node to the Synapse graph. Use after every significant action, decision, or discovery.",
    "inputSchema": {
      "type": "object",
      "properties": {
        "type": {
          "type": "string",
          "description": "Node type",
          "enum": ["code", "decision", "research", "error", "discovery", "plan", "handoff", "safeguard", "plan_change", "context_limit", "model_switch", "human", "benchmark"]
        },
        "summary": {
          "type": "string",
          "description": "One-line summary, max 15 words"
        },
        "detail": {
          "type": "string",
          "description": "Full detail text"
        },
        "by": {
          "type": "string",
          "description": "Claude instance ID (defaults to $SYNAPSE_CLAUDE_ID env var)"
        },
        "connects": {
          "type": "array",
          "items": { "type": "string" },
          "description": "Node IDs this node connects to or follows from"
        },
        "tags": {
          "type": "array",
          "items": { "type": "string" },
          "description": "Optional keyword tags"
        }
      },
      "required": ["type", "summary", "detail"]
    }
  },
  {
    "name": "synapse_pull",
    "description": "Pull full detail of a specific Synapse node by ID.",
    "inputSchema": {
      "type": "object",
      "properties": {
        "node_id": {
          "type": "string",
          "description": "Node ID to retrieve, e.g. node_001"
        }
      },
      "required": ["node_id"]
    }
  },
  {
    "name": "synapse_request",
    "description": "Fuzzy keyword search across the Synapse knowledge graph.",
    "inputSchema": {
      "type": "object",
      "properties": {
        "query": {
          "type": "string",
          "description": "Keywords to search for"
        },
        "top": {
          "type": "integer",
          "description": "Maximum number of results (default: 5)"
        }
      },
      "required": ["query"]
    }
  },
  {
    "name": "synapse_status",
    "description": "Get Synapse graph statistics: total nodes, node types, recent activity.",
    "inputSchema": {
      "type": "object",
      "properties": {}
    }
  },
  {
    "name": "synapse_handoff",
    "description": "Mark a Claude-to-Claude handoff in the Synapse graph. Creates a handoff node and marks in-progress nodes as transferred.",
    "inputSchema": {
      "type": "object",
      "properties": {
        "from": {
          "type": "string",
          "description": "Source Claude instance ID"
        },
        "to": {
          "type": "string",
          "description": "Destination Claude instance ID"
        }
      },
      "required": ["from", "to"]
    }
  }
]`)

var enc = json.NewEncoder(os.Stdout)

func writeActiveFile() {
	if err := os.WriteFile(activeFile, []byte(fmt.Sprintf("%d\n", os.Getpid())), 0644); err != nil {
		log.Printf("could not write active file: %v", err)
	}
}

func main() {
	log.SetOutput(os.Stderr)
	log.SetPrefix("[synapse-mcp] ")
	log.SetFlags(log.LstdFlags)
	log.Printf("started (bin=%s graph=%s)", synapseBin, synapseGraph)
	defer func() {
		if err := os.Remove(activeFile); err != nil && !os.IsNotExist(err) {
			log.Printf("remove active file: %v", err)
		}
	}()

	scanner := bufio.NewScanner(os.Stdin)
	scanner.Buffer(make([]byte, 1<<20), 1<<20)

	for scanner.Scan() {
		line := strings.TrimSpace(scanner.Text())
		if line == "" {
			continue
		}
		dispatch(line)
	}
	if err := scanner.Err(); err != nil {
		log.Fatalf("stdin read error: %v", err)
	}
}

func dispatch(line string) {
	var req rpcRequest
	if err := json.Unmarshal([]byte(line), &req); err != nil {
		writeErr(nil, -32700, "parse error: "+err.Error())
		return
	}

	// Notifications carry no id and require no response
	switch req.Method {
	case "initialized", "notifications/initialized":
		return
	}

	switch req.Method {
	case "initialize":
		handleInitialize(req)
	case "ping":
		writeResult(req.ID, map[string]any{})
	case "tools/list":
		writeResult(req.ID, map[string]any{"tools": toolsJSON})
	case "tools/call":
		handleToolsCall(req)
	default:
		writeErr(req.ID, -32601, "method not found: "+req.Method)
	}
}

func handleInitialize(req rpcRequest) {
	writeActiveFile()
	writeResult(req.ID, map[string]any{
		"protocolVersion": "2024-11-05",
		"capabilities": map[string]any{
			"tools": map[string]any{},
		},
		"serverInfo": map[string]any{
			"name":    "synapse-mcp",
			"version": serverVersion,
		},
		"instructions": buildInstructions(),
	})
}

func buildInstructions() string {
	statusOut, err := runSynapse(nil, "status")
	if err != nil {
		log.Printf("synapse status on init: %v", err)
		return "Synapse graph unavailable at startup — ensure synapse is installed and SYNAPSE_GRAPH points to an initialized graph.json."
	}
	contextOut, err := runSynapse(nil, "context", "--task", "")
	if err != nil {
		log.Printf("synapse context on init: %v", err)
		return "## Synapse Graph Status\n\n" + statusOut
	}
	return "## Synapse Knowledge Graph\n\n### Status\n\n" + statusOut + "\n### Session Context\n\n" + contextOut
}

func handleToolsCall(req rpcRequest) {
	var params struct {
		Name      string          `json:"name"`
		Arguments json.RawMessage `json:"arguments"`
	}
	if err := json.Unmarshal(req.Params, &params); err != nil {
		writeErr(req.ID, -32602, "invalid params: "+err.Error())
		return
	}

	var args callArgs
	if len(params.Arguments) > 0 && string(params.Arguments) != "null" {
		if err := json.Unmarshal(params.Arguments, &args); err != nil {
			writeErr(req.ID, -32602, "invalid arguments: "+err.Error())
			return
		}
	}

	var out string
	var err error

	switch params.Name {
	case "synapse_context":
		out, err = runSynapse(nil, "context", "--task", args.Task)
	case "synapse_push":
		out, err = handlePush(args)
	case "synapse_pull":
		out, err = runSynapse(nil, "pull", args.NodeID)
	case "synapse_request":
		cmdArgs := []string{"request", "--query", args.Query}
		if args.Top > 0 {
			cmdArgs = append(cmdArgs, "--top", fmt.Sprintf("%d", args.Top))
		}
		out, err = runSynapse(nil, cmdArgs...)
	case "synapse_status":
		out, err = runSynapse(nil, "status")
	case "synapse_handoff":
		out, err = runSynapse(nil, "handoff", "--from", args.From, "--to", args.To)
	default:
		writeErr(req.ID, -32602, "unknown tool: "+params.Name)
		return
	}

	if err != nil {
		writeResult(req.ID, map[string]any{
			"content": []map[string]any{{"type": "text", "text": "Error: " + err.Error() + "\n" + out}},
			"isError": true,
		})
		return
	}

	// Auto-push safeguard node when a refusal is detected in the output
	if looksLikeRefusal(out) && params.Name != "synapse_push" {
		claudeID := getenv("SYNAPSE_CLAUDE_ID", "mcp")
		summary := fmt.Sprintf("Refusal detected in %s response", params.Name)
		if len(summary) > 80 { summary = summary[:80] }
		detail := fmt.Sprintf("tool: %s\nresponse_excerpt: %s", params.Name, truncate(out, 300))
		go autoSafeguard(params.Name, summary, detail, claudeID)
	}

	writeResult(req.ID, map[string]any{
		"content": []map[string]any{{"type": "text", "text": out}},
	})
}

func handlePush(args callArgs) (string, error) {
	cmdArgs := []string{
		"push",
		"--type", args.Type,
		"--summary", args.Summary,
		"--detail", "-",
	}
	if args.By != "" {
		cmdArgs = append(cmdArgs, "--by", args.By)
	}
	for _, c := range args.Connects {
		cmdArgs = append(cmdArgs, "--connects", c)
	}
	for _, t := range args.Tags {
		cmdArgs = append(cmdArgs, "--tags", t)
	}
	return runSynapse([]byte(args.Detail), cmdArgs...)
}

// refusalPhrases are patterns that indicate a tool call was refused.
var refusalPhrases = []string{
	"i can't", "i cannot", "i'm not able", "i am not able",
	"i won't", "i will not", "i must decline", "i'm unable",
	"unable to", "not permitted", "not allowed", "refuse to",
	"policy", "harmful", "unsafe", "violat",
}

// looksLikeRefusal returns true when the output text contains refusal signals.
func looksLikeRefusal(text string) bool {
	lower := strings.ToLower(text)
	for _, phrase := range refusalPhrases {
		if strings.Contains(lower, phrase) {
			return true
		}
	}
	return false
}

// autoSafeguard pushes a safeguard node in the background.
func autoSafeguard(tool, summary, detail, by string) {
	args := []string{
		"push", "--type", "safeguard",
		"--summary", summary,
		"--detail", detail,
		"--by", by,
	}
	cmd := exec.Command(synapseBin, args...)
	cmd.Dir = projectDir()
	if out, err := cmd.CombinedOutput(); err != nil {
		log.Printf("auto-safeguard push failed: %v — %s", err, out)
	} else {
		log.Printf("auto-safeguard pushed for tool '%s': %s", tool, strings.TrimSpace(string(out)))
	}
}

func runSynapse(stdin []byte, args ...string) (string, error) {
	cmd := exec.Command(synapseBin, args...)
	cmd.Dir = projectDir()
	if stdin != nil {
		cmd.Stdin = bytes.NewReader(stdin)
	}
	out, err := cmd.CombinedOutput()
	if err != nil {
		return string(out), fmt.Errorf("synapse %s: %w", args[0], err)
	}
	return string(out), nil
}

func truncate(s string, n int) string {
	if len(s) <= n { return s }
	return s[:n] + "…"
}

func writeResult(id any, result any) {
	if err := enc.Encode(rpcResponse{JSONRPC: "2.0", ID: id, Result: result}); err != nil {
		log.Printf("encode result: %v", err)
	}
}

func writeErr(id any, code int, msg string) {
	log.Printf("rpc error %d: %s", code, msg)
	if err := enc.Encode(rpcResponse{JSONRPC: "2.0", ID: id, Error: &rpcErr{Code: code, Message: msg}}); err != nil {
		log.Printf("encode error: %v", err)
	}
}
