package db

import (
	"context"
	"errors"
	"strings"

	"github.com/jackc/pgx/v5"

	"trace-server/models"
)

// AdminUser is a user as the admin API shows it.
type AdminUser struct {
	models.User
	LiveLicenses int
}

// ListUsers pages through users, newest first. q filters by email substring,
// case-insensitive and literal.
func (s *Store) ListUsers(ctx context.Context, q string, limit, offset int) ([]AdminUser, int, error) {
	pattern := "%" + strings.NewReplacer(`\`, `\\`, "%", `\%`, "_", `\_`).Replace(strings.ToLower(q)) + "%"
	var total int
	if err := s.pool.QueryRow(ctx, `SELECT count(*) FROM users WHERE email LIKE $1`, pattern).Scan(&total); err != nil {
		return nil, 0, err
	}
	rows, err := s.pool.Query(ctx, `
		SELECT `+userCols+`,
			(SELECT count(*) FROM licenses l WHERE l.user_id = users.id AND l.revoked_at IS NULL)
		FROM users WHERE email LIKE $1 ORDER BY created_at DESC, id LIMIT $2 OFFSET $3`, pattern, limit, offset)
	if err != nil {
		return nil, 0, err
	}
	defer rows.Close()
	out := []AdminUser{}
	for rows.Next() {
		var a AdminUser
		u := &a.User
		if err := rows.Scan(&u.ID, &u.Email, &u.Plan, &u.PlanRenewsAt, &u.StripeCustomerID, &u.StripeSubscriptionID, &u.CreatedAt, &a.LiveLicenses); err != nil {
			return nil, 0, err
		}
		a.User = a.User.InUTC()
		out = append(out, a)
	}
	return out, total, rows.Err()
}

// Stats are the numbers on the admin dashboard.
type Stats struct {
	Users, Free, Pro, Enterprise  int
	Signups7d                     int
	LicensesLive, LicensesRevoked int
}

// Stats counts users and licenses.
func (s *Store) Stats(ctx context.Context) (Stats, error) {
	var st Stats
	err := s.pool.QueryRow(ctx, `
		SELECT count(*),
			count(*) FILTER (WHERE plan = 'free'),
			count(*) FILTER (WHERE plan = 'pro'),
			count(*) FILTER (WHERE plan = 'enterprise'),
			count(*) FILTER (WHERE created_at > now() - interval '7 days'),
			(SELECT count(*) FROM licenses WHERE revoked_at IS NULL),
			(SELECT count(*) FROM licenses WHERE revoked_at IS NOT NULL)
		FROM users`).Scan(&st.Users, &st.Free, &st.Pro, &st.Enterprise, &st.Signups7d, &st.LicensesLive, &st.LicensesRevoked)
	return st, err
}

// SetPlan overrides a user's plan by hand.
func (s *Store) SetPlan(ctx context.Context, userID string, plan models.Plan) (models.User, error) {
	if !isUUID(userID) {
		return models.User{}, ErrUnknownUser
	}
	u, err := scanUser(s.pool.QueryRow(ctx, `UPDATE users SET plan = $2, updated_at = now() WHERE id = $1 RETURNING `+userCols, userID, plan))
	if errors.Is(err, pgx.ErrNoRows) {
		return models.User{}, ErrUnknownUser
	}
	return u, err
}

// HasLiveLicense says whether the user has an unrevoked key.
func (s *Store) HasLiveLicense(ctx context.Context, userID string) (bool, error) {
	var live bool
	err := s.pool.QueryRow(ctx, `SELECT EXISTS (SELECT 1 FROM licenses WHERE user_id = $1 AND revoked_at IS NULL)`, userID).Scan(&live)
	return live, err
}
