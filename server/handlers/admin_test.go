package handlers

import (
	"strings"
	"testing"
)

var admin = []string{"X-Admin-Secret", strings.Repeat("a", 24)}

func TestAdminNeedsSecret(t *testing.T) {
	e := newEnv(t)
	for _, c := range []struct{ method, path string }{
		{"GET", "/admin/users"}, {"GET", "/admin/stats"},
		{"POST", "/admin/users/x/plan"}, {"POST", "/admin/license/revoke"},
	} {
		e.do(c.method, c.path, map[string]any{}).want(t, 401)
		e.do(c.method, c.path, map[string]any{}, "X-Admin-Secret", "wrong").want(t, 401)
	}
	// A signed-in user is not an admin.
	tok := e.signIn("a@example.com")
	e.do("GET", "/admin/stats", nil, "Authorization", "Bearer "+tok).want(t, 401)
}

func TestAdminUsersAndStats(t *testing.T) {
	e := newEnv(t)
	e.signIn("free@example.com")
	e.proUser("pro@example.com")

	r := e.do("GET", "/admin/users?q=PRO&limit=10", nil, admin...).want(t, 200)
	users := r.body["users"].([]any)
	if r.body["total"] != float64(1) || len(users) != 1 {
		t.Fatalf("search: %s", r.Body)
	}
	u := users[0].(map[string]any)
	if u["email"] != "pro@example.com" || u["plan"] != "pro" || u["stripe_customer_id"] != "cus_pro@example.com" || u["live_licenses"] != float64(1) {
		t.Fatalf("admin user view: %v", u)
	}
	e.do("GET", "/admin/users?limit=0", nil, admin...).want(t, 400)
	e.do("GET", "/admin/users?limit=abc", nil, admin...).want(t, 400)
	e.do("GET", "/admin/users?offset=-1", nil, admin...).want(t, 400)

	s := e.do("GET", "/admin/stats", nil, admin...).want(t, 200).body
	users2 := s["users"].(map[string]any)
	if users2["total"] != float64(2) || users2["pro"] != float64(1) || users2["free"] != float64(1) || s["mrr_estimate_usd"] != float64(9) {
		t.Fatalf("stats: %v", s)
	}
}

func TestAdminPlanOverrideIssuesKey(t *testing.T) {
	e := newEnv(t)
	uid := e.userID(e.signIn("big@corp.com"))

	r := e.do("POST", "/admin/users/"+uid+"/plan", map[string]any{"plan": "enterprise"}, admin...).want(t, 200)
	if r.body["user"].(map[string]any)["plan"] != "enterprise" || r.body["license_sent"] != true {
		t.Fatalf("override: %s", r.Body)
	}
	key := e.mail.licenses["big@corp.com"]
	if b := e.do("GET", "/license/validate", nil, "X-License-Key", key).want(t, 200).body; b["valid"] != true || b["plan"] != "enterprise" {
		t.Fatalf("enterprise key: %v", b)
	}
	// Already has a live key: no second one.
	r = e.do("POST", "/admin/users/"+uid+"/plan", map[string]any{"plan": "pro"}, admin...).want(t, 200)
	if r.body["license_sent"] != false {
		t.Fatalf("second override: %s", r.Body)
	}
	e.do("POST", "/admin/users/"+uid+"/plan", map[string]any{"plan": "free"}, admin...).want(t, 200)
	if b := e.do("GET", "/license/validate", nil, "X-License-Key", key).want(t, 200).body; b["reason"] != "expired" {
		t.Fatalf("after downgrade: %v", b)
	}
	e.do("POST", "/admin/users/"+uid+"/plan", map[string]any{"plan": "team"}, admin...).want(t, 400)
	e.do("POST", "/admin/users/00000000-0000-0000-0000-000000000000/plan", map[string]any{"plan": "pro"}, admin...).want(t, 404)
}

func TestAdminRevokeAnyKey(t *testing.T) {
	e := newEnv(t)
	_, key := e.proUser("a@example.com")
	r := e.do("POST", "/admin/license/revoke", map[string]any{"license_key": key}, admin...).want(t, 200)
	if r.body["revoked"] != true || r.body["email"] != "a@example.com" || r.body["revoked_at"] == nil {
		t.Fatalf("admin revoke: %s", r.Body)
	}
	if e.mail.licenses["a@example.com"] != key {
		t.Fatal("an admin revoke (stolen key) must not email a replacement")
	}
	if b := e.do("GET", "/license/validate", nil, "X-License-Key", key).want(t, 200).body; b["reason"] != "revoked" {
		t.Fatalf("validate: %v", b)
	}
	e.do("POST", "/admin/license/revoke", map[string]any{"license_key": forgedKey(t)}, admin...).want(t, 404)
	e.do("POST", "/admin/license/revoke", map[string]any{"license_key": ""}, admin...).want(t, 404)
}
