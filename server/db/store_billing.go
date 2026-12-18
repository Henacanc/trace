package db

import (
	"context"
	"crypto/rand"
	"errors"
	"fmt"
	"time"

	"github.com/jackc/pgx/v5"

	"trace-server/models"
)

var (
	// ErrDuplicateEvent means this Stripe event was already applied.
	ErrDuplicateEvent = errors.New("stripe event already processed")
	// ErrUnknownUser means no user has that id.
	ErrUnknownUser = errors.New("no such user")
)

// recordEvent marks a Stripe event as applied inside tx, or returns ErrDuplicateEvent.
func recordEvent(ctx context.Context, tx pgx.Tx, id, typ string) error {
	tag, err := tx.Exec(ctx, `INSERT INTO stripe_events (id, type) VALUES ($1, $2) ON CONFLICT DO NOTHING`, id, typ)
	if err != nil {
		return err
	}
	if tag.RowsAffected() == 0 {
		return ErrDuplicateEvent
	}
	return nil
}

// RecordEvent marks a Stripe event as applied, or returns ErrDuplicateEvent.
func (s *Store) RecordEvent(ctx context.Context, id, typ string) error {
	tx, err := s.pool.Begin(ctx)
	if err != nil {
		return err
	}
	defer tx.Rollback(ctx) //nolint:errcheck
	if err := recordEvent(ctx, tx, id, typ); err != nil {
		return err
	}
	return tx.Commit(ctx)
}

// EventSeen says whether a Stripe event was already applied.
func (s *Store) EventSeen(ctx context.Context, id string) (bool, error) {
	var seen bool
	err := s.pool.QueryRow(ctx, `SELECT EXISTS (SELECT 1 FROM stripe_events WHERE id = $1)`, id).Scan(&seen)
	return seen, err
}

// OpenCheckout is the Checkout session a person was last sent to.
type OpenCheckout struct {
	SessionID string
	URL       string
	ExpiresAt time.Time
	CreatedAt time.Time
}

// WithCheckout runs decide while holding a lock on the user, so one person's Checkout
// requests run one at a time. decide gets their current plan and the Checkout they were
// last sent to (nil if none) and returns the one to send them to now; a different one
// than open is stored. Whatever decide returns is passed back, with its error.
func (s *Store) WithCheckout(ctx context.Context, userID string,
	decide func(plan models.Plan, open *OpenCheckout) (*OpenCheckout, error)) (*OpenCheckout, error) {
	if !isUUID(userID) {
		return nil, ErrUnknownUser
	}
	tx, err := s.pool.Begin(ctx)
	if err != nil {
		return nil, err
	}
	defer tx.Rollback(ctx) //nolint:errcheck
	var plan models.Plan
	err = tx.QueryRow(ctx, `SELECT plan FROM users WHERE id = $1 FOR UPDATE`, userID).Scan(&plan)
	if errors.Is(err, pgx.ErrNoRows) {
		return nil, ErrUnknownUser
	}
	if err != nil {
		return nil, err
	}
	var open *OpenCheckout
	var o OpenCheckout
	err = tx.QueryRow(ctx, `SELECT session_id, url, expires_at, created_at FROM checkout_sessions WHERE user_id = $1`,
		userID).Scan(&o.SessionID, &o.URL, &o.ExpiresAt, &o.CreatedAt)
	switch {
	case err == nil:
		open = &o
	case !errors.Is(err, pgx.ErrNoRows):
		return nil, err
	}
	next, err := decide(plan, open)
	if err != nil {
		return next, err
	}
	if next != nil && (open == nil || next.SessionID != open.SessionID) {
		if _, err := tx.Exec(ctx, `
			INSERT INTO checkout_sessions (user_id, session_id, url, expires_at, created_at) VALUES ($1, $2, $3, $4, $5)
			ON CONFLICT (user_id) DO UPDATE SET session_id = $2, url = $3, expires_at = $4, created_at = $5`,
			userID, next.SessionID, next.URL, next.ExpiresAt, next.CreatedAt); err != nil {
			return nil, err
		}
	}
	return next, tx.Commit(ctx)
}

// ForgetEvent un-records an event so Stripe's next retry applies it again. Used when a
// step after the commit (the license email) failed.
func (s *Store) ForgetEvent(ctx context.Context, id string) error {
	_, err := s.pool.Exec(ctx, `DELETE FROM stripe_events WHERE id = $1`, id)
	return err
}

// CheckoutResult says where to send which key. NewKey is false when an existing,
// unrevoked key was reused (a returning subscriber).
type CheckoutResult struct {
	Email  string
	Key    string
	NewKey bool
}

// CompleteCheckout applies a paid checkout in one transaction: records the event, moves
// the user to Pro (Enterprise stays), stores the Stripe ids, and returns the user's
// live license key, minting one with sign if there is none.
// LiveSub is Stripe's current view of a checkout's subscription, fetched at At.
type LiveSub struct {
	Pro      bool // it pays for Pro right now
	RenewsAt *time.Time
	At       time.Time
}

