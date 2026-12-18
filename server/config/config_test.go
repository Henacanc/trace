package config

import (
	"strings"
	"testing"
)

func env(m map[string]string) func(string) string { return func(k string) string { return m[k] } }

func full() map[string]string {
	return map[string]string{
		"DATABASE_URL":          "postgres://x",
		"JWT_SECRET":            strings.Repeat("s", 32),
		"STRIPE_SECRET_KEY":     "sk_test_x",
		"STRIPE_WEBHOOK_SECRET": "whsec_x",
		"STRIPE_PRICE_PRO":      "price_x",
		"RESEND_API_KEY":        "re_x",
		"ADMIN_SECRET":          strings.Repeat("a", 24),
		"LICENSE_SIGNING_KEY":   "MC4CAQAwBQYDK2VwBCIEIA==", // shape only; checked by models
		"SITE_ORIGIN":           "https://usetrace.dev",
	}
}

func TestLoadReadsEverythingAndDefaults(t *testing.T) {
	c, err := Load(env(full()))
	if err != nil {
		t.Fatal(err)
	}
	if c.Addr != "127.0.0.1:8787" || c.EmailFrom != "Trace <hello@usetrace.dev>" || !c.SecureCookies || c.TrustProxy {
		t.Fatalf("defaults wrong: %+v", c)
	}
	if c.StripePricePro != "price_x" || c.SiteOrigin != "https://usetrace.dev" {
		t.Fatalf("values not read: %+v", c)
	}
}

func TestLoadNamesEveryMissingVariable(t *testing.T) {
	_, err := Load(env(map[string]string{}))
	if err == nil {
		t.Fatal("expected an error")
	}
	for _, k := range []string{"DATABASE_URL", "JWT_SECRET", "STRIPE_SECRET_KEY", "STRIPE_WEBHOOK_SECRET", "STRIPE_PRICE_PRO", "RESEND_API_KEY", "ADMIN_SECRET", "LICENSE_SIGNING_KEY", "SITE_ORIGIN"} {
		if !strings.Contains(err.Error(), k) {
			t.Errorf("error does not name %s: %v", k, err)
		}
	}
}

func TestLoadRejectsShortSecrets(t *testing.T) {
	m := full()
	m["JWT_SECRET"] = "short"
	if _, err := Load(env(m)); err == nil || !strings.Contains(err.Error(), "JWT_SECRET") {
		t.Fatalf("short JWT_SECRET accepted: %v", err)
	}
	m = full()
	m["ADMIN_SECRET"] = "short"
	if _, err := Load(env(m)); err == nil || !strings.Contains(err.Error(), "ADMIN_SECRET") {
		t.Fatalf("short ADMIN_SECRET accepted: %v", err)
	}
}

func TestLocalhostOriginAllowsInsecureCookies(t *testing.T) {
	m := full()
	m["SITE_ORIGIN"] = "http://localhost:8080"
	c, err := Load(env(m))
	if err != nil {
		t.Fatal(err)
	}
	if c.SecureCookies {
		t.Fatal("cookies must not be Secure-only on http://localhost")
	}
}

func TestSiteOriginMustBeHTTPSExceptLoopback(t *testing.T) {
	for origin, secure := range map[string]bool{
		"https://usetrace.dev":  true,
		"http://localhost:8090": false,
		"http://localhost":      false,
		"http://127.0.0.1:8090": false,
		"http://[::1]:8090":     false,
	} {
		m := full()
		m["SITE_ORIGIN"] = origin
		c, err := Load(env(m))
		if err != nil || c.SecureCookies != secure {
			t.Errorf("%s: err=%v secure=%v, want secure=%v", origin, err, c.SecureCookies, secure)
		}
	}
	for _, origin := range []string{"http://usetrace.dev", "http://localhost.evil.com", "http://127.0.0.1.nip.io",
		"https://usetrace.dev/path", "usetrace.dev", "*", "https://user@usetrace.dev"} {
		m := full()
		m["SITE_ORIGIN"] = origin
		if _, err := Load(env(m)); err == nil {
			t.Errorf("SITE_ORIGIN=%q accepted", origin)
		}
	}
}

func TestTrustProxyMustBeABoolean(t *testing.T) {
	for v, want := range map[string]bool{"": false, "false": false, "0": false, "true": true, "1": true, "TRUE": true} {
		m := full()
		m["TRUST_PROXY"] = v
		c, err := Load(env(m))
		if err != nil || c.TrustProxy != want {
			t.Fatalf("TRUST_PROXY=%q: %v %v", v, c.TrustProxy, err)
		}
	}
	for _, v := range []string{"yes", "on", "tru", "proxy"} {
		m := full()
		m["TRUST_PROXY"] = v
		if _, err := Load(env(m)); err == nil || !strings.Contains(err.Error(), "TRUST_PROXY") {
			t.Fatalf("TRUST_PROXY=%q was accepted silently (%v)", v, err)
		}
	}
}

// L2: one value reused for two secrets means leaking one leaks both (e.g. the admin
// secret pasted as the JWT secret lets anyone holding admin forge sessions).
func TestLoadRefusesTheSameValueForTwoSecrets(t *testing.T) {
	shared := strings.Repeat("x", 40)
	pairs := [][2]string{
		{"JWT_SECRET", "ADMIN_SECRET"},
		{"STRIPE_SECRET_KEY", "RESEND_API_KEY"},
		{"STRIPE_WEBHOOK_SECRET", "JWT_SECRET"},
		{"LICENSE_SIGNING_KEY", "ADMIN_SECRET"},
	}
	for _, p := range pairs {
		m := full()
		m[p[0]], m[p[1]] = shared, shared
		_, err := Load(env(m))
		if err == nil {
			t.Fatalf("%s and %s share a value: want an error", p[0], p[1])
		}
		if !strings.Contains(err.Error(), p[0]) || !strings.Contains(err.Error(), p[1]) || strings.Contains(err.Error(), shared) {
			t.Fatalf("error must name both variables and never print the secret: %v", err)
		}
	}
	// Surrounding spaces don't make two values different.
	m := full()
	m["JWT_SECRET"], m["ADMIN_SECRET"] = shared, "  "+shared+"\n"
	if _, err := Load(env(m)); err == nil {
		t.Fatal("whitespace must not hide a reused secret")
	}
}

func TestLoadAcceptsDistinctSecrets(t *testing.T) {
	if _, err := Load(env(full())); err != nil {
		t.Fatal(err)
	}
}
