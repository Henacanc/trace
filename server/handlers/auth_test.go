package handlers

import (
	"fmt"
	"net/http/httptest"
	"strconv"
	"sync"
	"trace-server/middleware"

	"context"
	"encoding/base64"
	"encoding/json"
	"regexp"
	"strings"
	"testing"
	"time"
)

func TestSignupEmailsASixDigitCodeAndStoresOnlyAHash(t *testing.T) {
	e := newEnv(t)
	e.do("POST", "/auth/signup", map[string]any{"email": "  Ana@Example.COM ", "intent": "signup"}).want(t, 200)
	code := e.mail.codes["ana@example.com"]
	if !regexp.MustCompile(`^\d{6}$`).MatchString(code) {
		t.Fatalf("code %q should be six digits, sent to the lower-cased address", code)
	}
	var hash []byte
	pool := e.store.Pool()
	if err := pool.QueryRow(context.Background(), `SELECT code_hash FROM codes WHERE email = 'ana@example.com'`).Scan(&hash); err != nil {
		t.Fatal(err)
	}
	if len(hash) != 32 || strings.Contains(string(hash), code) {
		t.Fatalf("stored value should be a 32-byte hash, got %x", hash)
	}
}

func TestSignupRejectsBadEmails(t *testing.T) {
	e := newEnv(t)
	for _, bad := range []string{"", "nope", "a@b", "Ana <ana@example.com>", "a b@example.com", strings.Repeat("a", 250) + "@x.io"} {
		e.do("POST", "/auth/signup", map[string]any{"email": bad}).want(t, 400)
	}
	e.do("POST", "/auth/signup", "not json").want(t, 400)
	e.do("POST", "/auth/signup", `{"email":"`+strings.Repeat("a", 70<<10)+`"}`).want(t, 413)
	if len(e.mail.codes) != 0 {
		t.Fatalf("no email should have been sent: %v", e.mail.codes)
	}
}

func TestSignupLimitsCodesPerEmail(t *testing.T) {
	e := newEnv(t)
	for i := 0; i < 3; i++ {
		e.do("POST", "/auth/signup", map[string]any{"email": "a@example.com"}).want(t, 200)
	}
	r := e.do("POST", "/auth/signup", map[string]any{"email": "a@example.com"}).want(t, 429)
	if r.Header().Get("Retry-After") == "" {
		t.Fatal("429 should say when to retry")
	}
	e.now = e.now.Add(11 * time.Minute)
	e.do("POST", "/auth/signup", map[string]any{"email": "a@example.com"}).want(t, 200)
}

func TestSignupCapsCodesPerEmailPerDay(t *testing.T) {
	e := newEnv(t)
	start := e.now
	for i := 0; i < 10; i++ {
		e.do("POST", "/auth/signup", map[string]any{"email": "a@example.com"}).want(t, 200)
		e.now = e.now.Add(11 * time.Minute)
	}
	r := e.do("POST", "/auth/signup", map[string]any{"email": "a@example.com"}).want(t, 429)
	if msg := r.body["error"].(string); !strings.Contains(msg, "10 codes") || !strings.Contains(msg, "today") {
		t.Fatalf("message: %s", msg)
	}
	wait := start.Add(24 * time.Hour).Sub(e.now)
	if got := r.Header().Get("Retry-After"); got != strconv.Itoa(int(wait.Seconds())) {
		t.Fatalf("Retry-After %q, want %d (when the first code is a day old)", got, int(wait.Seconds()))
	}
	e.now = start.Add(24 * time.Hour)
	e.do("POST", "/auth/signup", map[string]any{"email": "a@example.com"}).want(t, 200)
}

func TestSignupReportsMailFailure(t *testing.T) {
	e := newEnv(t)
	e.mail.fail = true
	e.do("POST", "/auth/signup", map[string]any{"email": "a@example.com"}).want(t, 502)
}

