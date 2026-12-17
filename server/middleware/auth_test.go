package middleware

import (
	"context"
	"encoding/base64"
	"encoding/json"
	"errors"
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"
	"time"

	"github.com/golang-jwt/jwt/v5"

	"trace-server/models"
)

var secret = []byte(strings.Repeat("k", 32))

type fakeSessions map[string]models.User // jti -> user

func (f fakeSessions) SessionUser(_ context.Context, jti, userID string) (models.User, error) {
	u, ok := f[jti]
	if !ok || u.ID != userID {
		return models.User{}, ErrNoSession
	}
	return u, nil
}

func protected(tokens Tokens, s Sessions) http.Handler {
	return RequireUser(tokens, s)(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		u, jti, ok := UserFrom(r.Context())
		if !ok {
			t := "no user in context"
			http.Error(w, t, 500)
			return
		}
		w.Write([]byte(u.Email + " " + jti)) //nolint:errcheck
	}))
}

func call(h http.Handler, mod func(*http.Request)) *httptest.ResponseRecorder {
	r := httptest.NewRequest("GET", "/auth/me", nil)
	if mod != nil {
		mod(r)
	}
	w := httptest.NewRecorder()
	h.ServeHTTP(w, r)
	return w
}

func TestBearerAndCookieBothWork(t *testing.T) {
	tokens := Tokens{Secret: secret}
	tok, exp, err := tokens.Issue(models.User{ID: "u1", Email: "a@b.c", Plan: models.PlanPro}, "j1")
	if err != nil {
		t.Fatal(err)
	}
	if d := time.Until(exp); d < 29*24*time.Hour || d > 31*24*time.Hour {
		t.Fatalf("session should last 30 days, got %v", d)
	}
	h := protected(tokens, fakeSessions{"j1": {ID: "u1", Email: "a@b.c"}})

	w := call(h, func(r *http.Request) { r.Header.Set("Authorization", "Bearer "+tok) })
	if w.Code != 200 || w.Body.String() != "a@b.c j1" {
		t.Fatalf("bearer: %d %s", w.Code, w.Body)
	}
	w = call(h, func(r *http.Request) { r.AddCookie(&http.Cookie{Name: CookieName, Value: tok}) })
	if w.Code != 200 {
		t.Fatalf("cookie: %d %s", w.Code, w.Body)
	}
}

func TestRejectsMissingForgedExpiredAndRevoked(t *testing.T) {
	tokens := Tokens{Secret: secret}
	sessions := fakeSessions{"j1": {ID: "u1"}}
	h := protected(tokens, sessions)

	expect401 := func(name string, mod func(*http.Request)) {
		t.Helper()
		w := call(h, mod)
		var body map[string]string
		json.Unmarshal(w.Body.Bytes(), &body) //nolint:errcheck
		if w.Code != 401 || body["error"] == "" {
			t.Fatalf("%s: want 401 with an error message, got %d %s", name, w.Code, w.Body)
		}
	}
	expect401("no token", nil)
	expect401("garbage", func(r *http.Request) { r.Header.Set("Authorization", "Bearer abc") })

	forged, _, _ := Tokens{Secret: []byte(strings.Repeat("x", 32))}.Issue(models.User{ID: "u1"}, "j1")
	expect401("other secret", func(r *http.Request) { r.Header.Set("Authorization", "Bearer "+forged) })

	old := Tokens{Secret: secret, Now: func() time.Time { return time.Now().Add(-31 * 24 * time.Hour) }}
	expired, _, _ := old.Issue(models.User{ID: "u1"}, "j1")
	expect401("expired", func(r *http.Request) { r.Header.Set("Authorization", "Bearer "+expired) })

	revoked, _, _ := tokens.Issue(models.User{ID: "u1"}, "j-gone")
	expect401("session deleted", func(r *http.Request) { r.Header.Set("Authorization", "Bearer "+revoked) })

	none := jwt.NewWithClaims(jwt.SigningMethodNone, jwt.RegisteredClaims{Subject: "u1", ID: "j1", Issuer: issuer,
		ExpiresAt: jwt.NewNumericDate(time.Now().Add(time.Hour))})
	alg, _ := none.SignedString(jwt.UnsafeAllowNoneSignatureType)
	expect401("alg none", func(r *http.Request) { r.Header.Set("Authorization", "Bearer "+alg) })
}

