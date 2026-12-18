package handlers

import (
	"crypto/hmac"
	"crypto/rand"
	"crypto/sha256"
	"encoding/base64"
	"errors"
	"fmt"
	"math/big"
	"net/http"
	"net/mail"
	"strconv"
	"strings"
	"time"

	"trace-server/db"
	"trace-server/httpx"
	"trace-server/middleware"
	"trace-server/models"
)

// normalizeEmail lower-cases and checks a bare address like ana@example.com.
func normalizeEmail(raw string) (string, bool) {
	email := strings.ToLower(strings.TrimSpace(raw))
	if email == "" || len(email) > 254 {
		return "", false
	}
	addr, err := mail.ParseAddress(email)
	if err != nil || addr.Address != email || addr.Name != "" {
		return "", false
	}
	at := strings.LastIndexByte(email, '@')
	if at < 1 || !strings.Contains(email[at+1:], ".") {
		return "", false
	}
	return email, true
}

// codeHash is HMAC-SHA256(JWT secret, email, code): a leaked table can't be brute-forced
// without the secret.
// codeHash keys sign-in codes with a key derived from JWT_SECRET for this one use, so
// the raw secret only ever signs session tokens.
func (s *Server) codeHash(email, code string) []byte {
	k := hmac.New(sha256.New, s.Cfg.JWTSecret)
	k.Write([]byte("trace sign-in code hash v1"))
	m := hmac.New(sha256.New, k.Sum(nil))
	m.Write([]byte(email + "\x00" + code))
	return m.Sum(nil)
}

func newCode() (string, error) {
	n, err := rand.Int(rand.Reader, big.NewInt(1_000_000))
	if err != nil {
		return "", err
	}
	return fmt.Sprintf("%06d", n.Int64()), nil
}

func isCode(s string) bool {
	if len(s) != 6 {
		return false
	}
	for _, c := range s {
		if c < '0' || c > '9' {
			return false
		}
	}
	return true
}

// Signup emails a sign-in code. Sign-in and sign-up both start here; the account is
// made on the first successful Verify. The reply never says whether an account exists.
func (s *Server) Signup(w http.ResponseWriter, r *http.Request) {
	var in struct {
		Email  string `json:"email"`
		Intent string `json:"intent"` // "signup" | "signin"; same behaviour
	}
	if !httpx.Decode(w, r, &in) {
		return
	}
	email, ok := normalizeEmail(in.Email)
	if !ok {
		httpx.Error(w, http.StatusBadRequest, "Enter an email address like you@company.com.")
		return
	}
	code, err := newCode()
	if err != nil {
		httpx.Internal(w, "new code", err)
		return
	}
	now := s.now()
	err = s.Store.PutCode(r.Context(), email, s.codeHash(email, code), now)
	if errors.Is(err, db.ErrTooManyToday) {
		wait := time.Duration(db.CodeDay)
		if until, uerr := s.Store.CodesResumeAt(r.Context(), email, now); uerr == nil && until.After(now) {
			wait = until.Sub(now)
		}
		w.Header().Set("Retry-After", strconv.Itoa(int(wait.Seconds())))
		httpx.Error(w, http.StatusTooManyRequests, "We've sent 10 codes to this address today. Use the newest one, or try again tomorrow.")
		return
	}
	if errors.Is(err, db.ErrTooManyCodes) {
		w.Header().Set("Retry-After", strconv.Itoa(int(db.CodeSendWindow.Seconds())))
		httpx.Error(w, http.StatusTooManyRequests, "We've sent 3 codes to this address in the last 10 minutes. Use the newest one, or wait a few minutes.")
		return
	}
	if err != nil {
		httpx.Internal(w, "put code", err)
		return
	}
	if err := s.Mail.SendCode(r.Context(), email, code); err != nil {
		httpx.LogError("send code", err)
		httpx.Error(w, http.StatusBadGateway, "We couldn't send the email just now. Try again in a minute.")
		return
	}
	httpx.JSON(w, http.StatusOK, map[string]bool{"ok": true})
}

