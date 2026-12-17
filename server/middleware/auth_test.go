package middleware

import (
	"context"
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
	tok, exp, err := tokens.Issue("u1", "j1")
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

	forged, _, _ := Tokens{Secret: []byte(strings.Repeat("x", 32))}.Issue("u1", "j1")
	expect401("other secret", func(r *http.Request) { r.Header.Set("Authorization", "Bearer "+forged) })

	old := Tokens{Secret: secret, Now: func() time.Time { return time.Now().Add(-31 * 24 * time.Hour) }}
	expired, _, _ := old.Issue("u1", "j1")
	expect401("expired", func(r *http.Request) { r.Header.Set("Authorization", "Bearer "+expired) })

	revoked, _, _ := tokens.Issue("u1", "j-gone")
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
	tok, _, _ := tokens.Issue("u1", "j1")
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
	if !c.HttpOnly || !c.Secure || c.SameSite != http.SameSiteLaxMode || c.Path != "/" || c.Name != CookieName {
		t.Fatalf("cookie attributes wrong: %+v", c)
	}
	if cl := ClearCookie(true); cl.MaxAge >= 0 || cl.Name != CookieName {
		t.Fatalf("clear cookie should expire it: %+v", cl)
	}
}
