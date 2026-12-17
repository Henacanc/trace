package middleware

import (
	"bytes"
	"log"
	"net/http"
	"net/http/httptest"
	"os"
	"strings"
	"testing"
	"time"
)

var ok = http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) { w.WriteHeader(200) })

func TestCORSOnlyForSiteOrigin(t *testing.T) {
	h := CORS("https://usetrace.dev")(ok)

	r := httptest.NewRequest("POST", "/auth/signup", nil)
	r.Header.Set("Origin", "https://usetrace.dev")
	w := httptest.NewRecorder()
	h.ServeHTTP(w, r)
	if w.Header().Get("Access-Control-Allow-Origin") != "https://usetrace.dev" || w.Header().Get("Access-Control-Allow-Credentials") != "true" {
		t.Fatalf("site origin: %v", w.Header())
	}
	if !strings.Contains(w.Header().Get("Vary"), "Origin") {
		t.Fatal("responses must Vary on Origin")
	}

	r = httptest.NewRequest("OPTIONS", "/auth/signup", nil)
	r.Header.Set("Origin", "https://usetrace.dev")
	r.Header.Set("Access-Control-Request-Method", "POST")
	w = httptest.NewRecorder()
	h.ServeHTTP(w, r)
	if w.Code != 204 || !strings.Contains(w.Header().Get("Access-Control-Allow-Headers"), "Content-Type") {
		t.Fatalf("preflight: %d %v", w.Code, w.Header())
	}

	r = httptest.NewRequest("POST", "/auth/signup", nil)
	r.Header.Set("Origin", "https://evil.example")
	w = httptest.NewRecorder()
	h.ServeHTTP(w, r)
	if w.Header().Get("Access-Control-Allow-Origin") != "" {
		t.Fatal("other origins get no CORS headers")
	}
}

func TestRateLimitPerIP(t *testing.T) {
	now := time.Unix(0, 0)
	rl := NewRateLimit(3, time.Minute, false)
	rl.now = func() time.Time { return now }
	h := rl.Handler(ok)
	hit := func(remote, xff string) int {
		r := httptest.NewRequest("POST", "/auth/signup", nil)
		r.RemoteAddr = remote
		if xff != "" {
			r.Header.Set("X-Forwarded-For", xff)
		}
		w := httptest.NewRecorder()
		h.ServeHTTP(w, r)
		if w.Code == 429 && w.Header().Get("Retry-After") == "" {
			t.Fatal("429 without Retry-After")
		}
		return w.Code
	}
	for i := 0; i < 3; i++ {
		if c := hit("1.1.1.1:5000", ""); c != 200 {
			t.Fatalf("request %d: %d", i, c)
		}
	}
	if hit("1.1.1.1:6000", "") != 429 {
		t.Fatal("4th request from the same IP (any port) should be limited")
	}
	if hit("2.2.2.2:5000", "") != 200 {
		t.Fatal("other IPs are not affected")
	}
	if hit("1.1.1.1:5000", "9.9.9.9") != 429 {
		t.Fatal("X-Forwarded-For must be ignored unless TRUST_PROXY")
	}
	now = now.Add(time.Minute + time.Second)
	if hit("1.1.1.1:5000", "") != 200 {
		t.Fatal("the window should reset")
	}
}

func TestClientIPBehindProxy(t *testing.T) {
	r := httptest.NewRequest("GET", "/", nil)
	r.RemoteAddr = "10.0.0.2:443"
	r.Header.Set("X-Forwarded-For", "6.6.6.6, 5.5.5.5")
	if got := ClientIP(r, true); got != "5.5.5.5" {
		t.Fatalf("trust proxy: want the entry our proxy appended (last), got %s", got)
	}
	if got := ClientIP(r, false); got != "10.0.0.2" {
		t.Fatalf("no proxy: got %s", got)
	}
}

func TestRateLimitForgetsOldIPs(t *testing.T) {
	now := time.Unix(0, 0)
	rl := NewRateLimit(3, time.Minute, false)
	rl.now = func() time.Time { return now }
	for i := 0; i < 100; i++ {
		rl.allow(strings.Repeat("x", i))
	}
	now = now.Add(2 * time.Minute)
	rl.allow("fresh")
	if n := rl.size(); n != 1 {
		t.Fatalf("stale entries should be swept, have %d", n)
	}
}

func TestLogNeverPrintsQuery(t *testing.T) {
	var buf bytes.Buffer
	log.SetOutput(&buf)
	defer log.SetOutput(os.Stderr)
	r := httptest.NewRequest("GET", "/license/validate?key=TRACE-SECRET", nil)
	Log(ok).ServeHTTP(httptest.NewRecorder(), r)
	out := buf.String()
	if !strings.Contains(out, "/license/validate") || strings.Contains(out, "SECRET") || !strings.Contains(out, "200") {
		t.Fatalf("log line %q", out)
	}
}