func TestWebsiteFlowUsesHttpOnlyCookie(t *testing.T) {
	e := newEnv(t)
	e.do("POST", "/auth/signup", map[string]any{"email": "a@example.com"}).want(t, 200)
	r := e.do("POST", "/auth/verify", map[string]any{"email": "A@example.com", "code": e.mail.codes["a@example.com"]}).want(t, 200)
	c := r.cookie()
	if c == nil || !c.HttpOnly || c.Value == "" {
		t.Fatalf("want an HttpOnly session cookie, got %+v", c)
	}
	if _, ok := r.body["token"]; ok {
		t.Fatal("the website must not get the token in the body")
	}
	user, _ := r.body["user"].(map[string]any)
	if user["email"] != "a@example.com" || user["plan"] != "free" || r.body["new_user"] != true {
		t.Fatalf("unexpected body %s", r.Body)
	}

	me := e.do("GET", "/auth/me", nil, "Cookie", c.Name+"="+c.Value).want(t, 200)
	if u, _ := me.body["user"].(map[string]any); u["email"] != "a@example.com" {
		t.Fatalf("/auth/me: %s", me.Body)
	}
	if strings.Contains(me.Body.String(), "stripe") {
		t.Fatalf("Stripe ids must not be exposed: %s", me.Body)
	}

	out := e.do("POST", "/auth/logout", nil, "Cookie", c.Name+"="+c.Value).want(t, 200)
	if oc := out.cookie(); oc == nil || oc.MaxAge >= 0 {
		t.Fatalf("logout should clear the cookie, got %+v", oc)
	}
	e.do("GET", "/auth/me", nil, "Cookie", c.Name+"="+c.Value).want(t, 401)
}

func TestAppFlowGetsBearerToken(t *testing.T) {
	e := newEnv(t)
	tok := e.signIn("dev@example.com")
	e.do("GET", "/auth/me", nil, "Authorization", "Bearer "+tok).want(t, 200)
	e.do("POST", "/auth/logout", nil, "Authorization", "Bearer "+tok).want(t, 200)
	e.do("GET", "/auth/me", nil, "Authorization", "Bearer "+tok).want(t, 401)
}

func TestSigningInAgainKeepsTheAccount(t *testing.T) {
	e := newEnv(t)
	first := e.signIn("a@example.com")
	e.now = e.now.Add(time.Minute)
	e.do("POST", "/auth/signup", map[string]any{"email": "a@example.com", "intent": "signin"}).want(t, 200)
	r := e.do("POST", "/auth/verify", map[string]any{"email": "a@example.com", "code": e.mail.codes["a@example.com"], "want_token": true}).want(t, 200)
	if r.body["new_user"] != false {
		t.Fatalf("second sign-in is not a new user: %s", r.Body)
	}
	a := e.do("GET", "/auth/me", nil, "Authorization", "Bearer "+first).want(t, 200)
	b := e.do("GET", "/auth/me", nil, "Authorization", "Bearer "+r.body["token"].(string)).want(t, 200)
	if a.body["user"].(map[string]any)["id"] != b.body["user"].(map[string]any)["id"] {
		t.Fatal("both sessions should belong to the same user")
	}
}

func TestVerifyWrongCodes(t *testing.T) {
	e := newEnv(t)
	e.do("POST", "/auth/signup", map[string]any{"email": "a@example.com"}).want(t, 200)
	good := e.mail.codes["a@example.com"]
	wrong := "000000"
	if good == wrong {
		wrong = "111111"
	}
	e.do("POST", "/auth/verify", map[string]any{"email": "a@example.com", "code": "12ab"}).want(t, 400)
	for i := 0; i < 4; i++ {
		e.do("POST", "/auth/verify", map[string]any{"email": "a@example.com", "code": wrong}).want(t, 400)
	}
	e.do("POST", "/auth/verify", map[string]any{"email": "a@example.com", "code": wrong}).want(t, 429)
	e.do("POST", "/auth/verify", map[string]any{"email": "a@example.com", "code": good}).want(t, 429)
	e.do("POST", "/auth/verify", map[string]any{"email": "never@example.com", "code": good}).want(t, 400)
}

func TestVerifyExpiredCode(t *testing.T) {
	e := newEnv(t)
	e.do("POST", "/auth/signup", map[string]any{"email": "a@example.com"}).want(t, 200)
	e.now = e.now.Add(10*time.Minute + time.Second)
	r := e.do("POST", "/auth/verify", map[string]any{"email": "a@example.com", "code": e.mail.codes["a@example.com"]}).want(t, 400)
	if !strings.Contains(r.body["error"].(string), "expired") {
		t.Fatalf("message should say the code expired: %s", r.Body)
	}
}

