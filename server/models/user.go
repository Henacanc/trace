// Package models holds the server's data types and the license key format.
package models

import (
	"errors"
	"time"
)

// Plan is what a user pays for. Team is not sold yet.
type Plan string

const (
	PlanFree       Plan = "free"
	PlanPro        Plan = "pro"
	PlanEnterprise Plan = "enterprise"
)

// ParsePlan accepts exactly "free", "pro" or "enterprise".
func ParsePlan(s string) (Plan, bool) {
	switch p := Plan(s); p {
	case PlanFree, PlanPro, PlanEnterprise:
		return p, true
	}
	return "", false
}

// User is an account. Email is stored lower-case.
type User struct {
	ID                   string     `json:"id"`
	Email                string     `json:"email"`
	Plan                 Plan       `json:"plan"`
	PlanRenewsAt         *time.Time `json:"plan_renews_at,omitempty"`
	StripeCustomerID     string     `json:"-"`
	StripeSubscriptionID string     `json:"-"`
	CreatedAt            time.Time  `json:"created_at"`
}

// InUTC returns u with its times in UTC, so the API never leaks the server's zone.
func (u User) InUTC() User {
	u.CreatedAt = u.CreatedAt.UTC()
	if u.PlanRenewsAt != nil {
		t := u.PlanRenewsAt.UTC()
		u.PlanRenewsAt = &t
	}
	return u
}

// License is a key that turns on a paid plan in the app.
type License struct {
	ID          string     `json:"id"`
	Key         string     `json:"-"` // shown once, by email; never listed
	UserID      string     `json:"user_id"`
	Plan        Plan       `json:"plan"`
	CreatedAt   time.Time  `json:"created_at"`
	ActivatedAt *time.Time `json:"activated_at,omitempty"`
	RevokedAt   *time.Time `json:"revoked_at,omitempty"`
}

// ErrNoSession means a session was signed out, expired or never existed.
var ErrNoSession = errors.New("no such session")
