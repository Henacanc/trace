package handlers

import (
	"strings"
	"testing"
	"time"

	"trace-server/models"
)

// proUser signs a user in, pays through the webhook, and returns token and emailed key.
func (e *env) proUser(email string) (string, string) {
	e.t.Helper()
	tok := e.signIn(email)
	obj := checkoutObject(e.userID(tok))
	obj["customer"], obj["subscription"] = "cus_"+email, "sub_"+email
	e.webhook("evt_"+email, "checkout.session.completed", e.now, obj, "whsec_test").want(e.t, 200)
	key := e.mail.licenses[email]
	if key == "" {
		e.t.Fatal("no key emailed")
	}
	return tok, key
}

func forgedKey(t *testing.T) string {
	other, err := models.NewSigner("CAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAg=")
	if err != nil {
		t.Fatal(err)
	}
	return other.Sign(models.KeyPayload{Plan: models.PlanPro, IssuedAt: time.Now()})
}

func TestActivate(t *testing.T) {
	e := newEnv(t)
	_, key := e.proUser("a@example.com")
	messy := "  " + strings.ToLower(strings.ReplaceAll(key, "-", " - ")) + "\n"
	r := e.do("POST", "/license/activate", map[string]any{"license_key": messy}).want(t, 200)
	if r.body["plan"] != "pro" || r.body["email"] != "a@example.com" || r.body["activated_at"] == nil {
		t.Fatalf("activate: %s", r.Body)
	}
	if strings.Contains(r.Body.String(), key) {
		t.Fatal("the key must not be echoed back")
	}
	for _, bad := range []string{"", "TRACE-NOPE", forgedKey(t)} {
		e.do("POST", "/license/activate", map[string]any{"license_key": bad}).want(t, 400)
	}
}

func TestValidate(t *testing.T) {
	e := newEnv(t)
	tok, key := e.proUser("a@example.com")
	check := func(k string) map[string]any {
		t.Helper()
		return e.do("GET", "/license/validate", nil, "X-License-Key", k).want(t, 200).body
	}
	if b := check(key); b["valid"] != true || b["plan"] != "pro" {
		t.Fatalf("valid key: %v", b)
	}
	if b := check(forgedKey(t)); b["valid"] != false || b["reason"] != "invalid" {
		t.Fatalf("forged key: %v", b)
	}
	// Keys never go in URLs: proxies log them.
	e.do("GET", "/license/validate?key="+key, nil).want(t, 400)
	e.do("GET", "/license/validate", nil).want(t, 400)

	// Subscription ends: the key stays signed but is no longer valid.
	end := e.now.Add(time.Hour)
	sub := subObject("canceled", end.Unix())
	sub["id"], sub["customer"] = "sub_a@example.com", "cus_a@example.com"
	e.webhook("evt_end", "customer.subscription.deleted", e.now.Add(time.Minute), sub, "whsec_test").want(t, 200)
	if b := check(key); b["valid"] != false || b["reason"] != "expired" {
		t.Fatalf("after cancel: %v", b)
	}
	e.do("POST", "/license/activate", map[string]any{"license_key": key}).want(t, 403)
	_ = tok
}

func TestOwnerRevokeSendsReplacement(t *testing.T) {
	e := newEnv(t)
	tok, key := e.proUser("a@example.com")
	other, _ := e.proUser("b@example.com")

	e.do("POST", "/license/revoke", map[string]any{"license_key": key}).want(t, 401)
	e.do("POST", "/license/revoke", map[string]any{"license_key": key}, "Authorization", "Bearer "+other).want(t, 404)

	r := e.do("POST", "/license/revoke", map[string]any{"license_key": key}, "Authorization", "Bearer "+tok).want(t, 200)
	if r.body["revoked"] != true || r.body["replacement_sent"] != true {
		t.Fatalf("revoke: %s", r.Body)
	}
	fresh := e.mail.licenses["a@example.com"]
	if fresh == key {
		t.Fatal("a new key should have been emailed")
	}
	if b := e.do("GET", "/license/validate", nil, "X-License-Key", key).want(t, 200).body; b["valid"] != false || b["reason"] != "revoked" {
		t.Fatalf("old key: %v", b)
	}
	if b := e.do("GET", "/license/validate", nil, "X-License-Key", fresh).want(t, 200).body; b["valid"] != true {
		t.Fatalf("new key: %v", b)
	}
	e.do("POST", "/license/activate", map[string]any{"license_key": key}).want(t, 403)

	// Revoking an already-revoked key does not mint another.
	r = e.do("POST", "/license/revoke", map[string]any{"license_key": key}, "Authorization", "Bearer "+tok).want(t, 200)
	if r.body["replacement_sent"] != false || e.mail.licenses["a@example.com"] != fresh {
		t.Fatalf("second revoke: %s", r.Body)
	}
}
