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
	// Wrong codes over 24 hours, across new codes: WrongCodesPerIP from one client address
	// for one email, WrongCodesPerEmail for one email from all addresses together.
	WrongCodesPerIP    = 10
	WrongCodesPerEmail = 50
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

// ConsumeCode checks hash against the stored code for email, tried from client address
// ip. The right code works once. A wrong one counts a try; the CodeMaxAttempts-th wrong
// try locks the code until a new one is sent. Over 24 hours, WrongCodesPerIP wrong codes
// from one address, or WrongCodesPerEmail from all, lock the email for that address (or
// for everyone) whatever codes are sent (ErrEmailLocked), so new codes can't buy guesses.
func (s *Store) ConsumeCode(ctx context.Context, email, ip string, hash []byte, now time.Time) error {
	tx, err := s.pool.Begin(ctx)
	if err != nil {
		return err
	}
	defer tx.Rollback(ctx) //nolint:errcheck

	var stored []byte
	var expires time.Time
	var attempts int
	err = tx.QueryRow(ctx, `SELECT code_hash, expires_at, attempts FROM codes WHERE email = $1 FOR UPDATE`,
		email).Scan(&stored, &expires, &attempts)
	if errors.Is(err, pgx.ErrNoRows) {
		return ErrCodeExpired
	}
	if err != nil {
		return err
	}
	var fromIP, total int
	if err := tx.QueryRow(ctx, `SELECT count(*) FILTER (WHERE ip = $2), count(*)
		FROM code_failures WHERE email = $1 AND at > $3`, email, ip, now.Add(-24*time.Hour)).Scan(&fromIP, &total); err != nil {
		return err
	}
	switch {
	case fromIP >= WrongCodesPerIP || total >= WrongCodesPerEmail:
		return ErrEmailLocked
	case !now.Before(expires):
		return ErrCodeExpired
	case attempts >= CodeMaxAttempts:
		return ErrCodeLocked
	case !hmac.Equal(stored, hash):
		if _, err := tx.Exec(ctx, `UPDATE codes SET attempts = attempts + 1 WHERE email = $1`, email); err != nil {
			return err
		}
		if _, err := tx.Exec(ctx, `INSERT INTO code_failures (email, ip, at) VALUES ($1, $2, $3)`, email, ip, now); err != nil {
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
	// Used: expire it but keep the row, so the send window still counts.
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
			SELECT 1 FROM sessions WHERE token = $1 AND user_id = users.id AND expires_at > now()
				AND signed_in_at > now() - $3::interval)`, jti, userID, MaxSignInAge))
	if errors.Is(err, pgx.ErrNoRows) {
		return models.User{}, models.ErrNoSession
	}
	return u, err
}

// RotateSession replaces live session oldJTI of userID with newJTI (valid until expires),
// keeping the original sign-in time. It is single-use: of several concurrent rotations
// of one session, only one succeeds. It fails with models.ErrNoSession when oldJTI is not
// live, or when its sign-in happened before signedInAfter.
func (s *Store) RotateSession(ctx context.Context, oldJTI, newJTI, userID string, expires, signedInAfter time.Time) error {
	if !isUUID(userID) {
		return models.ErrNoSession
	}
	tx, err := s.pool.Begin(ctx)
	if err != nil {
		return err
	}
	defer tx.Rollback(ctx) //nolint:errcheck
	// Serialise with DeleteUserSessions, so a rotation racing "sign out everywhere"
	// can't leave a fresh session behind.
	if _, err := tx.Exec(ctx, `SELECT 1 FROM users WHERE id = $1 FOR UPDATE`, userID); err != nil {
		return err
	}
	var signedIn time.Time
	err = tx.QueryRow(ctx, `DELETE FROM sessions WHERE token = $1 AND user_id = $2 AND expires_at > now()
		RETURNING signed_in_at`, oldJTI, userID).Scan(&signedIn)
	if errors.Is(err, pgx.ErrNoRows) {
		return models.ErrNoSession
	}
	if err != nil {
		return err
	}
	if signedIn.Before(signedInAfter) {
		if err := tx.Commit(ctx); err != nil { // the old session is spent either way
			return err
		}
		return models.ErrNoSession
	}
	if limit := signedIn.Add(MaxSignInAge); expires.After(limit) {
		expires = limit
	}
	if _, err := tx.Exec(ctx, `INSERT INTO sessions (token, user_id, expires_at, signed_in_at) VALUES ($1, $2, $3, $4)`,
		newJTI, userID, expires, signedIn); err != nil {
		return err
	}
	return tx.Commit(ctx)
}

// DeleteUserSessions signs a user out everywhere.
func (s *Store) DeleteUserSessions(ctx context.Context, userID string) error {
	if !isUUID(userID) {
		return nil
	}
	tx, err := s.pool.Begin(ctx)
	if err != nil {
		return err
	}
	defer tx.Rollback(ctx) //nolint:errcheck
	if _, err := tx.Exec(ctx, `SELECT 1 FROM users WHERE id = $1 FOR UPDATE`, userID); err != nil {
		return err
	}
	if _, err := tx.Exec(ctx, `DELETE FROM sessions WHERE user_id = $1`, userID); err != nil {
		return err
	}
	return tx.Commit(ctx)
}

// MaxSignInAge is how long one sign-in lasts, however often its session is refreshed.
const MaxSignInAge = 90 * 24 * time.Hour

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
	tag, err = s.pool.Exec(ctx, `DELETE FROM codes WHERE expires_at < now() AND window_started_at < now() - interval '1 day'`)
	if err != nil {
		return sessions, 0, err
	}
	if _, err := s.pool.Exec(ctx, `DELETE FROM code_failures WHERE at < now() - interval '1 day'`); err != nil {
		return sessions, tag.RowsAffected(), err
	}
	return sessions, tag.RowsAffected(), nil
}