func (s *Store) CompleteCheckout(ctx context.Context, eventID, userID, customerID, subID string, live LiveSub,
	sign func(id [16]byte) string) (CheckoutResult, error) {
	if !isUUID(userID) {
		return CheckoutResult{}, ErrUnknownUser
	}
	tx, err := s.pool.Begin(ctx)
	if err != nil {
		return CheckoutResult{}, err
	}
	defer tx.Rollback(ctx) //nolint:errcheck
	if err := recordEvent(ctx, tx, eventID, "checkout.session.completed"); err != nil {
		return CheckoutResult{}, err
	}

	var res CheckoutResult
	if !live.Pro { // recorded, but a subscription that doesn't pay for Pro changes nothing
		return res, tx.Commit(ctx)
	}
	if _, err := tx.Exec(ctx, `DELETE FROM checkout_sessions WHERE user_id = $1`, userID); err != nil {
		return CheckoutResult{}, err
	}
	err = tx.QueryRow(ctx, `
		UPDATE users SET
			plan = CASE WHEN plan = 'enterprise' THEN plan
				WHEN stripe_synced_at > $4 THEN plan -- a fresher view already applied
				ELSE 'pro' END,
			plan_renews_at = CASE WHEN plan = 'enterprise' OR stripe_synced_at > $4 THEN plan_renews_at
				ELSE $5::timestamptz END,
			stripe_customer_id = CASE WHEN stripe_synced_at > $4 THEN stripe_customer_id ELSE $2 END,
			stripe_subscription_id = CASE WHEN stripe_synced_at > $4 THEN stripe_subscription_id ELSE $3 END,
			stripe_synced_at = greatest(stripe_synced_at, $4),
			updated_at = now()
		WHERE id = $1 RETURNING email`, userID, customerID, subID, live.At, live.RenewsAt).Scan(&res.Email)
	if errors.Is(err, pgx.ErrNoRows) {
		return CheckoutResult{}, ErrUnknownUser
	}
	if err != nil {
		return CheckoutResult{}, err
	}

	err = tx.QueryRow(ctx, `SELECT key FROM licenses WHERE user_id = $1 AND revoked_at IS NULL
		ORDER BY created_at DESC LIMIT 1`, userID).Scan(&res.Key)
	if errors.Is(err, pgx.ErrNoRows) {
		res.NewKey = true
		res.Key, err = insertLicense(ctx, tx, userID, models.PlanPro, sign)
	}
	if err != nil {
		return CheckoutResult{}, err
	}
	return res, tx.Commit(ctx)
}

// SyncSubscription applies Stripe's view of a subscription as fetched at eventAt. active keeps (or
// puts) the user on Pro until renewsAt; inactive drops them to Free.
//
// It touches the user whose current subscription is subID. Because Stripe often sends
// subscription events before checkout.session.completed, it also matches metadataUserID
// (the user_id our Checkout puts on the subscription) when that user has no subscription
// yet, or is on Free and this one is active (re-subscribing). It never changes Enterprise
// users and never applies an event older than the last one applied (Stripe does not
// deliver in order). The event is recorded either way.
func (s *Store) SyncSubscription(ctx context.Context, eventID string, eventAt time.Time,
	customerID, subID, metadataUserID string, active bool, renewsAt *time.Time) error {
	tx, err := s.pool.Begin(ctx)
	if err != nil {
		return err
	}
	defer tx.Rollback(ctx) //nolint:errcheck
	if err := recordEvent(ctx, tx, eventID, "customer.subscription"); err != nil {
		return err
	}
	if !active {
		renewsAt = nil
	}
	var userID any // NULL unless it is a well-formed id
	if isUUID(metadataUserID) {
		userID = metadataUserID
	}
	_, err = tx.Exec(ctx, `
		UPDATE users SET
			plan = CASE WHEN $3::boolean THEN 'pro' ELSE 'free' END,
			plan_renews_at = $4::timestamptz,
			stripe_synced_at = $5,
			stripe_subscription_id = $2,
			stripe_customer_id = coalesce(stripe_customer_id, $1),
			updated_at = now()
		WHERE plan <> 'enterprise'
			AND (stripe_synced_at IS NULL OR stripe_synced_at <= $5)
			AND (
				(stripe_customer_id = $1 AND stripe_subscription_id = $2)
				OR (id = $6::uuid AND (stripe_subscription_id IS NULL OR stripe_subscription_id = $2
					OR (plan = 'free' AND $3::boolean)))
			)`,
		customerID, subID, active, renewsAt, eventAt, userID)
	if err != nil {
		return err
	}
	return tx.Commit(ctx)
}

// UserByID returns a user or ErrUnknownUser.
func (s *Store) UserByID(ctx context.Context, id string) (models.User, error) {
	if !isUUID(id) {
		return models.User{}, ErrUnknownUser
	}
	u, err := scanUser(s.pool.QueryRow(ctx, `SELECT `+userCols+` FROM users WHERE id = $1`, id))
	if errors.Is(err, pgx.ErrNoRows) {
		return models.User{}, ErrUnknownUser
	}
	return u, err
}

// newUUID returns random version-4 UUID bytes.
func newUUID() ([16]byte, error) {
	var b [16]byte
	if _, err := rand.Read(b[:]); err != nil {
		return b, err
	}
	b[6] = b[6]&0x0f | 0x40
	b[8] = b[8]&0x3f | 0x80
	return b, nil
}

func formatUUID(b [16]byte) string {
	return fmt.Sprintf("%x-%x-%x-%x-%x", b[0:4], b[4:6], b[6:8], b[8:10], b[10:16])
}
