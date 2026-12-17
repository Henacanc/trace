package main

import (
	"os"
	"path/filepath"
	"testing"
)

func touchGraph(t *testing.T, dir string) string {
	t.Helper()
	p := filepath.Join(dir, ".trace", "graph.json")
	if err := os.MkdirAll(filepath.Dir(p), 0o700); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(p, []byte("{}"), 0o600); err != nil {
		t.Fatal(err)
	}
	return p
}

func TestFindGraphStaysInsideProjectsWeOwn(t *testing.T) {
	root := t.TempDir()
	home := filepath.Join(root, "home")
	touchGraph(t, home) // ~/.trace is the registry folder, never a project
	touchGraph(t, root) // above home
	mine := touchGraph(t, filepath.Join(home, "proj"))
	theirs := touchGraph(t, filepath.Join(root, "shared"))
	sub := func(p ...string) string {
		d := filepath.Join(append([]string{root}, p...)...)
		os.MkdirAll(d, 0o700) //nolint:errcheck
		return d
	}
	ownedByMe = func(p string) bool { return filepath.Dir(filepath.Dir(p)) != filepath.Join(root, "shared") }
	defer func() { ownedByMe = isOwnedByMe }()

	cases := []struct {
		cwd, want string
	}{
		{sub("home", "proj", "a", "b"), mine},
		{sub("home", "proj"), mine},
		{sub("home", "other", "x"), ""}, // must not climb to ~/.trace or above
		{sub("home"), ""},
		{sub("shared", "x"), ""}, // someone else's graph
		{sub("elsewhere"), ""},   // root/.trace is above home: never a project
	}
	_ = theirs
	for _, c := range cases {
		got, ok := findGraph(c.cwd, home)
		if (c.want == "") == ok || (ok && got != c.want) {
			t.Errorf("findGraph(%s) = %q %v, want %q", c.cwd, got, ok, c.want)
		}
	}
}

func TestNoAutoInitAtOrAboveHome(t *testing.T) {
	home := "/home/ada"
	for cwd, want := range map[string]bool{
		"/home/ada": false, "/home": false, "/": false, "/home/ada/proj": true, "/srv/proj": true,
	} {
		if got := mayInitAt(cwd, home); got != want {
			t.Errorf("mayInitAt(%s) = %v, want %v", cwd, got, want)
		}
	}
}

func TestIsOwnedByMeOnRealFiles(t *testing.T) {
	mine := touchGraph(t, t.TempDir())
	if !isOwnedByMe(mine) {
		t.Fatal("my own graph should count as mine")
	}
	if os.Getuid() != 0 && isOwnedByMe("/etc/hostname") {
		t.Fatal("a root-owned file counted as mine")
	}
}

// Without a home folder there is no bound to stop at: search only the working folder, and
// never create a project (the server could be running from / or a shared folder).
func TestWithoutAHomeOnlyTheWorkingFolderCounts(t *testing.T) {
	root := t.TempDir()
	touchGraph(t, root)
	cwd := filepath.Join(root, "a", "b")
	if err := os.MkdirAll(cwd, 0o700); err != nil {
		t.Fatal(err)
	}
	if got, ok := findGraph(cwd, ""); ok {
		t.Fatalf("climbed to %s with no home", got)
	}
	here := touchGraph(t, cwd)
	if got, ok := findGraph(cwd, ""); !ok || got != here {
		t.Fatalf("the working folder's own graph: %q %v", got, ok)
	}
	if mayInitAt("/srv/proj", "") {
		t.Fatal("auto-init with no home folder")
	}
}
