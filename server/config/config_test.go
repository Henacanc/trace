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
	if c.Addr != ":8787" || c.EmailFrom != "Trace <hello@usetrace.dev>" || !c.SecureCookies || c.TrustProxy {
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
