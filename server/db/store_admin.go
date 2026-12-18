package db

import (
	"context"
	"errors"
	"fmt"
	"strings"
	"time"

	"github.com/jackc/pgx/v5"

	"trace-server/models"
)

// AdminUser is a user as the admin API shows it.
type AdminUser struct {
	models.User
	LiveLicenses int
	LastSignInAt *time.Time // nil: never signed in
}

// likePattern turns a search box into a case-insensitive, literal LIKE pattern.
func likePattern(q string) string {
	return "%" + strings.NewReplacer(`\`, `\\`, "%", `\%`, "_", `\_`).Replace(strings.ToLower(q)) + "%"
}

func utcPtr(t *time.Time) *time.Time {
	if t == nil {
		return nil
	}
	u := t.UTC()
	return &u
}

// ListUsers pages through users, newest first. q filters by email substring,
// case-insensitive and literal.
func (s *Store) ListUsers(ctx context.Context, q string, limit, offset int) ([]AdminUser, int, error) {
	pattern := likePattern(q)
	var total int
	if err := s.pool.QueryRow(ctx, `SELECT count(*) FROM users WHERE email LIKE $1`, pattern).Scan(&total); err != nil {
		return nil, 0, err
	}
	rows, err := s.pool.Query(ctx, `
		SELECT `+userCols+`,
			(SELECT count(*) FROM licenses l WHERE l.user_id = users.id AND l.revoked_at IS NULL),
			last_sign_in_at
		FROM users WHERE email LIKE $1 ORDER BY created_at DESC, id LIMIT $2 OFFSET $3`, pattern, limit, offset)
	if err != nil {
		return nil, 0, err
	}
	defer rows.Close()
	out := []AdminUser{}
	for rows.Next() {
		var a AdminUser
		u := &a.User
		if err := rows.Scan(&u.ID, &u.Email, &u.Plan, &u.PlanRenewsAt, &u.StripeCustomerID, &u.StripeSubscriptionID, &u.CreatedAt, &a.LiveLicenses, &a.LastSignInAt); err != nil {
			return nil, 0, err
		}
		a.User = a.User.InUTC()
		a.LastSignInAt = utcPtr(a.LastSignInAt)
		out = append(out, a)
	}
	return out, total, rows.Err()
}

// Stats are the numbers on the admin dashboard.
type Stats struct {
	Users, Free, Pro, Enterprise  int
	Signups7d, SignupsToday       int // today is the current UTC day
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
			count(*) FILTER (WHERE created_at >= date_trunc('day', now() AT TIME ZONE 'UTC') AT TIME ZONE 'UTC'),
			(SELECT count(*) FROM licenses WHERE revoked_at IS NULL),
			(SELECT count(*) FROM licenses WHERE revoked_at IS NOT NULL)
		FROM users`).Scan(&st.Users, &st.Free, &st.Pro, &st.Enterprise, &st.Signups7d, &st.SignupsToday, &st.LicensesLive, &st.LicensesRevoked)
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

// AdminLicense is a license as the admin panel lists it. The full key is never included,
// only its last six characters.
type AdminLicense struct {
	ID, KeyHint, UserID, Email string
	Plan                       models.Plan
	CreatedAt                  time.Time
	ActivatedAt, RevokedAt     *time.Time
}

// LicenseFilter narrows ListLicenses. Status is "", "live" or "revoked"; Q is part of the
// owner's email; UserID is one owner.
type LicenseFilter struct {
	Status, Q, UserID string
	Limit, Offset     int
}

// ListLicenses pages through licenses, newest first.
func (s *Store) ListLicenses(ctx context.Context, f LicenseFilter) ([]AdminLicense, int, error) {
	out := []AdminLicense{}
	if f.UserID != "" && !isUUID(f.UserID) {
		return out, 0, nil
	}
	var status string
	switch f.Status {
	case "":
	case "live":
		status = "AND l.revoked_at IS NULL"
	case "revoked":
		status = "AND l.revoked_at IS NOT NULL"
	default:
		return nil, 0, fmt.Errorf("db: unknown license status %q", f.Status)
	}
	where := `FROM licenses l JOIN users u ON u.id = l.user_id
		WHERE u.email LIKE $1 AND ($2 = '' OR l.user_id::text = $2) ` + status
	args := []any{likePattern(f.Q), f.UserID}
	var total int
	if err := s.pool.QueryRow(ctx, `SELECT count(*) `+where, args...).Scan(&total); err != nil {
		return nil, 0, err
	}
	rows, err := s.pool.Query(ctx, `SELECT l.id, right(l.key, 6), l.user_id, u.email, l.plan, l.created_at, l.activated_at, l.revoked_at `+
		where+` ORDER BY l.created_at DESC, l.id LIMIT $3 OFFSET $4`, append(args, f.Limit, f.Offset)...)
	if err != nil {
		return nil, 0, err
	}
	defer rows.Close()
	for rows.Next() {
		var a AdminLicense
		if err := rows.Scan(&a.ID, &a.KeyHint, &a.UserID, &a.Email, &a.Plan, &a.CreatedAt, &a.ActivatedAt, &a.RevokedAt); err != nil {
			return nil, 0, err
		}
		a.CreatedAt = a.CreatedAt.UTC()
		a.ActivatedAt, a.RevokedAt = utcPtr(a.ActivatedAt), utcPtr(a.RevokedAt)
		out = append(out, a)
	}
	return out, total, rows.Err()
}

// RevokeLicenseByID kills any key by its id, so the admin panel never needs a full key.
// Revoking twice keeps the first time.
func (s *Store) RevokeLicenseByID(ctx context.Context, id string) (LicenseStatus, error) {
	if !isUUID(id) {
		return LicenseStatus{}, ErrUnknownLicense
	}
	return scanLicense(s.pool.QueryRow(ctx, `UPDATE licenses l SET revoked_at = coalesce(l.revoked_at, now())
		FROM users u WHERE u.id = l.user_id AND l.id = $1 RETURNING `+licenseCols, id))
}

// DayCount is the number of sign-ups on one UTC day, "YYYY-MM-DD".
type DayCount struct {
	Day   string
	Count int
}

// SignupsPerDay counts sign-ups on each of the last days UTC days, ending with now's day,
// oldest first. Days with none are included as 0.
func (s *Store) SignupsPerDay(ctx context.Context, days int, now time.Time) ([]DayCount, error) {
	now = now.UTC()
	first := time.Date(now.Year(), now.Month(), now.Day(), 0, 0, 0, 0, time.UTC).AddDate(0, 0, -(days - 1))
	end := first.AddDate(0, 0, days)
	rows, err := s.pool.Query(ctx, `SELECT to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD'), count(*)
		FROM users WHERE created_at >= $1 AND created_at < $2 GROUP BY 1`, first, end)
	if err != nil {
		return nil, err
	}
	defer rows.Close()
	counts := map[string]int{}
	for rows.Next() {
		var day string
		var n int
		if err := rows.Scan(&day, &n); err != nil {
			return nil, err
		}
		counts[day] = n
	}
	if err := rows.Err(); err != nil {
		return nil, err
	}
	out := make([]DayCount, days)
	for i := range out {
		d := first.AddDate(0, 0, i).Format("2006-01-02")
		out[i] = DayCount{Day: d, Count: counts[d]}
	}
	return out, nil
}
