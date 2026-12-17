package db

import (
	"context"
	"crypto/hmac"
	"errors"
	"time"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgxpool"

	"trace-server/models"
)

// Store holds every query the handlers run.
type Store struct{ pool *pgxpool.Pool }

// NewStore wraps a pool.
func NewStore(pool *pgxpool.Pool) *Store { return &Store{pool: pool} }

// Sign-in code rules.
const (
	CodeTTL         = 10 * time.Minute
	CodeSendWindow  = 10 * time.Minute
	CodeSendsPerWin = 3
	CodeMaxAttempts = 5
	// WrongCodesPerDay caps wrong codes per email over 24 hours, across new codes.
	WrongCodesPerDay = 10
)

var (
	ErrTooManyCodes = errors.New("too many codes sent")
	ErrCodeExpired  = errors.New("code expired or never sent")
	ErrCodeWrong    = errors.New("wrong code")
	ErrCodeLocked   = errors.New("too many wrong tries")
	ErrEmailLocked  = errors.New("too many wrong codes for this email today")
)

// PutCode stores the hash of a new sign-in code for email, replacing any earlier code
// and clearing its wrong-try count. At most CodeSendsPerWin codes go out per email in
// CodeSendWindow; past that it returns ErrTooManyCodes and changes nothing.
func (s *Store) PutCode(ctx context.Context, email string, hash []byte, now time.Time) error {
	tag, err := s.pool.Exec(ctx, `
		INSERT INTO codes (email, code_hash, expires_at, attempts, sends, window_started_at)
		VALUES ($1, $2, $3, 0, 1, $4)
		ON CONFLICT (email) DO UPDATE SET
			code_hash  = EXCLUDED.code_hash,
			expires_at = EXCLUDED.expires_at,
			attempts   = 0,
			sends      = CASE WHEN codes.window_started_at > $5 THEN codes.sends + 1 ELSE 1 END,
			window_started_at = CASE WHEN codes.window_started_at > $5 THEN codes.window_started_at ELSE $4 END
		WHERE codes.window_started_at <= $5 OR codes.sends < $6`,
		email, hash, now.Add(CodeTTL), now, now.Add(-CodeSendWindow), CodeSendsPerWin)
	if err != nil {
		return err
	}
	if tag.RowsAffected() == 0 {
		return ErrTooManyCodes
	}
	return nil
}

// ConsumeCode checks hash against the stored code for email. The right code works once.
// A wrong one counts a try; the CodeMaxAttempts-th wrong try locks the code until a new
// one is sent, and WrongCodesPerDay wrong codes lock the email for 24 hours whatever
// codes are sent (ErrEmailLocked).
func (s *Store) ConsumeCode(ctx context.Context, email string, hash []byte, now time.Time) error {
	tx, err := s.pool.Begin(ctx)
	if err != nil {
		return err
	}
	defer tx.Rollback(ctx) //nolint:errcheck

	var stored []byte
	var expires time.Time
	var attempts, wrongToday int
	var wrongSince *time.Time
	err = tx.QueryRow(ctx, `SELECT code_hash, expires_at, attempts, wrong_today, wrong_window_started_at
		FROM codes WHERE email = $1 FOR UPDATE`, email).Scan(&stored, &expires, &attempts, &wrongToday, &wrongSince)
	if errors.Is(err, pgx.ErrNoRows) {
		return ErrCodeExpired
	}
	if err != nil {
		return err
	}
	dayAgo := now.Add(-24 * time.Hour)
	if wrongSince == nil || !wrongSince.After(dayAgo) {
		wrongToday = 0 // the 24-hour window has passed
	}
	switch {
	case wrongToday >= WrongCodesPerDay:
		return ErrEmailLocked
	case !now.Before(expires):
		return ErrCodeExpired
	case attempts >= CodeMaxAttempts:
		return ErrCodeLocked
	case !hmac.Equal(stored, hash):
		if _, err := tx.Exec(ctx, `UPDATE codes SET attempts = attempts + 1,
				wrong_today = CASE WHEN wrong_window_started_at > $2 THEN wrong_today + 1 ELSE 1 END,
				wrong_window_started_at = CASE WHEN wrong_window_started_at > $2 THEN wrong_window_started_at ELSE $3 END
			WHERE email = $1`, email, dayAgo, now); err != nil {
			return err
		}
		if err := tx.Commit(ctx); err != nil {
			return err
		}
		if attempts+1 >= CodeMaxAttempts {
			return ErrCodeLocked
		}
		return ErrCodeWrong
	}
	// Used: expire it but keep the row, so the send window and the wrong count still count.
	if _, err := tx.Exec(ctx, `UPDATE codes SET expires_at = $2 WHERE email = $1`, email, now); err != nil {
		return err
	}
	return tx.Commit(ctx)
}

