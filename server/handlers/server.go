// Package handlers holds the HTTP API: auth, billing, licenses and admin.
package handlers

import (
	"context"
	"net/http"
	"time"

	"github.com/go-chi/chi/v5"

	"trace-server/billing"
	"trace-server/config"
	"trace-server/db"
	"trace-server/httpx"
	"trace-server/middleware"
	"trace-server/models"
)

// Mailer sends the server's emails.
type Mailer interface {
	SendCode(ctx context.Context, to, code string) error
	SendLicense(ctx context.Context, to, key string) error
}

// Payments starts Stripe Checkout and portal sessions.
type Payments interface {
	StartCheckout(ctx context.Context, c billing.Checkout) (billing.Session, error)
	CheckoutStatus(ctx context.Context, sessionID string) (string, error)
	CancelAndRefund(ctx context.Context, subID string) error
	PortalURL(ctx context.Context, customerID, returnURL string) (string, error)
	Subscription(ctx context.Context, id string) (billing.Sub, error)
}

// Server carries everything the handlers need.
type Server struct {
	Store  *db.Store
	Tokens middleware.Tokens
	Mail   Mailer
	Pay    Payments
	Signer *models.Signer
	// AuthLimit caps /auth/* per IP; nil means 20 a minute.
	AuthLimit *middleware.RateLimit
	// APILimit caps /billing (not the webhook), /license and /admin per IP; nil means 60 a minute.
	APILimit *middleware.RateLimit
	Cfg      config.Config
	Now      func() time.Time // nil means time.Now
}

func (s *Server) now() time.Time {
	if s.Now != nil {
		return s.Now()
	}
	return time.Now()
}

// Routes returns the API router.
func (s *Server) Routes() http.Handler {
	r := chi.NewRouter()
	r.Use(middleware.Recover, middleware.Log, middleware.SecurityHeaders, middleware.CORS(s.Cfg.SiteOrigin), middleware.RequireJSON)
	r.NotFound(func(w http.ResponseWriter, r *http.Request) { httpx.Error(w, http.StatusNotFound, "Not found.") })
	r.MethodNotAllowed(func(w http.ResponseWriter, r *http.Request) {
		httpx.Error(w, http.StatusMethodNotAllowed, "Method not allowed.")
	})
	user := middleware.RequireUser(s.Tokens, s.Store)
	limit := s.AuthLimit
	if limit == nil {
		limit = middleware.NewRateLimit(20, time.Minute, s.Cfg.TrustProxy)
	}
	api := s.APILimit
	if api == nil {
		api = middleware.NewRateLimit(60, time.Minute, s.Cfg.TrustProxy)
	}

	r.Get("/healthz", s.Health)
	r.Route("/auth", func(r chi.Router) {
		r.Use(limit.Handler)
		r.Post("/signup", s.Signup)
		r.Post("/verify", s.Verify)
		r.Post("/logout", s.Logout)
		r.With(user).Get("/me", s.Me)
		r.With(user).Post("/refresh", s.Refresh)
		r.With(user).Post("/logout-all", s.LogoutAll)
	})
	r.Route("/billing", func(r chi.Router) {
		r.With(api.Handler, user).Post("/checkout", s.Checkout)
		r.With(api.Handler, user).Post("/portal", s.Portal)
		r.Post("/webhook", s.Webhook)
	})
	r.Route("/license", func(r chi.Router) {
		r.Use(api.Handler)
		r.Post("/activate", s.Activate)
		r.Get("/validate", s.Validate)
		r.With(user).Post("/revoke", s.Revoke)
	})
	r.Route("/admin", func(r chi.Router) {
		r.Use(api.Handler)
		r.Use(middleware.RequireAdmin(s.Cfg.AdminSecret))
		r.Get("/users", s.AdminUsers)
		r.Get("/stats", s.AdminStats)
		r.Post("/users/{id}/plan", s.AdminSetPlan)
		r.Post("/license/revoke", s.AdminRevoke)
		r.Get("/licenses", s.AdminLicenses)
		r.Get("/signups", s.AdminSignups)
	})
	return r
}

// Health answers 200 when the database is reachable.
func (s *Server) Health(w http.ResponseWriter, r *http.Request) {
	ctx, cancel := context.WithTimeout(r.Context(), 2*time.Second)
	defer cancel()
	if err := s.Store.Pool().Ping(ctx); err != nil {
		httpx.LogError("health", err)
		httpx.Error(w, http.StatusServiceUnavailable, "Database unreachable.")
		return
	}
	httpx.JSON(w, http.StatusOK, map[string]bool{"ok": true})
}
