package handlers

import (
	"bytes"
	"context"
	"encoding/json"
	"errors"
	"net/http"
	"net/http/httptest"
	"strings"
	"sync"
	"testing"
	"time"

	"trace-server/billing"
	"trace-server/config"
	"trace-server/db"
	"trace-server/db/dbtest"
	"trace-server/middleware"
	"trace-server/models"
)

// testSeed is a fixed Ed25519 seed (32 bytes of 7), base64.
const testSeed = "BwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwc="

type fakePay struct {
	mu       sync.Mutex
	checkout *billing.Checkout
	portal   [2]string // customer, return URL
	fail     bool
}

func (f *fakePay) CheckoutURL(_ context.Context, c billing.Checkout) (string, error) {
	f.mu.Lock()
	defer f.mu.Unlock()
	if f.fail {
		return "", errors.New("stripe down")
	}
	f.checkout = &c
	return "https://checkout.stripe.test/c/1", nil
}

func (f *fakePay) PortalURL(_ context.Context, customer, ret string) (string, error) {
	f.mu.Lock()
	defer f.mu.Unlock()
	if f.fail {
		return "", errors.New("stripe down")
	}
	f.portal = [2]string{customer, ret}
	return "https://billing.stripe.test/p/1", nil
}

type fakeMail struct {
	mu       sync.Mutex
	codes    map[string]string // email -> last code
	licenses map[string]string // email -> last key
	fail     bool
}

func (f *fakeMail) SendCode(_ context.Context, to, code string) error {
	f.mu.Lock()
	defer f.mu.Unlock()
	if f.fail {
		return errors.New("resend down")
	}
	f.codes[to] = code
	return nil
}

func (f *fakeMail) SendLicense(_ context.Context, to, key string) error {
	f.mu.Lock()
	defer f.mu.Unlock()
	if f.fail {
		return errors.New("resend down")
	}
	f.licenses[to] = key
	return nil
}

type env struct {
	t     *testing.T
	srv   *Server
	h     http.Handler
	mail  *fakeMail
	pay   *fakePay
	store *db.Store
	now   time.Time
}

func newEnv(t *testing.T) *env {
	t.Helper()
	e := &env{t: t, now: time.Date(2026, 12, 17, 12, 0, 0, 0, time.UTC)}
	e.mail = &fakeMail{codes: map[string]string{}, licenses: map[string]string{}}
	e.pay = &fakePay{}
	e.store = db.NewStore(dbtest.New(t))
	cfg := config.Config{
		JWTSecret:           []byte(strings.Repeat("s", 32)),
		AdminSecret:         strings.Repeat("a", 24),
		SiteOrigin:          "http://localhost:8080",
		StripePricePro:      "price_pro",
		StripeWebhookSecret: "whsec_test",
	}
	signer, err := models.NewSigner(testSeed)
	if err != nil {
		t.Fatal(err)
	}
	e.srv = &Server{
		Store:  e.store,
		Tokens: middleware.Tokens{Secret: cfg.JWTSecret},
		Mail:   e.mail,
		Pay:    e.pay,
		Signer: signer,
		Cfg:    cfg,
		Now:    func() time.Time { return e.now },
	}
	e.h = e.srv.Routes()
	return e
}

type resp struct {
	*httptest.ResponseRecorder
	body map[string]any
}

// do sends a request. body may be a string (sent raw) or any value (sent as JSON).
func (e *env) do(method, path string, body any, headers ...string) resp {
	e.t.Helper()
	var buf bytes.Buffer
	switch b := body.(type) {
	case nil:
	case string:
		buf.WriteString(b)
	default:
		json.NewEncoder(&buf).Encode(b) //nolint:errcheck
	}
	r := httptest.NewRequest(method, path, &buf)
	r.Header.Set("Content-Type", "application/json")
	for i := 0; i+1 < len(headers); i += 2 {
		r.Header.Set(headers[i], headers[i+1])
	}
	w := httptest.NewRecorder()
	e.h.ServeHTTP(w, r)
	out := resp{ResponseRecorder: w, body: map[string]any{}}
	json.Unmarshal(w.Body.Bytes(), &out.body) //nolint:errcheck
	return out
}

func (r resp) cookie() *http.Cookie {
	for _, c := range r.Result().Cookies() {
		if c.Name == middleware.CookieName {
			return c
		}
	}
	return nil
}

func (r resp) want(t *testing.T, status int) resp {
	t.Helper()
	if r.Code != status {
		t.Fatalf("want %d, got %d: %s", status, r.Code, r.Body)
	}
	if status >= 400 {
		if msg, _ := r.body["error"].(string); msg == "" {
			t.Fatalf("errors must carry {\"error\": message}, got %s", r.Body)
		}
	}
	return r
}

// signIn runs signup + verify for email and returns the bearer token.
func (e *env) signIn(email string) string {
	e.t.Helper()
	e.do("POST", "/auth/signup", map[string]any{"email": email}).want(e.t, 200)
	r := e.do("POST", "/auth/verify", map[string]any{"email": email, "code": e.mail.codes[strings.ToLower(email)], "want_token": true}).want(e.t, 200)
	tok, _ := r.body["token"].(string)
	if tok == "" {
		e.t.Fatalf("no token: %s", r.Body)
	}
	return tok
}
