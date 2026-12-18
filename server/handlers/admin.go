package handlers

import (
	"errors"
	"net/http"
	"strconv"
	"time"

	"github.com/go-chi/chi/v5"

	"trace-server/db"
	"trace-server/httpx"
	"trace-server/models"
)

// proPriceUSD is the Pro price, for the MRR estimate.
const proPriceUSD = 9

func adminUser(a db.AdminUser) map[string]any {
	return map[string]any{
		"id": a.ID, "email": a.Email, "plan": a.Plan, "plan_renews_at": a.PlanRenewsAt, "created_at": a.CreatedAt,
		"stripe_customer_id": a.StripeCustomerID, "stripe_subscription_id": a.StripeSubscriptionID,
		"live_licenses": a.LiveLicenses, "last_sign_in_at": a.LastSignInAt,
	}
}

func intParam(r *http.Request, name string, def, min, max int) (int, bool) {
	raw := r.URL.Query().Get(name)
	if raw == "" {
		return def, true
	}
	n, err := strconv.Atoi(raw)
	return n, err == nil && n >= min && n <= max
}

// AdminUsers lists users, newest first: ?q=<email part>&limit=1..200&offset=.
func (s *Server) AdminUsers(w http.ResponseWriter, r *http.Request) {
	limit, ok1 := intParam(r, "limit", 50, 1, 200)
	offset, ok2 := intParam(r, "offset", 0, 0, 1<<31-1)
	if !ok1 || !ok2 {
		httpx.Error(w, http.StatusBadRequest, "limit must be 1-200 and offset 0 or more.")
		return
	}
	users, total, err := s.Store.ListUsers(r.Context(), r.URL.Query().Get("q"), limit, offset)
	if err != nil {
		httpx.Internal(w, "list users", err)
		return
	}
	out := make([]map[string]any, len(users))
	for i, u := range users {
		out[i] = adminUser(u)
	}
	httpx.JSON(w, http.StatusOK, map[string]any{"users": out, "total": total, "limit": limit, "offset": offset})
}

// AdminStats returns user and license counts and an MRR estimate (Pro users × price;
// it ignores discounts and unpaid invoices, so Stripe stays the source of truth).
func (s *Server) AdminStats(w http.ResponseWriter, r *http.Request) {
	st, err := s.Store.Stats(r.Context())
	if err != nil {
		httpx.Internal(w, "stats", err)
		return
	}
	httpx.JSON(w, http.StatusOK, map[string]any{
		"users":            map[string]int{"total": st.Users, "free": st.Free, "pro": st.Pro, "enterprise": st.Enterprise},
		"signups_7d":       st.Signups7d,
		"signups_today":    st.SignupsToday,
		"licenses":         map[string]int{"live": st.LicensesLive, "revoked": st.LicensesRevoked},
		"mrr_estimate_usd": st.Pro * proPriceUSD,
		"generated_at":     s.now().UTC().Format(time.RFC3339),
	})
}

// AdminSetPlan overrides a plan. Moving someone onto a paid plan without a live key
// mints one and emails it (how Enterprise customers get theirs). Note: while a Stripe
// subscription is active, its next event sets Pro/Free again.
func (s *Server) AdminSetPlan(w http.ResponseWriter, r *http.Request) {
	var in struct {
		Plan string `json:"plan"`
	}
	if !httpx.Decode(w, r, &in) {
		return
	}
	plan, ok := models.ParsePlan(in.Plan)
	if !ok {
		httpx.Error(w, http.StatusBadRequest, `plan must be "free", "pro" or "enterprise".`)
		return
	}
	user, err := s.Store.SetPlan(r.Context(), chi.URLParam(r, "id"), plan)
	if errors.Is(err, db.ErrUnknownUser) {
		httpx.Error(w, http.StatusNotFound, "No user with that id.")
		return
	}
	if err != nil {
		httpx.Internal(w, "set plan", err)
		return
	}
	sent := false
	if plan != models.PlanFree {
		live, err := s.Store.HasLiveLicense(r.Context(), user.ID)
		if err != nil {
			httpx.Internal(w, "has license", err)
			return
		}
		if !live {
			key, err := s.Store.IssueLicense(r.Context(), user.ID, plan, s.sign(plan))
			if err != nil {
				httpx.Internal(w, "issue license", err)
				return
			}
			if err := s.Mail.SendLicense(r.Context(), user.Email, key); err != nil {
				httpx.LogError("send license", err)
				httpx.Error(w, http.StatusBadGateway, "Plan changed and a key was made, but the email failed. Revoke it and set the plan again to resend.")
				return
			}
			sent = true
		}
	}
	httpx.JSON(w, http.StatusOK, map[string]any{"user": user, "license_sent": sent})
}

