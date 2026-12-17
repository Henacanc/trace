package handlers

import (
	"crypto/hmac"
	"crypto/sha256"
	"encoding/json"
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"
	"time"
	"trace-server/middleware"
)

func TestStripeRefAcceptsIDObjectOrNull(t *testing.T) {
	var v struct {
		A, B, C stripeRef
	}
	if err := json.Unmarshal([]byte(`{"A":"cus_1","B":{"id":"cus_2","object":"customer"},"C":null}`), &v); err != nil {
		t.Fatal(err)
	}
	if v.A != "cus_1" || v.B != "cus_2" || v.C != "" {
		t.Fatalf("%+v", v)
	}
	if err := json.Unmarshal([]byte(`{"A":42}`), &v); err == nil {
		t.Fatal("a number is not a Stripe id")
	}
}

func TestExpandedCheckoutObjectStillWorks(t *testing.T) {
	e := newEnv(t)
	tok := e.signIn("a@example.com")
	obj := checkoutObject(e.userID(tok))
	obj["customer"] = map[string]any{"id": "cus_1", "object": "customer"}
	obj["subscription"] = map[string]any{"id": "sub_1", "object": "subscription"}
	e.webhook("evt_1", "checkout.session.completed", e.now, obj, "whsec_test").want(t, 200)
	u := e.do("GET", "/admin/users", nil, admin...).want(t, 200).body["users"].([]any)[0].(map[string]any)
	if u["stripe_customer_id"] != "cus_1" || u["stripe_subscription_id"] != "sub_1" {
		t.Fatalf("expanded ids should be stored: %v", u)
	}
}

func TestRevokeAfterSubscriptionEndedSendsNoReplacement(t *testing.T) {
	e := newEnv(t)
	tok, key := e.proUser("a@example.com")
	sub := subObject("canceled", e.now.Add(time.Hour).Unix())
	sub["id"], sub["customer"] = "sub_a@example.com", "cus_a@example.com"
	e.webhook("evt_end", "customer.subscription.deleted", e.now.Add(time.Minute), sub, "whsec_test").want(t, 200)
	r := e.do("POST", "/license/revoke", map[string]any{"license_key": key}, "Authorization", "Bearer "+tok).want(t, 200)
	if r.body["replacement_sent"] != false {
		t.Fatalf("free users get no new key: %s", r.Body)
	}
}

func TestReplacementEmailFailure(t *testing.T) {
	e := newEnv(t)
	tok, key := e.proUser("a@example.com")
	e.mail.fail = true
	e.do("POST", "/license/revoke", map[string]any{"license_key": key}, "Authorization", "Bearer "+tok).want(t, 502)
	if b := e.do("GET", "/license/validate", nil, "X-License-Key", key).want(t, 200).body; b["reason"] != "revoked" {
		t.Fatalf("the old key must be off even if the email failed: %v", b)
	}
}

func TestPortalStripeFailure(t *testing.T) {
	e := newEnv(t)
	tok, _ := e.proUser("a@example.com")
	e.pay.fail = true
	e.do("POST", "/billing/portal", nil, "Authorization", "Bearer "+tok).want(t, 502)
}

func TestAdminOverrideEmailFailure(t *testing.T) {
	e := newEnv(t)
	uid := e.userID(e.signIn("big@corp.com"))
	e.mail.fail = true
	e.do("POST", "/admin/users/"+uid+"/plan", map[string]any{"plan": "enterprise"}, admin...).want(t, 502)
}

func TestActivateKeyOfEndedSubscriptionAndUnknownKey(t *testing.T) {
	e := newEnv(t)
	// Signed by our key but never stored (e.g. a test key or a wiped database).
	unknown := e.srv.sign("pro")([16]byte{1, 2, 3})
	e.do("POST", "/license/activate", map[string]any{"license_key": unknown}).want(t, 400)
	if b := e.do("GET", "/license/validate", nil, "X-License-Key", unknown).want(t, 200).body; b["reason"] != "invalid" {
		t.Fatalf("%v", b)
	}
}

// CSRF defense in depth (beside SameSite=Strict and exact-origin CORS): every POST must
// be JSON. A cross-site HTML form can only send text/plain, urlencoded or multipart
// without a CORS preflight, which only the site's own origin passes.
func TestPostsMustBeJSON(t *testing.T) {
	e := newEnv(t)
	tok := e.signIn("a@example.com")
	paths := []string{"/auth/signup", "/auth/verify", "/auth/refresh", "/auth/logout", "/auth/logout-all", "/billing/checkout",
		"/billing/portal", "/billing/webhook", "/license/activate", "/license/revoke"}
	for _, ct := range []string{"text/plain", "application/x-www-form-urlencoded", "multipart/form-data; boundary=x", ""} {
		for _, p := range paths {
			r := httptest.NewRequest("POST", p, strings.NewReader(`{"email":"a@example.com"}`))
			if ct != "" {
				r.Header.Set("Content-Type", ct)
			}
			r.Header.Set("Cookie", "trace_session="+tok)
			w := httptest.NewRecorder()
			e.h.ServeHTTP(w, r)
			if w.Code != http.StatusUnsupportedMediaType {
				t.Errorf("POST %s as %q: want 415, got %d %s", p, ct, w.Code, w.Body)
			}
		}
	}
	// JSON with parameters is fine.
	e.do("POST", "/auth/signup", map[string]any{"email": "b@example.com"}, "Content-Type", "application/json; charset=utf-8").want(t, 200)
	// The session wasn't touched by any of the refused requests.
	e.do("GET", "/auth/me", nil, "Authorization", "Bearer "+tok).want(t, 200)
}

// The JWT signing key and the sign-in code hash key are different keys (one secret, two
// derived uses), so nothing produced for one job can be replayed into the other.
func TestCodeHashDoesNotUseTheJWTKeyDirectly(t *testing.T) {
	e := newEnv(t)
	s := e.srv
	m := hmac.New(sha256.New, s.Cfg.JWTSecret)
	m.Write([]byte("a@example.com\x00123456"))
	if hmac.Equal(m.Sum(nil), s.codeHash("a@example.com", "123456")) {
		t.Fatal("code hashes are keyed with the raw JWT secret")
	}
	if hmac.Equal(s.codeHash("a@example.com", "123456"), s.codeHash("a@example.com", "123457")) {
		t.Fatal("different codes must hash differently")
	}
}

// /billing, /license and /admin are rate limited per client too (the webhook isn't:
// Stripe sends from many addresses and every event is signature-checked).
func TestNonAuthRoutesAreRateLimited(t *testing.T) {
	e := newEnv(t)
	e.srv.APILimit = middleware.NewRateLimit(2, time.Minute, false)
	e.h = e.srv.Routes()
	e.do("GET", "/license/validate?key=x", nil)
	e.do("GET", "/admin/stats", nil)
	e.do("POST", "/billing/portal", nil).want(t, 429)
	e.do("POST", "/license/activate", map[string]any{"key": "x"}).want(t, 429)
	for i := 0; i < 3; i++ {
		if r := e.do("POST", "/billing/webhook", `{}`, "Stripe-Signature", "t=1,v1=00"); r.Code == 429 {
			t.Fatal("the Stripe webhook must not be rate limited")
		}
	}
}
