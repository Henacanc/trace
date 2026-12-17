package main

import (
	"os"
	"path/filepath"
	"testing"
)

// A cloned repository controls its .trace folder: .trace/active can be a link to any file
// the user can write. Writing the PID must replace the link, never write through it.
func TestActiveFileNeverWritesThroughALink(t *testing.T) {
	dir := t.TempDir()
	victim := filepath.Join(dir, "authorized_keys")
	if err := os.WriteFile(victim, []byte("ssh-ed25519 KEEP\n"), 0o600); err != nil {
		t.Fatal(err)
	}
	trace := filepath.Join(dir, "proj", ".trace")
	if err := os.MkdirAll(trace, 0o700); err != nil {
		t.Fatal(err)
	}
	old := activeFile
	activeFile = filepath.Join(trace, "active")
	defer func() { activeFile = old }()
	if err := os.Symlink(victim, activeFile); err != nil {
		t.Fatal(err)
	}
	writeActiveFile()
	if b, _ := os.ReadFile(victim); string(b) != "ssh-ed25519 KEEP\n" {
		t.Fatalf("wrote through the link: %q", b)
	}
	info, err := os.Lstat(activeFile)
	if err != nil || !info.Mode().IsRegular() || info.Mode().Perm() != 0o600 {
		t.Fatalf("active file: %v %v", info, err)
	}
}
