// Package middleware has authentication, CORS and rate limiting.
package middleware

import (
	"context"
	"crypto/sha256"
	"crypto/subtle"
	"errors"
	"net/http"
	"strings"
	"time"

	"github.com/golang-jwt/jwt/v5"

	"trace-server/httpx"
	"trace-server/models"
)

const (
	// CookieName holds the session JWT for the website.
	CookieName = "trace_session"
	// SessionTTL is how long a sign-in lasts.
	SessionTTL = 30 * 24 * time.Hour
	issuer     = "trace"
)

// MinSecretLen is the shortest signing key Tokens will use (config enforces the same).
const MinSecretLen = 32

var errWeakSecret = errors.New("middleware: token secret shorter than 32 bytes")

// ErrNoSession is models.ErrNoSession, which Sessions returns for a dead session.
var ErrNoSession = models.ErrNoSession

// Tokens issues and checks session JWTs (HS256). Each token's jti names a row in
// `sessions`, so a token stops working when that row is deleted.
type Tokens struct {
	Secret []byte
	Now    func() time.Time // for tests; nil means time.Now
}

func (t Tokens) now() time.Time {
	if t.Now != nil {
		return t.Now()
	}
	return time.Now()
}

// Claims are what a session token says. email, plan and user_id are for the app to
// read; the server itself always takes the plan from the database (SessionUser).
type Claims struct {
	Email  string      `json:"email"`
	Plan   models.Plan `json:"plan"`
	UserID string      `json:"user_id"`
	jwt.RegisteredClaims
}

// Issue signs a token for user with session id jti. It returns the token and its expiry.
func (t Tokens) Issue(user models.User, jti string) (string, time.Time, error) {
	if len(t.Secret) < MinSecretLen {
		return "", time.Time{}, errWeakSecret
	}
	now := t.now()
	exp := now.Add(SessionTTL)
	tok := jwt.NewWithClaims(jwt.SigningMethodHS256, Claims{
		Email: user.Email, Plan: user.Plan, UserID: user.ID,
		RegisteredClaims: jwt.RegisteredClaims{
			Issuer: issuer, Subject: user.ID, ID: jti,
			IssuedAt: jwt.NewNumericDate(now), ExpiresAt: jwt.NewNumericDate(exp),
		},
	})
	s, err := tok.SignedString(t.Secret)
	return s, exp, err
}

// Parse checks the signature, algorithm, issuer and expiry, and returns (userID, jti).
func (t Tokens) Parse(token string) (string, string, error) {
	if len(t.Secret) < MinSecretLen {
		return "", "", ErrNoSession
	}
	claims := &jwt.RegisteredClaims{}
	_, err := jwt.ParseWithClaims(token, claims, func(*jwt.Token) (any, error) { return t.Secret, nil },
		jwt.WithValidMethods([]string{jwt.SigningMethodHS256.Alg()}),
		jwt.WithIssuer(issuer), jwt.WithExpirationRequired(), jwt.WithTimeFunc(t.now))
	if err != nil || claims.Subject == "" || claims.ID == "" {
		return "", "", ErrNoSession
	}
	return claims.Subject, claims.ID, nil
}

// Sessions finds the user behind a live session. It returns ErrNoSession when the
// session is gone or expired, and any other error when it could not check.
type Sessions interface {
	SessionUser(ctx context.Context, jti, userID string) (models.User, error)
}

type ctxKey struct{}

type authed struct {
	user models.User
	jti  string
}

// UserFrom returns the signed-in user and session id set by RequireUser.
func UserFrom(ctx context.Context) (models.User, string, bool) {
	a, ok := ctx.Value(ctxKey{}).(authed)
	return a.user, a.jti, ok
}

// TokenFrom reads the session token: the Authorization bearer (app, CLI) first,
// then the cookie (website).
func TokenFrom(r *http.Request) string {
	if h := r.Header.Get("Authorization"); len(h) > 7 && strings.EqualFold(h[:7], "bearer ") {
		return strings.TrimSpace(h[7:])
	}
	if c, err := r.Cookie(CookieName); err == nil {
		return c.Value
	}
	return ""
}

// RequireUser lets the request through only with a valid token for a live session.
func RequireUser(tokens Tokens, sessions Sessions) func(http.Handler) http.Handler {
	return func(next http.Handler) http.Handler {
		return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
			userID, jti, err := tokens.Parse(TokenFrom(r))
			if err != nil {
				httpx.Error(w, http.StatusUnauthorized, "Sign in to continue.")
				return
			}
			user, err := sessions.SessionUser(r.Context(), jti, userID)
			if errors.Is(err, ErrNoSession) {
				httpx.Error(w, http.StatusUnauthorized, "Your session has ended. Sign in again.")
				return
			}
			if err != nil {
				httpx.Internal(w, "session lookup", err)
				return
			}
			ctx := context.WithValue(r.Context(), ctxKey{}, authed{user: user, jti: jti})
			next.ServeHTTP(w, r.WithContext(ctx))
		})
	}
}

// RequireAdmin checks the X-Admin-Secret header in constant time.
func RequireAdmin(secret string) func(http.Handler) http.Handler {
	want := sha256.Sum256([]byte(secret))
	return func(next http.Handler) http.Handler {
		return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
			got := sha256.Sum256([]byte(r.Header.Get("X-Admin-Secret")))
			if secret == "" || subtle.ConstantTimeCompare(got[:], want[:]) != 1 {
				httpx.Error(w, http.StatusUnauthorized, "Admin secret missing or wrong.")
				return
			}
			next.ServeHTTP(w, r)
		})
	}
}

// SessionCookie carries the token for the website: HttpOnly, SameSite=Strict (site and
// API are the same site), Secure except on localhost.
func SessionCookie(token string, expires time.Time, secure bool) *http.Cookie {
	return &http.Cookie{Name: CookieName, Value: token, Path: "/", Expires: expires,
		HttpOnly: true, Secure: secure, SameSite: http.SameSiteStrictMode}
}

// ClearCookie removes the session cookie.
func ClearCookie(secure bool) *http.Cookie {
	return &http.Cookie{Name: CookieName, Value: "", Path: "/", MaxAge: -1,
		HttpOnly: true, Secure: secure, SameSite: http.SameSiteStrictMode}
}
