// Package config reads the server's settings from environment variables.
package config

import (
	"fmt"
	"net"
	"net/url"
	"strings"
)

// Config holds every setting the server needs. Secrets are never logged.
type Config struct {
	Addr                string // ADDR, default "127.0.0.1:8787" (behind a proxy on the same host)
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
	TrustProxy          bool   // TRUST_PROXY=true|1: take the client IP from X-Forwarded-For set by a proxy on loopback or a private network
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
	}
	trustProxy, trustErr := parseBool(get("TRUST_PROXY"))
	c.TrustProxy = trustProxy
	if c.Addr == "" {
		c.Addr = "127.0.0.1:8787"
	}
	if c.EmailFrom == "" {
		c.EmailFrom = "Trace <hello@usetrace.dev>"
	}
	secure, originErr := checkOrigin(c.SiteOrigin)
	c.SecureCookies = secure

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
	if c.SiteOrigin != "" && originErr != nil {
		problems = append(problems, originErr.Error())
	}
	if trustErr != nil {
		problems = append(problems, "TRUST_PROXY must be true or false")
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

// checkOrigin accepts SITE_ORIGIN as a bare origin (scheme://host[:port]): https, or plain
// http only for a loopback host (local development). It reports whether cookies must be
// Secure, which is everywhere but plain-http loopback.
func checkOrigin(origin string) (secure bool, err error) {
	bad := fmt.Errorf("SITE_ORIGIN must be an origin like https://usetrace.dev (http only for localhost)")
	u, perr := url.Parse(origin)
	if perr != nil || u.Host == "" || u.User != nil || u.Path != "" || u.RawQuery != "" || u.Fragment != "" {
		return true, bad
	}
	switch u.Scheme {
	case "https":
		return true, nil
	case "http":
		host := u.Hostname()
		if host == "localhost" || net.ParseIP(host) != nil && net.ParseIP(host).IsLoopback() {
			return false, nil
		}
	}
	return true, bad
}

// parseBool accepts true/1 and false/0 (any case), and empty as false. Anything else is an
// error: "yes" silently meaning false is how a proxy setting ends up off in production.
func parseBool(v string) (bool, error) {
	switch strings.ToLower(v) {
	case "", "false", "0":
		return false, nil
	case "true", "1":
		return true, nil
	}
	return false, fmt.Errorf("not a boolean: %q", v)
}