// AdminRevoke turns off any key (a stolen one, say), given either its license_id (what the
// admin panel sends, since it never holds full keys) or the license_key. No replacement
// is sent.
func (s *Server) AdminRevoke(w http.ResponseWriter, r *http.Request) {
	var in struct {
		LicenseID  string `json:"license_id"`
		LicenseKey string `json:"license_key"`
	}
	if !httpx.Decode(w, r, &in) {
		return
	}
	if in.LicenseID != "" && in.LicenseKey != "" {
		httpx.Error(w, http.StatusBadRequest, "Send license_id or license_key, not both.")
		return
	}
	notFound := func() { httpx.Error(w, http.StatusNotFound, "No license with that key.") }
	var st db.LicenseStatus
	var err error
	if in.LicenseID != "" {
		st, err = s.Store.RevokeLicenseByID(r.Context(), in.LicenseID)
	} else {
		key, ok := s.canonicalKey(in.LicenseKey)
		if !ok {
			notFound()
			return
		}
		st, err = s.Store.RevokeLicense(r.Context(), key, "")
	}
	if errors.Is(err, db.ErrUnknownLicense) {
		notFound()
		return
	}
	if err != nil {
		httpx.Internal(w, "revoke license", err)
		return
	}
	httpx.JSON(w, http.StatusOK, map[string]any{
		"revoked": true, "revoked_at": st.License.RevokedAt, "license_id": st.License.ID, "email": st.Email, "user_id": st.License.UserID,
	})
}

// AdminLicenses lists licenses, newest first, without their keys:
// ?q=<email part>&status=live|revoked&user_id=&limit=1..200&offset=.
func (s *Server) AdminLicenses(w http.ResponseWriter, r *http.Request) {
	limit, ok1 := intParam(r, "limit", 50, 1, 200)
	offset, ok2 := intParam(r, "offset", 0, 0, 1<<31-1)
	if !ok1 || !ok2 {
		httpx.Error(w, http.StatusBadRequest, "limit must be 1-200 and offset 0 or more.")
		return
	}
	q := r.URL.Query()
	status := q.Get("status")
	if status != "" && status != "live" && status != "revoked" {
		httpx.Error(w, http.StatusBadRequest, `status must be "live" or "revoked".`)
		return
	}
	list, total, err := s.Store.ListLicenses(r.Context(), db.LicenseFilter{
		Status: status, Q: q.Get("q"), UserID: q.Get("user_id"), Limit: limit, Offset: offset,
	})
	if err != nil {
		httpx.Internal(w, "list licenses", err)
		return
	}
	out := make([]map[string]any, len(list))
	for i, l := range list {
		st := "live"
		if l.RevokedAt != nil {
			st = "revoked"
		}
		out[i] = map[string]any{
			"id": l.ID, "key_hint": l.KeyHint, "user_id": l.UserID, "email": l.Email, "plan": l.Plan, "status": st,
			"created_at": l.CreatedAt, "activated_at": l.ActivatedAt, "revoked_at": l.RevokedAt,
		}
	}
	httpx.JSON(w, http.StatusOK, map[string]any{"licenses": out, "total": total, "limit": limit, "offset": offset})
}

// AdminSignups counts sign-ups per UTC day: ?days=1..365, default 30, oldest first.
// Sign-up times come from the database clock, so the window ends at the wall-clock day.
func (s *Server) AdminSignups(w http.ResponseWriter, r *http.Request) {
	days, ok := intParam(r, "days", 30, 1, 365)
	if !ok {
		httpx.Error(w, http.StatusBadRequest, "days must be 1-365.")
		return
	}
	list, err := s.Store.SignupsPerDay(r.Context(), days, time.Now())
	if err != nil {
		httpx.Internal(w, "signups per day", err)
		return
	}
	out := make([]map[string]any, len(list))
	for i, d := range list {
		out[i] = map[string]any{"day": d.Day, "count": d.Count}
	}
	httpx.JSON(w, http.StatusOK, map[string]any{"days": out})
}
