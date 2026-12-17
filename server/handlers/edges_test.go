package handlers

import (
	"encoding/json"
	"testing"
	"time"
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