// Verify checks the code, creates the account on first sign-in, and starts a 30-day
// session. The website gets an HttpOnly cookie; the app and CLI pass want_token and
// get the token in the body to send as a bearer.
func (s *Server) Verify(w http.ResponseWriter, r *http.Request) {
	var in struct {
		Email     string `json:"email"`
		Code      string `json:"code"`
		WantToken bool   `json:"want_token"`
	}
	if !httpx.Decode(w, r, &in) {
		return
	}
	email, ok := normalizeEmail(in.Email)
	code := strings.TrimSpace(in.Code)
	if !ok || !isCode(code) {
		httpx.Error(w, http.StatusBadRequest, "Enter the 6-digit code from the email.")
		return
	}
	switch err := s.Store.ConsumeCode(r.Context(), email, middleware.ClientIP(r, s.Cfg.TrustProxy), s.codeHash(email, code), s.now()); {
	case errors.Is(err, db.ErrCodeWrong):
		httpx.Error(w, http.StatusBadRequest, "That code isn't right. Check the email and try again.")
		return
	case errors.Is(err, db.ErrEmailLocked):
		httpx.Error(w, http.StatusTooManyRequests, "Too many wrong codes for this email today. Try again tomorrow, or write to hello@usetrace.dev.")
		return
	case errors.Is(err, db.ErrCodeLocked):
		httpx.Error(w, http.StatusTooManyRequests, "Too many wrong tries. Request a new code.")
		return
	case errors.Is(err, db.ErrCodeExpired):
		httpx.Error(w, http.StatusBadRequest, "That code has expired. Request a new one.")
		return
	case err != nil:
		httpx.Internal(w, "consume code", err)
		return
	}

	user, created, err := s.Store.UpsertUser(r.Context(), email)
	if err != nil {
		httpx.Internal(w, "upsert user", err)
		return
	}
	token, expires, ok := s.startSession(w, r, user)
	if !ok {
		return
	}
	http.SetCookie(w, middleware.SessionCookie(token, expires, s.Cfg.SecureCookies))
	out := map[string]any{"user": user, "new_user": created, "expires_at": expires}
	if in.WantToken {
		out["token"] = token
	}
	httpx.JSON(w, http.StatusOK, out)
}

// startSession records a new session for user and signs its token. On failure it has
// already answered 500.
func (s *Server) startSession(w http.ResponseWriter, r *http.Request, user models.User) (string, time.Time, bool) {
	jti, err := randomID()
	if err != nil {
		httpx.Internal(w, "session id", err)
		return "", time.Time{}, false
	}
	token, expires, err := s.Tokens.Issue(user, jti)
	if err != nil {
		httpx.Internal(w, "issue token", err)
		return "", time.Time{}, false
	}
	if err := s.Store.CreateSession(r.Context(), jti, user.ID, expires); err != nil {
		httpx.Internal(w, "create session", err)
		return "", time.Time{}, false
	}
	return token, expires, true
}

// Refresh swaps a live session for a new 30-day one whose token carries the current
// plan (from the database), and ends the old session. The app calls it in the
// background; a 401 means the person has to sign in again. Bearer callers get the token
// in the body; cookie callers (the website) get a new cookie only.
func (s *Server) Refresh(w http.ResponseWriter, r *http.Request) {
	user, oldJTI, _ := middleware.UserFrom(r.Context())
	jti, err := randomID()
	if err != nil {
		httpx.Internal(w, "session id", err)
		return
	}
	token, expires, err := s.Tokens.Issue(user, jti)
	if err != nil {
		httpx.Internal(w, "issue token", err)
		return
	}
	err = s.Store.RotateSession(r.Context(), oldJTI, jti, user.ID, expires, s.now().Add(-MaxSignInAge))
	if errors.Is(err, models.ErrNoSession) {
		httpx.Error(w, http.StatusUnauthorized, "Sign in again.")
		return
	}
	if err != nil {
		httpx.Internal(w, "rotate session", err)
		return
	}
	out := map[string]any{"user": user, "expires_at": expires}
	if strings.HasPrefix(strings.ToLower(r.Header.Get("Authorization")), "bearer ") {
		out["token"] = token
	} else {
		http.SetCookie(w, middleware.SessionCookie(token, expires, s.Cfg.SecureCookies))
	}
	httpx.JSON(w, http.StatusOK, out)
}

// MaxSignInAge is how long refreshing can extend one sign-in; after it, sign in again.
const MaxSignInAge = db.MaxSignInAge

// LogoutAll ends every session of the signed-in user (a lost laptop, a leaked token).
func (s *Server) LogoutAll(w http.ResponseWriter, r *http.Request) {
	user, _, _ := middleware.UserFrom(r.Context())
	if err := s.Store.DeleteUserSessions(r.Context(), user.ID); err != nil {
		httpx.Internal(w, "end sessions", err)
		return
	}
	http.SetCookie(w, middleware.ClearCookie(s.Cfg.SecureCookies))
	httpx.JSON(w, http.StatusOK, map[string]bool{"ok": true})
}

// Me returns the signed-in user.
func (s *Server) Me(w http.ResponseWriter, r *http.Request) {
	user, _, _ := middleware.UserFrom(r.Context())
	httpx.JSON(w, http.StatusOK, map[string]any{"user": user})
}

// Logout ends the current session if there is one and always clears the cookie.
func (s *Server) Logout(w http.ResponseWriter, r *http.Request) {
	if _, jti, err := s.Tokens.Parse(middleware.TokenFrom(r)); err == nil {
		if err := s.Store.DeleteSession(r.Context(), jti); err != nil {
			httpx.Internal(w, "delete session", err)
			return
		}
	}
	http.SetCookie(w, middleware.ClearCookie(s.Cfg.SecureCookies))
	httpx.JSON(w, http.StatusOK, map[string]bool{"ok": true})
}

func randomID() (string, error) {
	b := make([]byte, 16)
	if _, err := rand.Read(b); err != nil {
		return "", err
	}
	return base64.RawURLEncoding.EncodeToString(b), nil
}