type brokenSessions struct{}

func (brokenSessions) SessionUser(context.Context, string, string) (models.User, error) {
	return models.User{}, errors.New("db down")
}

func TestDatabaseErrorIs500NotSignedOut(t *testing.T) {
	tokens := Tokens{Secret: secret}
	tok, _, _ := tokens.Issue(models.User{ID: "u1", Email: "a@b.c", Plan: models.PlanPro}, "j1")
	w := call(protected(tokens, brokenSessions{}), func(r *http.Request) { r.Header.Set("Authorization", "Bearer "+tok) })
	if w.Code != 500 {
		t.Fatalf("want 500, got %d", w.Code)
	}
}

func TestAdminSecret(t *testing.T) {
	h := RequireAdmin(strings.Repeat("a", 24))(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) { w.WriteHeader(204) }))
	for _, c := range []struct {
		header string
		want   int
	}{{"", 401}, {"wrong", 401}, {strings.Repeat("a", 23), 401}, {strings.Repeat("a", 24), 204}} {
		w := call(h, func(r *http.Request) {
			if c.header != "" {
				r.Header.Set("X-Admin-Secret", c.header)
			}
		})
		if w.Code != c.want {
			t.Fatalf("header %q: want %d got %d", c.header, c.want, w.Code)
		}
	}
}

func TestSessionCookieIsHttpOnly(t *testing.T) {
	c := SessionCookie("tok", time.Now().Add(time.Hour), true)
	if !c.HttpOnly || !c.Secure || c.SameSite != http.SameSiteStrictMode || c.Path != "/" || c.Name != CookieName {
		t.Fatalf("cookie attributes wrong: %+v", c)
	}
	if cl := ClearCookie(true); cl.MaxAge >= 0 || cl.Name != CookieName || cl.SameSite != http.SameSiteStrictMode || !cl.HttpOnly {
		t.Fatalf("clear cookie should expire it: %+v", cl)
	}
}

func TestTokenCarriesEmailPlanAndUserID(t *testing.T) {
	tok, _, err := Tokens{Secret: secret}.Issue(models.User{ID: "u1", Email: "a@b.c", Plan: models.PlanPro}, "j1")
	if err != nil {
		t.Fatal(err)
	}
	parts := strings.Split(tok, ".")
	raw, err := base64.RawURLEncoding.DecodeString(parts[1])
	if err != nil {
		t.Fatal(err)
	}
	var c map[string]any
	json.Unmarshal(raw, &c) //nolint:errcheck
	if c["email"] != "a@b.c" || c["plan"] != "pro" || c["user_id"] != "u1" || c["sub"] != "u1" || c["jti"] != "j1" || c["iat"] == nil || c["exp"] == nil {
		t.Fatalf("claims %v", c)
	}
	var head map[string]any
	h, _ := base64.RawURLEncoding.DecodeString(parts[0])
	json.Unmarshal(h, &head) //nolint:errcheck
	if head["alg"] != "HS256" {
		t.Fatalf("alg %v", head["alg"])
	}
}

// tokenVector is checked byte for byte by the app (app/src/account.rs), which decodes
// the same claims. Change both together.
const tokenVector = "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJlbWFpbCI6ImFkYUBleGFtcGxlLmNvbSIsInBsYW4iOiJwcm8iLCJ1c2VyX2lkIjoiNmYxYzJkM2UtMDAwMC00MDAwLTgwMDAtMDAwMDAwMDAwMDAxIiwiaXNzIjoidHJhY2UiLCJzdWIiOiI2ZjFjMmQzZS0wMDAwLTQwMDAtODAwMC0wMDAwMDAwMDAwMDEiLCJleHAiOjE3Njg1OTIwMDAsImlhdCI6MTc2NjAwMDAwMCwianRpIjoiajEifQ.45YbW7x_UVPeTEB7dpixcmJ_sy4ujx6CR_65dD5JD5s"

