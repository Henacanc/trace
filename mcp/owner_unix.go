//go:build unix

package main

import (
	"os"
	"path/filepath"
	"syscall"
)

// isOwnedByMe says whether a graph file and the folder holding it belong to this user,
// so a graph planted in a shared folder (/tmp, a group directory) is never picked up.
func isOwnedByMe(path string) bool {
	return ownedBy(os.Stat, path) && ownedBy(os.Lstat, filepath.Dir(path))
}

func ownedBy(stat func(string) (os.FileInfo, error), path string) bool {
	info, err := stat(path)
	if err != nil {
		return false
	}
	s, ok := info.Sys().(*syscall.Stat_t)
	return ok && s.Uid == uint32(os.Getuid())
}
