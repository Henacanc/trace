// Package config reads the server's settings from environment variables.
package config

import (
	"fmt"
	"strings"
)

// Config holds every setting the server needs. Secrets are never logged.
type Config struct {
	Addr                string // ADDR, default ":8787"
	DatabaseURL         string // DATABASE_URL
	JWTSecret           []byte // JWT_SECRET, at least 32 bytes
	StripeSecretKey     string // STRIPE_SECRET_KEY
	StripeWebhookSecret string // STRIPE_WEBHOOK_SECRET
	StripePricePro      string // STRIPE_PRICE_PRO: the Price ID of the Pro subscription
	ResendAPIKey        string // RESEND_API_KEY
	EmailFrom           string // EMAIL_FROM, default "Trace <hello@usetrace.dev>"
	AdminSecret         string // ADMIN_SECRET, at least 24 characters
	LicenseSigningKey   string // LICENSE_SIGNING_KEY: base64 Ed25519 seed from `make keygen`
	SiteOrigin          string // SITE_ORIGIN: the only origin allowed by CORS, e.g. https://usetrace.dev
	SecureCookies       bool   // false only when SITE_ORIGIN is http://localhost…
	TrustProxy          bool   // TRUST_PROXY=true: take the client IP from X-Forwarded-For
}

// Load reads the configuration with getenv (os.Getenv in production).
// It reports every missing or invalid variable at once.
func Load(getenv func(string) string) (Config, error) {
	get := func(k string) string { return strings.TrimSpace(getenv(k)) }
	c := Config{
		Addr:                get("ADDR"),
		DatabaseURL:         get("DATABASE_URL"),
		JWTSecret:           []byte(get("JWT_SECRET")),
		StripeSecretKey:     get("STRIPE_SECRET_KEY"),
		StripeWebhookSecret: get("STRIPE_WEBHOOK_SECRET"),
		StripePricePro:      get("STRIPE_PRICE_PRO"),
		ResendAPIKey:        get("RESEND_API_KEY"),
		EmailFrom:           get("EMAIL_FROM"),
		AdminSecret:         get("ADMIN_SECRET"),
		LicenseSigningKey:   get("LICENSE_SIGNING_KEY"),
		SiteOrigin:          strings.TrimRight(get("SITE_ORIGIN"), "/"),
		TrustProxy:          get("TRUST_PROXY") == "true",
	}
	if c.Addr == "" {
		c.Addr = ":8787"
	}
	if c.EmailFrom == "" {
		c.EmailFrom = "Trace <hello@usetrace.dev>"
	}
	c.SecureCookies = !strings.HasPrefix(c.SiteOrigin, "http://localhost") &&
		!strings.HasPrefix(c.SiteOrigin, "http://127.0.0.1")

	var problems []string
	required := []struct {
		name string
		val  string
	}{
		{"DATABASE_URL", c.DatabaseURL}, {"JWT_SECRET", string(c.JWTSecret)},
		{"STRIPE_SECRET_KEY", c.StripeSecretKey}, {"STRIPE_WEBHOOK_SECRET", c.StripeWebhookSecret},
		{"STRIPE_PRICE_PRO", c.StripePricePro}, {"RESEND_API_KEY", c.ResendAPIKey},
		{"ADMIN_SECRET", c.AdminSecret}, {"LICENSE_SIGNING_KEY", c.LicenseSigningKey},
		{"SITE_ORIGIN", c.SiteOrigin},
	}
	for _, r := range required {
		if r.val == "" {
			problems = append(problems, r.name+" is not set")
		}
	}
	if n := len(c.JWTSecret); n > 0 && n < 32 {
		problems = append(problems, "JWT_SECRET must be at least 32 characters")
	}
	if n := len(c.AdminSecret); n > 0 && n < 24 {
		problems = append(problems, "ADMIN_SECRET must be at least 24 characters")
	}
	if len(problems) > 0 {
		return Config{}, fmt.Errorf("config: %s", strings.Join(problems, "; "))
	}
	return c, nil
}