func TestTokenVector(t *testing.T) {
	at := time.Unix(1_766_000_000, 0)
	tok, _, err := Tokens{Secret: secret, Now: func() time.Time { return at }}.Issue(
		models.User{ID: "6f1c2d3e-0000-4000-8000-000000000001", Email: "ada@example.com", Plan: models.PlanPro}, "j1")
	if err != nil {
		t.Fatal(err)
	}
	if tok != tokenVector {
		t.Fatalf("token format changed; update app/src/account.rs too:\n%s", tok)
	}
}

// Tokens that are well-formed but must never be accepted: algorithm confusion, missing
// or wrong registered claims. Each is signed with the real secret where a key applies.
func TestParseRejectsAlgorithmConfusionAndMissingClaims(t *testing.T) {
	now := time.Now()
	good := jwt.RegisteredClaims{Issuer: "trace", Subject: "u1", ID: "j1",
		IssuedAt: jwt.NewNumericDate(now), ExpiresAt: jwt.NewNumericDate(now.Add(time.Hour))}
	sign := func(m jwt.SigningMethod, c jwt.Claims, key any) string {
		s, err := jwt.NewWithClaims(m, c).SignedString(key)
		if err != nil {
			t.Fatal(err)
		}
		return s
	}
	noExp, wrongIss, noJTI, noSub := good, good, good, good
	noExp.ExpiresAt = nil
	wrongIss.Issuer = "someone-else"
	noJTI.ID = ""
	noSub.Subject = ""
	cases := map[string]string{
		"alg none":           sign(jwt.SigningMethodNone, good, jwt.UnsafeAllowNoneSignatureType),
		"HS384, same secret": sign(jwt.SigningMethodHS384, good, secret),
		"HS512, same secret": sign(jwt.SigningMethodHS512, good, secret),
		"no exp":             sign(jwt.SigningMethodHS256, noExp, secret),
		"wrong issuer":       sign(jwt.SigningMethodHS256, wrongIss, secret),
		"no jti":             sign(jwt.SigningMethodHS256, noJTI, secret),
		"no sub":             sign(jwt.SigningMethodHS256, noSub, secret),
		"garbage":            "a.b.c",
	}
	tokens := Tokens{Secret: secret}
	if _, _, err := tokens.Parse(sign(jwt.SigningMethodHS256, good, secret)); err != nil {
		t.Fatalf("control token rejected: %v", err)
	}
	for name, tok := range cases {
		if uid, _, err := tokens.Parse(tok); err == nil {
			t.Errorf("%s: accepted as %q", name, uid)
		}
	}
}

// A Tokens built without a usable secret (zero value, short key) must refuse to sign and
// to accept anything, instead of using an empty or guessable HMAC key.
func TestTokensRefuseAWeakSecret(t *testing.T) {
	for _, s := range [][]byte{nil, []byte(""), []byte("short")} {
		weak := Tokens{Secret: s}
		if tok, _, err := weak.Issue(models.User{ID: "u1"}, "j1"); err == nil {
			t.Errorf("secret %q: issued %q", s, tok)
		}
		forged, _ := jwt.NewWithClaims(jwt.SigningMethodHS256, jwt.RegisteredClaims{Issuer: "trace", Subject: "u1", ID: "j1",
			ExpiresAt: jwt.NewNumericDate(time.Now().Add(time.Hour))}).SignedString(s)
		if _, _, err := weak.Parse(forged); err == nil {
			t.Errorf("secret %q: accepted a token signed with it", s)
		}
	}
}
