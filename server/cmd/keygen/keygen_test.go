package main

import (
	"bytes"
	"encoding/base64"
	"strings"
	"testing"
	"time"

	"trace-server/models"
)

func TestGeneratedPairSignsAndVerifies(t *testing.T) {
	var out bytes.Buffer
	if err := run(&out); err != nil {
		t.Fatal(err)
	}
	var seed, pub string
	for _, line := range strings.Split(out.String(), "\n") {
		if v, ok := strings.CutPrefix(line, "LICENSE_SIGNING_KEY="); ok {
			seed = v
		}
		if v, ok := strings.CutPrefix(line, "LICENSE_PUBLIC_KEY="); ok {
			pub = v
		}
	}
	s, err := models.NewSigner(seed)
	if err != nil {
		t.Fatalf("seed not usable: %v\n%s", err, out.String())
	}
	pubBytes, err := base64.StdEncoding.DecodeString(pub)
	if err != nil || !bytes.Equal(pubBytes, s.PublicKey()) {
		t.Fatalf("public key does not match the seed")
	}
	key := s.Sign(models.KeyPayload{Plan: models.PlanPro, IssuedAt: time.Now()})
	if _, err := models.ParseKey(key, pubBytes); err != nil {
		t.Fatal(err)
	}
	var again bytes.Buffer
	run(&again) //nolint:errcheck
	if again.String() == out.String() {
		t.Fatal("two runs gave the same key pair")
	}
}