const userCols = `id, email, plan, plan_renews_at, coalesce(stripe_customer_id, ''), coalesce(stripe_subscription_id, ''), created_at`

func scanUser(row pgx.Row) (models.User, error) {
	var u models.User
	err := row.Scan(&u.ID, &u.Email, &u.Plan, &u.PlanRenewsAt, &u.StripeCustomerID, &u.StripeSubscriptionID, &u.CreatedAt)
	return u.InUTC(), err
}

// UpsertUser returns the user with this (lower-case) email, creating a free account
// the first time. created says whether it was just made.
func (s *Store) UpsertUser(ctx context.Context, email string) (models.User, bool, error) {
	var u models.User
	var created bool
	err := s.pool.QueryRow(ctx, `
		INSERT INTO users (email) VALUES ($1)
		ON CONFLICT (email) DO UPDATE SET email = EXCLUDED.email
		RETURNING `+userCols+`, (xmax = 0)`, email).
		Scan(&u.ID, &u.Email, &u.Plan, &u.PlanRenewsAt, &u.StripeCustomerID, &u.StripeSubscriptionID, &u.CreatedAt, &created)
	return u.InUTC(), created, err
}

// CreateSession records session jti for userID until expires.
func (s *Store) CreateSession(ctx context.Context, jti, userID string, expires time.Time) error {
	_, err := s.pool.Exec(ctx, `INSERT INTO sessions (token, user_id, expires_at) VALUES ($1, $2, $3)`, jti, userID, expires)
	return err
}

// SessionUser returns the user behind live session jti, or models.ErrNoSession.
func (s *Store) SessionUser(ctx context.Context, jti, userID string) (models.User, error) {
	if !isUUID(userID) {
		return models.User{}, models.ErrNoSession
	}
	u, err := scanUser(s.pool.QueryRow(ctx, `
		SELECT `+userCols+` FROM users
		WHERE id = $2 AND EXISTS (
			SELECT 1 FROM sessions WHERE token = $1 AND user_id = users.id AND expires_at > now())`, jti, userID))
	if errors.Is(err, pgx.ErrNoRows) {
		return models.User{}, models.ErrNoSession
	}
	return u, err
}

// DeleteSession signs a session out. Deleting a missing session is not an error.
func (s *Store) DeleteSession(ctx context.Context, jti string) error {
	_, err := s.pool.Exec(ctx, `DELETE FROM sessions WHERE token = $1`, jti)
	return err
}

// isUUID reports whether s is a canonical 8-4-4-4-12 hex UUID, so it can be bound to a
// uuid column without Postgres rejecting it.
func isUUID(s string) bool {
	if len(s) != 36 {
		return false
	}
	for i, c := range s {
		switch i {
		case 8, 13, 18, 23:
			if c != '-' {
				return false
			}
		default:
			if !('0' <= c && c <= '9' || 'a' <= c && c <= 'f' || 'A' <= c && c <= 'F') {
				return false
			}
		}
	}
	return true
}

// Pool exposes the pool for health checks and tests.
func (s *Store) Pool() *pgxpool.Pool { return s.pool }

// Cleanup deletes expired sessions and codes whose send window ended over a day ago.
func (s *Store) Cleanup(ctx context.Context) (sessions, codes int64, err error) {
	tag, err := s.pool.Exec(ctx, `DELETE FROM sessions WHERE expires_at < now()`)
	if err != nil {
		return 0, 0, err
	}
	sessions = tag.RowsAffected()
	tag, err = s.pool.Exec(ctx, `DELETE FROM codes WHERE expires_at < now() AND window_started_at < now() - interval '1 day'
		AND (wrong_window_started_at IS NULL OR wrong_window_started_at < now() - interval '1 day')`)
	if err != nil {
		return sessions, 0, err
	}
	return sessions, tag.RowsAffected(), nil
}