func TestLogoutWithoutSessionStillClearsCookie(t *testing.T) {
	e := newEnv(t)
	r := e.do("POST", "/auth/logout", nil).want(t, 200)
	if c := r.cookie(); c == nil || c.MaxAge >= 0 {
		t.Fatalf("want cleared cookie, got %+v", c)
	}
}

func claimsOf(t *testing.T, token string) map[string]any {
	t.Helper()
	parts := strings.Split(token, ".")
	if len(parts) != 3 {
		t.Fatalf("not a JWT: %q", token)
	}
	raw, err := base64.RawURLEncoding.DecodeString(parts[1])
	if err != nil {
		t.Fatal(err)
	}
	var c map[string]any
	json.Unmarshal(raw, &c) //nolint:errcheck
	return c
}

func TestRefreshCarriesTheCurrentPlanAndRotatesTheSession(t *testing.T) {
	e := newEnv(t)
	old := e.signIn("a@example.com")
	if c := claimsOf(t, old); c["plan"] != "free" || c["email"] != "a@example.com" {
		t.Fatalf("sign-in claims %v", c)
	}
	uid := e.userID(old)
	e.do("POST", "/admin/users/"+uid+"/plan", map[string]any{"plan": "pro"}, admin...).want(t, 200)

	r := e.do("POST", "/auth/refresh", nil, "Authorization", "Bearer "+old).want(t, 200)
	fresh, _ := r.body["token"].(string)
	if c := claimsOf(t, fresh); c["plan"] != "pro" || c["user_id"] != uid {
		t.Fatalf("refreshed claims %v", c)
	}
	if r.body["user"].(map[string]any)["plan"] != "pro" || r.body["expires_at"] == nil {
		t.Fatalf("body %s", r.Body)
	}
	e.do("GET", "/auth/me", nil, "Authorization", "Bearer "+old).want(t, 401)
	e.do("GET", "/auth/me", nil, "Authorization", "Bearer "+fresh).want(t, 200)
	e.do("POST", "/auth/refresh", nil, "Authorization", "Bearer "+old).want(t, 401)
	e.do("POST", "/auth/refresh", nil).want(t, 401)
}

func TestRefreshWithCookieNeverPutsTheTokenInTheBody(t *testing.T) {
	e := newEnv(t)
	e.do("POST", "/auth/signup", map[string]any{"email": "a@example.com"}).want(t, 200)
	c := e.do("POST", "/auth/verify", map[string]any{"email": "a@example.com", "code": e.mail.codes["a@example.com"]}).want(t, 200).cookie()
	r := e.do("POST", "/auth/refresh", nil, "Cookie", c.Name+"="+c.Value).want(t, 200)
	if _, has := r.body["token"]; has {
		t.Fatal("cookie sessions must not see the token")
	}
	if nc := r.cookie(); nc == nil || nc.Value == c.Value || !nc.HttpOnly {
		t.Fatalf("want a new HttpOnly cookie, got %+v", nc)
	}
}

// Session fixation: a session id the client brings (planted cookie, or the attacker's own
// valid session) never becomes the victim's session. Verify always mints a new one.
func TestVerifyNeverAdoptsTheSessionTheClientBrings(t *testing.T) {
	e := newEnv(t)
	attacker := e.signIn("mallory@example.com")
	for _, planted := range []string{"chosen-by-attacker", attacker} {
		e.do("POST", "/auth/signup", map[string]any{"email": "victim@example.com"})
		code := e.mail.codes["victim@example.com"]
		r := e.do("POST", "/auth/verify", map[string]any{"email": "victim@example.com", "code": code},
			"Cookie", "trace_session="+planted).want(t, 200)
		c := r.cookie()
		if c == nil || c.Value == planted || c.Value == "" {
			t.Fatalf("verify kept the client's session %q", planted)
		}
		if me := e.do("GET", "/auth/me", nil, "Cookie", "trace_session="+c.Value).want(t, 200); me.body["user"].(map[string]any)["email"] != "victim@example.com" {
			t.Fatalf("new cookie is not the victim's: %s", me.Body)
		}
	}
	// The attacker's own session still belongs to the attacker.
	me := e.do("GET", "/auth/me", nil, "Authorization", "Bearer "+attacker).want(t, 200)
	if me.body["user"].(map[string]any)["email"] != "mallory@example.com" {
		t.Fatalf("attacker session now resolves to %s", me.Body)
	}
}

