//go:build !unix

package main

// isOwnedByMe can't check ownership here; per-user profile folders are private by default.
func isOwnedByMe(string) bool { return true }