func TestRecoverTurnsPanicInto500(t *testing.T) {
	var buf bytes.Buffer
	log.SetOutput(&buf)
	defer log.SetOutput(os.Stderr)
	h := Recover(http.HandlerFunc(func(http.ResponseWriter, *http.Request) { panic("boom") }))
	w := httptest.NewRecorder()
	h.ServeHTTP(w, httptest.NewRequest("GET", "/", nil))
	if w.Code != 500 || !strings.Contains(w.Body.String(), "error") {
		t.Fatalf("%d %s", w.Code, w.Body)
	}
}

// Limits key on what one client can't cheaply multiply: an IPv6 /64 (one home or VM gets
// a whole /64) counts as one address; IPv4 stays per address.
func TestClientIPGroupsIPv6BySlash64(t *testing.T) {
	ip := func(remote string, xff ...string) string {
		r := httptest.NewRequest("GET", "/", nil)
		r.RemoteAddr = remote
		for _, v := range xff {
			r.Header.Add("X-Forwarded-For", v)
		}
		return ClientIP(r, len(xff) > 0)
	}
	a, b := ip("[2001:db8:1:2::1]:443"), ip("[2001:db8:1:2:ffff:ffff:ffff:ffff]:443")
	if a != b || a != "2001:db8:1:2::/64" {
		t.Fatalf("same /64 must share a key: %q vs %q", a, b)
	}
	if ip("[2001:db8:1:3::1]:443") == a {
		t.Fatal("different /64s must not share a key")
	}
	if got := ip("10.0.0.2:443", "2001:db8:9:9::5"); got != "2001:db8:9:9::/64" {
		t.Fatalf("via proxy: %q", got)
	}
	if got := ip("10.0.0.2:443", "[::ffff:5.5.5.5]"); got != "10.0.0.2" && got != "5.5.5.5" {
		t.Fatalf("mapped/odd forms: %q", got)
	}
	if got := ip("203.0.113.9:443"); got != "203.0.113.9" {
		t.Fatalf("IPv4: %q", got)
	}
}

// A proxy may add its own X-Forwarded-For header line instead of appending to the
// client's: the last value across all lines is still the one the proxy wrote.
func TestClientIPUsesTheLastForwardedLine(t *testing.T) {
	r := httptest.NewRequest("GET", "/", nil)
	r.RemoteAddr = "10.0.0.2:443"
	r.Header.Add("X-Forwarded-For", "6.6.6.6")
	r.Header.Add("X-Forwarded-For", "5.5.5.5")
	if got := ClientIP(r, true); got != "5.5.5.5" {
		t.Fatalf("got %s, want the proxy's 5.5.5.5", got)
	}
	r.Header.Set("X-Forwarded-For", "not-an-ip")
	if got := ClientIP(r, true); got != "10.0.0.2" {
		t.Fatalf("unparseable forwarded value must not become a free key: %s", got)
	}
}

func TestNewRateLimitRejectsNonsense(t *testing.T) {
	for _, c := range []struct {
		n int
		w time.Duration
	}{{0, time.Minute}, {-1, time.Minute}, {5, 0}, {5, -time.Second}} {
		func() {
			defer func() {
				if recover() == nil {
					t.Errorf("NewRateLimit(%d, %v) accepted", c.n, c.w)
				}
			}()
			NewRateLimit(c.n, c.w, false)
		}()
	}
}

// With TRUST_PROXY on, a client that reaches the server directly (the port is exposed, or
// a VM has a public address next to its proxy) writes its own X-Forwarded-For. Only a
// connection from loopback or a private network is a proxy whose header counts.
func TestClientIPIgnoresForwardedForFromThePublicInternet(t *testing.T) {
	r := httptest.NewRequest("GET", "/", nil)
	r.RemoteAddr = "203.0.113.7:51000"
	r.Header.Set("X-Forwarded-For", "1.2.3.4")
	if got := ClientIP(r, true); got != "203.0.113.7" {
		t.Fatalf("a direct client chose its own key: %s", got)
	}
	r.RemoteAddr = "127.0.0.1:51000"
	if got := ClientIP(r, true); got != "1.2.3.4" {
		t.Fatalf("local proxy: %s", got)
	}
	r.RemoteAddr = "[fd00::1]:51000"
	if got := ClientIP(r, true); got != "1.2.3.4" {
		t.Fatalf("private-network proxy: %s", got)
	}
}
