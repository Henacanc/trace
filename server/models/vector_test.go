package models

import (
	"encoding/base64"
	"testing"
	"time"
)

// The app (app/src/license.rs) checks these exact strings, so the two sides can't drift.
const (
	vectorSeed      = "BwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwc=" // 32 bytes of 7
	vectorPublicKey = "6kpsY+KcUgq+9VB7Ey7F+ZVHdq6+vnuSQh7qaRRG0iw="
	vectorProKey    = "TRACE-AEAACAQD-AQCQMBYI-BEFAWDAN-BYHQCAAA-AAAGSQYF-QDH7W4IP-ZGIMEYDN-SRPE7B4I-MQQJNLHG-QSMM25UM-OCSOUZDO-ACDV23YP-F32CNOK5-5XNVGU36-G5UUFVPB-5WLIJU5S-SLVCNTWR-R7NZTGIE"
	vectorEntKey    = "TRACE-AEAACAQD-AQCQMBYI-BEFAWDAN-BYHQEAAA-AAAGSQYF-QARIT5LA-RZM6OINY-QJ5HBQ2G-EAWILZ67-R3WUKBTA-J47OVA2E-FRGRQATF-CVSQACKR-2FVO53WK-KP4QNENO-47YMKCYW-FPZ7FVAJ-FOAH2LIK"
)

func TestCrossLanguageVector(t *testing.T) {
	s, err := NewSigner(vectorSeed)
	if err != nil {
		t.Fatal(err)
	}
	var id [16]byte
	for i := range id {
		id[i] = byte(i)
	}
	issued := time.Unix(1_766_000_000, 0)
	pub := base64.StdEncoding.EncodeToString(s.PublicKey())
	pro := s.Sign(KeyPayload{ID: id, Plan: PlanPro, IssuedAt: issued})
	ent := s.Sign(KeyPayload{ID: id, Plan: PlanEnterprise, IssuedAt: issued})
	if pub != vectorPublicKey || pro != vectorProKey || ent != vectorEntKey {
		t.Fatalf("format changed; update app/src/license.rs too:\npub %s\npro %s\nent %s", pub, pro, ent)
	}
}