// Two refreshes racing with the same token: only one may mint a new session.
func TestRefreshIsSingleUse(t *testing.T) {
	e := newEnv(t)
	old := e.signIn("a@example.com")
	var wg sync.WaitGroup
	codes := make([]int, 8)
	for i := range codes {
		wg.Add(1)
		go func(i int) {
			defer wg.Done()
			req := httptest.NewRequest("POST", "/auth/refresh", nil)
			req.Header.Set("Authorization", "Bearer "+old)
			req.Header.Set("Content-Type", "application/json")
			rec := httptest.NewRecorder()
			e.h.ServeHTTP(rec, req)
			codes[i] = rec.Code
		}(i)
	}
	wg.Wait()
	ok := 0
	for _, c := range codes {
		if c == 200 {
			ok++
		}
	}
	var live int
	e.store.Pool().QueryRow(context.Background(), `SELECT count(*) FROM sessions`).Scan(&live) //nolint:errcheck
	if ok != 1 || live != 1 {
		t.Fatalf("%d refreshes succeeded (%v), %d sessions live; want 1 and 1", ok, codes, live)
	}
}

// Refreshing slides the 30-day expiry, but never past 90 days from the real sign-in.
func TestRefreshEndsNinetyDaysAfterSignIn(t *testing.T) {
	e := newEnv(t)
	tok := e.signIn("a@example.com")
	tok = e.do("POST", "/auth/refresh", nil, "Authorization", "Bearer "+tok).want(t, 200).body["token"].(string)
	e.store.Pool().Exec(context.Background(), `UPDATE sessions SET signed_in_at = signed_in_at - interval '91 days'`) //nolint:errcheck
	e.do("POST", "/auth/refresh", nil, "Authorization", "Bearer "+tok).want(t, 401)
}

func TestLogoutEverywhere(t *testing.T) {
	e := newEnv(t)
	a := e.signIn("a@example.com")
	b := e.signIn("a@example.com")
	other := e.signIn("z@example.com")
	e.do("POST", "/auth/logout-all", nil, "Authorization", "Bearer "+a).want(t, 200)
	e.do("GET", "/auth/me", nil, "Authorization", "Bearer "+a).want(t, 401)
	e.do("GET", "/auth/me", nil, "Authorization", "Bearer "+b).want(t, 401)
	e.do("GET", "/auth/me", nil, "Authorization", "Bearer "+other).want(t, 200)
	e.do("POST", "/auth/logout-all", nil).want(t, 401)
}

// The 90-day limit holds for every request, not only refresh: a session refreshed on
// day 89 doesn't live to day 119.
func TestSessionsEndNinetyDaysAfterSignIn(t *testing.T) {
	e := newEnv(t)
	tok := e.signIn("a@example.com")
	e.do("GET", "/auth/me", nil, "Authorization", "Bearer "+tok).want(t, 200)
	e.store.Pool().Exec(context.Background(), `UPDATE sessions SET signed_in_at = now() - interval '91 days'`) //nolint:errcheck
	e.do("GET", "/auth/me", nil, "Authorization", "Bearer "+tok).want(t, 401)
}

// "Sign out everywhere" racing a refresh must leave no live session either way round.
func TestLogoutAllWinsOverAConcurrentRefresh(t *testing.T) {
	e := newEnv(t)
	e.srv.AuthLimit = middleware.NewRateLimit(100000, time.Minute, false)
	e.h = e.srv.Routes()
	post := func(path, tok string) {
		req := httptest.NewRequest("POST", path, nil)
		req.Header.Set("Authorization", "Bearer "+tok)
		req.Header.Set("Content-Type", "application/json")
		e.h.ServeHTTP(httptest.NewRecorder(), req)
	}
	for i := 0; i < 30; i++ {
		mail := fmt.Sprintf("r%d@example.com", i)
		a, b := e.signIn(mail), e.signIn(mail)
		var wg sync.WaitGroup
		wg.Add(2)
		go func() { defer wg.Done(); post("/auth/refresh", a) }()
		go func() { defer wg.Done(); post("/auth/logout-all", b) }()
		wg.Wait()
		var live int
		e.store.Pool().QueryRow(context.Background(), `SELECT count(*) FROM sessions`).Scan(&live) //nolint:errcheck
		if live != 0 {
			t.Fatalf("round %d: %d sessions survived sign-out everywhere", i, live)
		}
	}
}
