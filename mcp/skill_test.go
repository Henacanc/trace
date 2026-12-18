package main

import (
	"bytes"
	"encoding/json"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"
)

// fakeTraceSaying points traceBin at a script that logs its arguments and prints out.
func fakeTraceSaying(t *testing.T, out string) (logPath string) {
	t.Helper()
	dir := t.TempDir()
	logPath = filepath.Join(dir, "calls.log")
	outPath := filepath.Join(dir, "out.txt")
	if err := os.WriteFile(outPath, []byte(out), 0o644); err != nil {
		t.Fatal(err)
	}
	script := filepath.Join(dir, "trace")
	body := "#!/bin/sh\necho \"ARGS $*\" >> " + logPath + "\ncat " + outPath + "\n"
	if err := os.WriteFile(script, []byte(body), 0o755); err != nil {
		t.Fatal(err)
	}
	old := traceBin
	traceBin = script
	t.Cleanup(func() { traceBin = old })
	return logPath
}

// callTool runs one tools/call and returns the result's text and isError.
func callTool(t *testing.T, name string, args any) (string, bool) {
	t.Helper()
	var buf bytes.Buffer
	old := enc
	enc = json.NewEncoder(&buf)
	t.Cleanup(func() { enc = old })

	a, _ := json.Marshal(args)
	p, _ := json.Marshal(map[string]any{"name": name, "arguments": json.RawMessage(a)})
	handleToolsCall(rpcRequest{JSONRPC: "2.0", ID: 1, Method: "tools/call", Params: p})

	var resp struct {
		Result struct {
			Content []struct{ Text string } `json:"content"`
			IsError bool                    `json:"isError"`
		} `json:"result"`
		Error *rpcErr `json:"error"`
	}
	if err := json.Unmarshal(buf.Bytes(), &resp); err != nil {
		t.Fatalf("bad response %q: %v", buf.String(), err)
	}
	if resp.Error != nil {
		return resp.Error.Message, true
	}
	return resp.Result.Content[0].Text, resp.Result.IsError
}

func TestSkillInstallRunsTheCLIAndReturnsTheInstructions(t *testing.T) {
	// Skill text talks about policies and unsafe code; that is not a refusal.
	instructions := "Installed postgres 1.0.0\n\n--- postgres instructions ---\nReview every CREATE POLICY. Never run unsafe migrations; dropping columns is not allowed without a backup.\n"
	log := fakeTraceSaying(t, instructions)

	text, isErr := callTool(t, "trace_skill_install", map[string]string{"name": "postgres"})
	if isErr {
		t.Fatalf("unexpected error: %s", text)
	}
	if !strings.Contains(text, "Review every CREATE POLICY") {
		t.Fatalf("the instructions should reach the session, got:\n%s", text)
	}
	time.Sleep(300 * time.Millisecond) // an auto-safeguard push would run in the background
	got := readLog(t, log)
	if !strings.Contains(got, "ARGS skill install postgres --print") {
		t.Fatalf("expected `trace skill install postgres --print`, got:\n%s", got)
	}
	if strings.Contains(got, "safeguard") {
		t.Fatalf("skill text must not trigger an auto-safeguard push:\n%s", got)
	}
}

func TestSkillInstallNeedsAPlainName(t *testing.T) {
	log := fakeTraceSaying(t, "")
	for _, bad := range []string{"", "--help", "../x", "a b"} {
		if text, isErr := callTool(t, "trace_skill_install", map[string]string{"name": bad}); !isErr {
			t.Fatalf("%q should be refused, got: %s", bad, text)
		}
	}
	if b, _ := os.ReadFile(log); len(b) != 0 {
		t.Fatalf("the CLI must not run for a bad name:\n%s", b)
	}
}

func TestSkillInstallIsListed(t *testing.T) {
	var tools []struct {
		Name        string `json:"name"`
		Description string `json:"description"`
	}
	if err := json.Unmarshal(toolsJSON, &tools); err != nil {
		t.Fatal(err)
	}
	for _, tool := range tools {
		if tool.Name == "trace_skill_install" {
			if !strings.Contains(tool.Description, "Ask the user first") {
				t.Fatalf("the description should tell the agent to ask first: %s", tool.Description)
			}
			return
		}
	}
	t.Fatal("trace_skill_install is not in the tool list")
}
