package handlers

import (
	"errors"
	"net/http"
	"time"

	"trace-server/db"
	"trace-server/httpx"
	"trace-server/middleware"
	"trace-server/models"
)

const badKeyMsg = "That license key isn't valid. Copy it again from the email."

// canonicalKey verifies the signature and returns the key as it was issued. Pasted keys
// may differ in case, spacing and dashes.
func (s *Server) canonicalKey(raw string) (string, bool) {
	key, _, err := models.NormalizeKey(raw, s.Signer.PublicKey())
	return key, err == nil
}

// usable says whether a license turns a paid plan on, and why not.
func usable(st db.LicenseStatus) (ok bool, reason string) {
	switch {
	case st.License.RevokedAt != nil:
		return false, "revoked"
	case st.UserPlan == models.PlanFree:
		return false, "expired"
	}
	return true, ""
}

func (s *Server) sign(plan models.Plan) func([16]byte) string {
	issued := s.now()
	return func(id [16]byte) string {
		return s.Signer.Sign(models.KeyPayload{ID: id, Plan: plan, IssuedAt: issued})
	}
}

// Activate is called by the app when someone pastes a key. The key is the credential,
// so no sign-in is needed.
func (s *Server) Activate(w http.ResponseWriter, r *http.Request) {
	var in struct {
		LicenseKey string `json:"license_key"`
	}
	if !httpx.Decode(w, r, &in) {
		return
	}
	key, ok := s.canonicalKey(in.LicenseKey)
	if !ok {
		httpx.Error(w, http.StatusBadRequest, badKeyMsg)
		return
	}
	st, err := s.Store.LicenseStatus(r.Context(), key)
	if errors.Is(err, db.ErrUnknownLicense) {
		httpx.Error(w, http.StatusBadRequest, badKeyMsg)
		return
	}
	if err != nil {
		httpx.Internal(w, "license status", err)
		return
	}
	switch _, reason := usable(st); reason {
	case "revoked":
		httpx.Error(w, http.StatusForbidden, "This key was turned off. Check your email for the newer key, or write to hello@usetrace.dev.")
		return
	case "expired":
		httpx.Error(w, http.StatusForbidden, "The subscription for this key has ended. Renew at usetrace.dev/pricing.")
		return
	}
	if st, err = s.Store.ActivateLicense(r.Context(), key); err != nil {
		httpx.Internal(w, "activate license", err)
		return
	}
	httpx.JSON(w, http.StatusOK, map[string]any{
		"plan": st.UserPlan, "email": st.Email, "activated_at": st.License.ActivatedAt, "renews_at": st.RenewsAt,
	})
}

// Validate is the app's online check. It answers 200 {valid, plan, renews_at} or
// 200 {valid: false, reason: invalid|revoked|expired}. The key comes only in the
// X-License-Key header: URLs end up in proxy and load-balancer logs.
func (s *Server) Validate(w http.ResponseWriter, r *http.Request) {
	raw := r.Header.Get("X-License-Key")
	if raw == "" {
		httpx.Error(w, http.StatusBadRequest, "Send the key in the X-License-Key header.")
		return
	}
	invalid := map[string]any{"valid": false, "reason": "invalid"}
	key, ok := s.canonicalKey(raw)
	if !ok {
		httpx.JSON(w, http.StatusOK, invalid)
		return
	}
	st, err := s.Store.LicenseStatus(r.Context(), key)
	if errors.Is(err, db.ErrUnknownLicense) {
		httpx.JSON(w, http.StatusOK, invalid)
		return
	}
	if err != nil {
		httpx.Internal(w, "license status", err)
		return
	}
	if ok, reason := usable(st); !ok {
		httpx.JSON(w, http.StatusOK, map[string]any{"valid": false, "reason": reason})
		return
	}
	httpx.JSON(w, http.StatusOK, map[string]any{"valid": true, "plan": st.UserPlan, "renews_at": st.RenewsAt, "checked_at": s.now().UTC().Format(time.RFC3339)})
}

// Revoke lets a signed-in owner turn off one of their keys (a lost laptop, a leaked
// key). While they still pay, a replacement key is emailed straight away.
func (s *Server) Revoke(w http.ResponseWriter, r *http.Request) {
	user, _, _ := middleware.UserFrom(r.Context())
	var in struct {
		LicenseKey string `json:"license_key"`
	}
	if !httpx.Decode(w, r, &in) {
		return
	}
	notYours := func() { httpx.Error(w, http.StatusNotFound, "There's no license with that key on your account.") }
	key, ok := s.canonicalKey(in.LicenseKey)
	if !ok {
		notYours()
		return
	}
	before, err := s.Store.LicenseStatus(r.Context(), key)
	if errors.Is(err, db.ErrUnknownLicense) || (err == nil && before.License.UserID != user.ID) {
		notYours()
		return
	}
	if err != nil {
		httpx.Internal(w, "license status", err)
		return
	}
	if before.License.RevokedAt != nil {
		httpx.JSON(w, http.StatusOK, map[string]bool{"revoked": true, "replacement_sent": false})
		return
	}
	if _, err := s.Store.RevokeLicense(r.Context(), key, user.ID); err != nil {
		httpx.Internal(w, "revoke license", err)
		return
	}
	if user.Plan == models.PlanFree {
		httpx.JSON(w, http.StatusOK, map[string]bool{"revoked": true, "replacement_sent": false})
		return
	}
	fresh, err := s.Store.IssueLicense(r.Context(), user.ID, user.Plan, s.sign(user.Plan))
	if err != nil {
		httpx.Internal(w, "issue license", err)
		return
	}
	if err := s.Mail.SendLicense(r.Context(), user.Email, fresh); err != nil {
		httpx.LogError("send replacement license", err)
		httpx.Error(w, http.StatusBadGateway, "The old key is off, but we couldn't email the new one. Write to hello@usetrace.dev and we'll send it.")
		return
	}
	httpx.JSON(w, http.StatusOK, map[string]bool{"revoked": true, "replacement_sent": true})
}
