package handlers

import (
	"context"
	"strings"
	"testing"
)

func TestAuthIsRateLimitedPerIP(t *testing.T) {
	e := newEnv(t)
	for i := 0; i < 20; i++ {
		e.do("POST", "/auth/signup", map[string]any{"email": "bad"}).want(t, 400)
	}
	e.do("POST", "/auth/signup", map[string]any{"email": "bad"}).want(t, 429)
	// Other routes are not limited by the /auth budget.
	e.do("GET", "/license/validate", nil, "X-License-Key", "x").want(t, 200)
}

func TestCORSAndHeadersOnRealRoutes(t *testing.T) {
	e := newEnv(t)
	r := e.do("OPTIONS", "/auth/verify", nil, "Origin", "http://localhost:8080", "Access-Control-Request-Method", "POST")
	if r.Code != 204 || r.Header().Get("Access-Control-Allow-Origin") != "http://localhost:8080" {
		t.Fatalf("preflight %d %v", r.Code, r.Header())
	}
	// The admin panel sends its secret in a header, so the preflight must allow it.
	r = e.do("OPTIONS", "/admin/stats", nil, "Origin", "http://localhost:8080", "Access-Control-Request-Method", "GET",
		"Access-Control-Request-Headers", "x-admin-secret")
	if r.Code != 204 || !strings.Contains(r.Header().Get("Access-Control-Allow-Headers"), "X-Admin-Secret") {
		t.Fatalf("admin preflight %d %v", r.Code, r.Header())
	}
	r = e.do("POST", "/auth/signup", map[string]any{"email": "bad"}, "Origin", "http://localhost:8080")
	if r.Header().Get("Access-Control-Allow-Credentials") != "true" || r.Header().Get("X-Content-Type-Options") != "nosniff" {
		t.Fatalf("headers %v", r.Header())
	}
}

func TestHealthz(t *testing.T) {
	e := newEnv(t)
	e.do("GET", "/healthz", nil).want(t, 200)
	e.store.Pool().Close()
	e.do("GET", "/healthz", nil).want(t, 503)
}

func TestUnknownRouteIsJSON404(t *testing.T) {
	e := newEnv(t)
	e.do("GET", "/nope", nil).want(t, 404)
	e.do("GET", "/auth/signup", nil).want(t, 405)
	_ = context.Background()
}
