package main

import (
	"os"
	"path/filepath"
	"strings"
	"testing"
)

// fakeTrace points traceBin at a script that records its arguments and the TRACE_* env vars.
func fakeTrace(t *testing.T) (logPath string) {
	t.Helper()
	dir := t.TempDir()
	logPath = filepath.Join(dir, "calls.log")
	script := filepath.Join(dir, "trace")
	body := "#!/bin/sh\ncat >/dev/null\n{ echo \"ARGS $*\"; env | grep '^TRACE_' | sort; echo END; } >> " + logPath + "\necho node_001\n"
	if err := os.WriteFile(script, []byte(body), 0o755); err != nil {
		t.Fatal(err)
	}
	old := traceBin
	traceBin = script
	t.Cleanup(func() { traceBin = old })
	return logPath
}

func readLog(t *testing.T, p string) string {
	t.Helper()
	b, err := os.ReadFile(p)
	if err != nil {
		t.Fatal(err)
	}
	return string(b)
}

func TestAutoSafeguardCarriesModelEffortProviderFromEnv(t *testing.T) {
	log := fakeTrace(t)
	t.Setenv("TRACE_MODEL", "claude-sonnet-4-6")
	t.Setenv("TRACE_EFFORT", "high")
	t.Setenv("TRACE_PROVIDER", "Anthropic")

	autoSafeguard("trace_status", "Refusal detected", "detail", "backend")

	got := readLog(t, log)
	for _, want := range []string{"--type safeguard", "TRACE_MODEL=claude-sonnet-4-6", "TRACE_EFFORT=high", "TRACE_PROVIDER=Anthropic"} {
		if !strings.Contains(got, want) {
			t.Fatalf("missing %q in trace call:\n%s", want, got)
		}
	}
}

func TestPushToolArgumentsOverrideEnv(t *testing.T) {
	log := fakeTrace(t)
	t.Setenv("TRACE_MODEL", "from-env")
	t.Setenv("TRACE_PROVIDER", "")

	if _, err := handlePush(callArgs{Type: "safeguard", Summary: "s", Detail: "d", Model: "claude-opus-4-1", Effort: "max"}); err != nil {
		t.Fatal(err)
	}
	got := readLog(t, log)
	if !strings.Contains(got, "TRACE_MODEL=claude-opus-4-1") || strings.Contains(got, "TRACE_MODEL=from-env") {
		t.Fatalf("tool argument should win over env:\n%s", got)
	}
	if !strings.Contains(got, "TRACE_EFFORT=max") {
		t.Fatalf("effort not passed:\n%s", got)
	}
	if strings.Contains(got, "TRACE_PROVIDER=") {
		t.Fatalf("empty provider should not be passed:\n%s", got)
	}
}
