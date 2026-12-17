package models

import (
	"crypto/ed25519"
	"encoding/base32"
	"encoding/base64"
	"encoding/binary"
	"errors"
	"fmt"
	"strings"
	"time"
)

// License key format
//
//	TRACE-XXXXXXXX-XXXXXXXX-…   (base32, groups of 8, no padding)
//
// The base32 body is 90 bytes:
//
//	[0]      format version (1)
//	[1:17]   license id (UUID bytes)
//	[17]     plan: 1 = pro, 2 = enterprise
//	[18:26]  issued at, Unix seconds, big-endian
//	[26:90]  Ed25519 signature over bytes [0:26]
//
// The app embeds the public key and checks keys offline; /license/validate adds the
// online check for revoked keys and cancelled plans.

const (
	keyVersion  = 1
	payloadLen  = 26
	keyBytesLen = payloadLen + ed25519.SignatureSize
	keyPrefix   = "TRACE-"
)

var b32 = base32.StdEncoding.WithPadding(base32.NoPadding)

// ErrBadKey covers every key that is malformed, tampered with or signed by someone else.
var ErrBadKey = errors.New("that license key isn't valid")

// KeyPayload is what a license key says about itself.
type KeyPayload struct {
	ID       [16]byte
	Plan     Plan
	IssuedAt time.Time
}

// Signer makes license keys with the server's private key.
type Signer struct{ priv ed25519.PrivateKey }

// NewSigner takes the base64 Ed25519 seed from LICENSE_SIGNING_KEY.
func NewSigner(seedB64 string) (*Signer, error) {
	seed, err := base64.StdEncoding.DecodeString(strings.TrimSpace(seedB64))
	if err != nil || len(seed) != ed25519.SeedSize {
		return nil, fmt.Errorf("LICENSE_SIGNING_KEY must be a base64 %d-byte Ed25519 seed (run `make keygen`)", ed25519.SeedSize)
	}
	return &Signer{priv: ed25519.NewKeyFromSeed(seed)}, nil
}

// PublicKey is the key the app embeds to check licenses offline.
func (s *Signer) PublicKey() ed25519.PublicKey { return s.priv.Public().(ed25519.PublicKey) }

// Sign returns the license key for p.
func (s *Signer) Sign(p KeyPayload) string {
	buf := make([]byte, payloadLen, keyBytesLen)
	buf[0] = keyVersion
	copy(buf[1:17], p.ID[:])
	buf[17] = planByte(p.Plan)
	binary.BigEndian.PutUint64(buf[18:26], uint64(p.IssuedAt.Unix()))
	buf = append(buf, ed25519.Sign(s.priv, buf[:payloadLen])...)

	return group8(b32.EncodeToString(buf))
}

// keyBody strips what people add when pasting (case, spaces, dashes, newlines) and
// returns the base32 body after the TRACE prefix.
func keyBody(key string) (string, bool) {
	k := strings.Map(func(r rune) rune {
		switch r {
		case '-', ' ', '\t', '\n', '\r':
			return -1
		}
		return r
	}, strings.ToUpper(key))
	const prefix = "TRACE"
	if !strings.HasPrefix(k, prefix) {
		return "", false
	}
	return k[len(prefix):], true
}

func group8(body string) string {
	var groups []string
	for len(body) > 8 {
		groups = append(groups, body[:8])
		body = body[8:]
	}
	return keyPrefix + strings.Join(append(groups, body), "-")
}

// ParseKey checks a key's signature with pub and returns what it says. It accepts the
// key the way people paste it: any case, with or without dashes and spaces.
func ParseKey(key string, pub ed25519.PublicKey) (KeyPayload, error) {
	_, p, err := NormalizeKey(key, pub)
	return p, err
}

// NormalizeKey checks a key and returns its canonical form (for database lookups)
// along with what it says.
func NormalizeKey(key string, pub ed25519.PublicKey) (string, KeyPayload, error) {
	body, ok := keyBody(key)
	if !ok {
		return "", KeyPayload{}, ErrBadKey
	}
	raw, err := b32.DecodeString(body)
	if err != nil || len(raw) != keyBytesLen || raw[0] != keyVersion {
		return "", KeyPayload{}, ErrBadKey
	}
	if !ed25519.Verify(pub, raw[:payloadLen], raw[payloadLen:]) {
		return "", KeyPayload{}, ErrBadKey
	}
	plan, ok := planFromByte(raw[17])
	if !ok {
		return "", KeyPayload{}, ErrBadKey
	}
	var p KeyPayload
	copy(p.ID[:], raw[1:17])
	p.Plan = plan
	p.IssuedAt = time.Unix(int64(binary.BigEndian.Uint64(raw[18:26])), 0).UTC()
	return group8(body), p, nil
}

func planByte(p Plan) byte {
	switch p {
	case PlanPro:
		return 1
	case PlanEnterprise:
		return 2
	}
	return 0
}

func planFromByte(b byte) (Plan, bool) {
	switch b {
	case 1:
		return PlanPro, true
	case 2:
		return PlanEnterprise, true
	}
	return "", false
}
