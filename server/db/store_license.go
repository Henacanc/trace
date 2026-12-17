package db

import (
	"context"
	"errors"
	"fmt"
	"time"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgconn"

	"trace-server/models"
)

// ErrUnknownLicense means no license has that key (or it belongs to someone else).
var ErrUnknownLicense = errors.New("no such license")

// LicenseStatus is a license with its owner's current plan.
type LicenseStatus struct {
	License  models.License
	Email    string
	UserPlan models.Plan
	RenewsAt *time.Time
}

const licenseCols = `l.id, l.key, l.user_id, l.plan, l.created_at, l.activated_at, l.revoked_at, u.email, u.plan, u.plan_renews_at`

func scanLicense(row pgx.Row) (LicenseStatus, error) {
	var st LicenseStatus
	l := &st.License
	err := row.Scan(&l.ID, &l.Key, &l.UserID, &l.Plan, &l.CreatedAt, &l.ActivatedAt, &l.RevokedAt, &st.Email, &st.UserPlan, &st.RenewsAt)
	if errors.Is(err, pgx.ErrNoRows) {
		return LicenseStatus{}, ErrUnknownLicense
	}
	l.CreatedAt = l.CreatedAt.UTC()
	for _, t := range []**time.Time{&l.ActivatedAt, &l.RevokedAt, &st.RenewsAt} {
		if *t != nil {
			u := (*t).UTC()
			*t = &u
		}
	}
	return st, err
}

// LicenseStatus looks a license up by its canonical key.
func (s *Store) LicenseStatus(ctx context.Context, key string) (LicenseStatus, error) {
	return scanLicense(s.pool.QueryRow(ctx, `SELECT `+licenseCols+`
		FROM licenses l JOIN users u ON u.id = l.user_id WHERE l.key = $1`, key))
}

// ActivateLicense stamps the first activation time (later calls keep it).
func (s *Store) ActivateLicense(ctx context.Context, key string) (LicenseStatus, error) {
	return scanLicense(s.pool.QueryRow(ctx, `UPDATE licenses l SET activated_at = coalesce(l.activated_at, now())
		FROM users u WHERE u.id = l.user_id AND l.key = $1 RETURNING `+licenseCols, key))
}

// RevokeLicense kills a key for good. ownerID limits it to that user's keys; "" (admin)
// allows any. Revoking twice keeps the first time.
func (s *Store) RevokeLicense(ctx context.Context, key, ownerID string) (LicenseStatus, error) {
	return scanLicense(s.pool.QueryRow(ctx, `UPDATE licenses l SET revoked_at = coalesce(l.revoked_at, now())
		FROM users u WHERE u.id = l.user_id AND l.key = $1 AND ($2 = '' OR l.user_id::text = $2)
		RETURNING `+licenseCols, key, ownerID))
}

// IssueLicense mints a new key for userID on a paid plan.
func (s *Store) IssueLicense(ctx context.Context, userID string, plan models.Plan, sign func(id [16]byte) string) (string, error) {
	if !isUUID(userID) {
		return "", ErrUnknownUser
	}
	return insertLicense(ctx, s.pool, userID, plan, sign)
}

type execer interface {
	Exec(ctx context.Context, sql string, args ...any) (pgconn.CommandTag, error)
}

func insertLicense(ctx context.Context, q execer, userID string, plan models.Plan, sign func(id [16]byte) string) (string, error) {
	if plan != models.PlanPro && plan != models.PlanEnterprise {
		return "", fmt.Errorf("no license for plan %q", plan)
	}
	id, err := newUUID()
	if err != nil {
		return "", err
	}
	key := sign(id)
	_, err = q.Exec(ctx, `INSERT INTO licenses (id, key, user_id, plan) VALUES ($1, $2, $3, $4)`, formatUUID(id), key, userID, plan)
	return key, err
}
