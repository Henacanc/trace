package models

import (
	"crypto/ed25519"
	"encoding/base64"
	"strings"
	"testing"
	"time"
)

func testSigner(t *testing.T) *Signer {
	t.Helper()
	seed := make([]byte, ed25519.SeedSize)
	for i := range seed {
		seed[i] = byte(i)
	}
	s, err := NewSigner(base64.StdEncoding.EncodeToString(seed))
	if err != nil {
		t.Fatal(err)
	}
	return s
}

func TestKeyRoundTrip(t *testing.T) {
	s := testSigner(t)
	id := [16]byte{1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16}
	issued := time.Date(2026, 12, 17, 10, 0, 0, 0, time.UTC)
	key := s.Sign(KeyPayload{ID: id, Plan: PlanPro, IssuedAt: issued})
	if !strings.HasPrefix(key, "TRACE-") {
		t.Fatalf("key should start with TRACE-: %s", key)
	}
	got, err := ParseKey(key, s.PublicKey())
	if err != nil {
		t.Fatal(err)
	}
	if got.ID != id || got.Plan != PlanPro || !got.IssuedAt.Equal(issued) {
		t.Fatalf("round trip lost data: %+v", got)
	}
}

func TestKeyToleratesHowPeoplePaste(t *testing.T) {
	s := testSigner(t)
	key := s.Sign(KeyPayload{Plan: PlanEnterprise, IssuedAt: time.Unix(1_800_000_000, 0)})
	messy := "  " + strings.ToLower(strings.ReplaceAll(key, "-", " - ")) + "\n"
	if _, err := ParseKey(messy, s.PublicKey()); err != nil {
		t.Fatalf("lower-case, spaces and newline should still parse: %v", err)
	}
}

func TestKeyRejectsTamperingAndOtherSigners(t *testing.T) {
	s := testSigner(t)
	key := s.Sign(KeyPayload{Plan: PlanPro, IssuedAt: time.Unix(1_800_000_000, 0)})
	// Flip one character in the body.
	body := []byte(key)
	i := len("TRACE-") + 3
	if body[i] == 'A' {
		body[i] = 'B'
	} else {
		body[i] = 'A'
	}
	if _, err := ParseKey(string(body), s.PublicKey()); err == nil {
		t.Fatal("tampered key accepted")
	}
	other, _ := NewSigner(base64.StdEncoding.EncodeToString(make([]byte, ed25519.SeedSize)))
	if _, err := ParseKey(key, other.PublicKey()); err == nil {
		t.Fatal("key verified with the wrong public key")
	}
	for _, junk := range []string{"", "TRACE-", "TRACE-AAAA", "hello", strings.Repeat("A", 300)} {
		if _, err := ParseKey(junk, s.PublicKey()); err == nil {
			t.Fatalf("junk %q accepted", junk)
		}
	}
}

func TestNewSignerRejectsBadSeeds(t *testing.T) {
	for _, bad := range []string{"", "not base64!", base64.StdEncoding.EncodeToString([]byte("short"))} {
		if _, err := NewSigner(bad); err == nil {
			t.Fatalf("seed %q accepted", bad)
		}
	}
}

func TestParsePlan(t *testing.T) {
	for in, want := range map[string]Plan{"free": PlanFree, "pro": PlanPro, "enterprise": PlanEnterprise} {
		if p, ok := ParsePlan(in); !ok || p != want {
			t.Fatalf("ParsePlan(%q) = %v, %v", in, p, ok)
		}
	}
	for _, bad := range []string{"team", "", "PRO "} {
		if _, ok := ParsePlan(bad); ok {
			t.Fatalf("ParsePlan(%q) accepted", bad)
		}
	}
}

func TestNormalizeKeyGivesTheIssuedForm(t *testing.T) {
	s := testSigner(t)
	key := s.Sign(KeyPayload{Plan: PlanPro, IssuedAt: time.Unix(1_800_000_000, 0)})
	got, _, err := NormalizeKey("\t"+strings.ToLower(strings.ReplaceAll(key, "-", ""))+" ", s.PublicKey())
	if err != nil || got != key {
		t.Fatalf("NormalizeKey = %q, %v; want %q", got, err, key)
	}
}
