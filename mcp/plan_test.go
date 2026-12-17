package main

import (
	"os"
	"path/filepath"
	"strings"
	"testing"
)

func TestFreePlanNoteCountsRegistryProjects(t *testing.T) {
	home := t.TempDir()
	t.Setenv("HOME", home)
	dir := filepath.Join(home, ".trace")
	if err := os.MkdirAll(dir, 0o755); err != nil {
		t.Fatal(err)
	}
	reg := `{"projects":[{"name":"a","path":"/a","graph":"/a/.trace/graph.json"}]}`
	if err := os.WriteFile(filepath.Join(dir, "projects.json"), []byte(reg), 0o644); err != nil {
		t.Fatal(err)
	}
	if got := planLimitNotes(); !strings.Contains(got, "Free plan (1 project limit)") {
		t.Fatalf("expected the Free plan note with one registered project, got:\n%s", got)
	}

	if err := os.WriteFile(filepath.Join(dir, "config.json"), []byte(`{"plan":"pro"}`), 0o644); err != nil {
		t.Fatal(err)
	}
	if got := planLimitNotes(); strings.Contains(got, "Free plan") {
		t.Fatalf("Pro plan should not get the Free note, got:\n%s", got)
	}
}
