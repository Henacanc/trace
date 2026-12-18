package db_test

import (
	"context"
	"errors"
	"testing"
	"time"

	"trace-server/db"
	"trace-server/db/dbtest"
	"trace-server/models"
)

func TestListUsers(t *testing.T) {
	s := db.NewStore(dbtest.New(t))
	ctx := context.Background()
	for _, e := range []string{"ana@acme.io", "bo@acme.io", "cy@other.org"} {
		s.UpsertUser(ctx, e) //nolint:errcheck
	}
	paidUser(t, s, "dee@acme.io")

	all, total, err := s.ListUsers(ctx, "", 2, 0)
	if err != nil || total != 4 || len(all) != 2 {
		t.Fatalf("page 1: %d of %d, err %v", len(all), total, err)
	}
	if all[0].Email != "dee@acme.io" {
		t.Fatalf("newest first, got %s", all[0].Email)
	}
	acme, total, _ := s.ListUsers(ctx, "ACME", 50, 0)
	if total != 3 || len(acme) != 3 {
		t.Fatalf("search is case-insensitive: %d", total)
	}
	if acme[0].LiveLicenses != 1 || acme[0].StripeCustomerID == "" {
		t.Fatalf("admin view should carry licenses and Stripe ids: %+v", acme[0])
	}
	if got, _, _ := s.ListUsers(ctx, "%", 50, 0); len(got) != 0 {
		t.Fatal("% must be matched literally")
	}
}

func TestStats(t *testing.T) {
	s := db.NewStore(dbtest.New(t))
	ctx := context.Background()
	s.UpsertUser(ctx, "a@b.c") //nolint:errcheck
	_, key := paidUser(t, s, "p@b.c")
	paidUser(t, s, "q@b.c")
	s.RevokeLicense(ctx, key, "") //nolint:errcheck

	st, err := s.Stats(ctx)
	if err != nil {
		t.Fatal(err)
	}
	if st.Users != 3 || st.Free != 1 || st.Pro != 2 || st.Enterprise != 0 || st.Signups7d != 3 ||
		st.LicensesLive != 1 || st.LicensesRevoked != 1 || st.SignupsToday != 3 {
		t.Fatalf("stats %+v", st)
	}
}

func TestSetPlan(t *testing.T) {
	s := db.NewStore(dbtest.New(t))
	ctx := context.Background()
	u, _, _ := s.UpsertUser(ctx, "a@b.c")
	got, err := s.SetPlan(ctx, u.ID, models.PlanEnterprise)
	if err != nil || got.Plan != models.PlanEnterprise {
		t.Fatalf("%+v %v", got, err)
	}
	if _, err := s.SetPlan(ctx, "00000000-0000-0000-0000-000000000000", models.PlanPro); !errors.Is(err, db.ErrUnknownUser) {
		t.Fatalf("want ErrUnknownUser, got %v", err)
	}
	if live, _ := s.HasLiveLicense(ctx, u.ID); live {
		t.Fatal("no license yet")
	}
	s.IssueLicense(ctx, u.ID, models.PlanEnterprise, fakeKey) //nolint:errcheck
	if live, _ := s.HasLiveLicense(ctx, u.ID); !live {
		t.Fatal("should have a live license")
	}
}

func TestLastSignIn(t *testing.T) {
	s := db.NewStore(dbtest.New(t))
	ctx := context.Background()
	u, _, _ := s.UpsertUser(ctx, "a@b.c")
	got, _, _ := s.ListUsers(ctx, "", 10, 0)
	if got[0].LastSignInAt != nil {
		t.Fatal("never signed in: want nil")
	}
	before := time.Now().Add(-time.Second)
	if err := s.CreateSession(ctx, "jti-1", u.ID, time.Now().Add(time.Hour)); err != nil {
		t.Fatal(err)
	}
	got, _, _ = s.ListUsers(ctx, "", 10, 0)
	if got[0].LastSignInAt == nil || got[0].LastSignInAt.Before(before) || got[0].LastSignInAt.Location() != time.UTC {
		t.Fatalf("after sign-in: %v", got[0].LastSignInAt)
	}
	// Signing out keeps the record: it is about the person, not the session.
	s.DeleteSession(ctx, "jti-1") //nolint:errcheck
	got, _, _ = s.ListUsers(ctx, "", 10, 0)
	if got[0].LastSignInAt == nil {
		t.Fatal("last sign-in must survive sign-out")
	}
}

func TestListLicenses(t *testing.T) {
	s := db.NewStore(dbtest.New(t))
	ctx := context.Background()
	p, pKey := paidUser(t, s, "p@acme.io")
	q, qKey := paidUser(t, s, "q@other.org")
	s.RevokeLicense(ctx, pKey, "") //nolint:errcheck

	all, total, err := s.ListLicenses(ctx, db.LicenseFilter{Limit: 50})
	if err != nil || total != 2 || len(all) != 2 {
		t.Fatalf("all: %d of %d, %v", len(all), total, err)
	}
	if all[0].Email != "q@other.org" {
		t.Fatalf("newest first, got %s", all[0].Email)
	}
	if all[0].KeyHint != qKey[len(qKey)-6:] || all[0].UserID != q.ID || all[0].Plan != models.PlanPro {
		t.Fatalf("license view: %+v", all[0])
	}
	live, total, _ := s.ListLicenses(ctx, db.LicenseFilter{Status: "live", Limit: 50})
	if total != 1 || live[0].Email != "q@other.org" || live[0].RevokedAt != nil {
		t.Fatalf("live: %+v", live)
	}
	rev, total, _ := s.ListLicenses(ctx, db.LicenseFilter{Status: "revoked", Limit: 50})
	if total != 1 || rev[0].UserID != p.ID || rev[0].RevokedAt == nil {
		t.Fatalf("revoked: %+v", rev)
	}
	mine, total, _ := s.ListLicenses(ctx, db.LicenseFilter{UserID: p.ID, Limit: 50})
	if total != 1 || mine[0].Email != "p@acme.io" {
		t.Fatalf("by user: %+v", mine)
	}
	acme, total, _ := s.ListLicenses(ctx, db.LicenseFilter{Q: "ACME", Limit: 50})
	if total != 1 || acme[0].Email != "p@acme.io" {
		t.Fatalf("by email: %+v", acme)
	}
	if got, total, err := s.ListLicenses(ctx, db.LicenseFilter{UserID: "not-a-uuid", Limit: 50}); err != nil || total != 0 || len(got) != 0 {
		t.Fatalf("bad user id should match nothing: %v %d %v", got, total, err)
	}
}

func TestRevokeLicenseByID(t *testing.T) {
	s := db.NewStore(dbtest.New(t))
	ctx := context.Background()
	_, key := paidUser(t, s, "a@b.c")
	st, _ := s.LicenseStatus(ctx, key)
	got, err := s.RevokeLicenseByID(ctx, st.License.ID)
	if err != nil || got.License.RevokedAt == nil || got.Email != "a@b.c" {
		t.Fatalf("%+v %v", got, err)
	}
	for _, id := range []string{"00000000-0000-0000-0000-000000000000", "nope"} {
		if _, err := s.RevokeLicenseByID(ctx, id); !errors.Is(err, db.ErrUnknownLicense) {
			t.Fatalf("%s: want ErrUnknownLicense, got %v", id, err)
		}
	}
}

func TestSignupsPerDay(t *testing.T) {
	pool := dbtest.New(t)
	s := db.NewStore(pool)
	ctx := context.Background()
	now := time.Date(2026, 12, 18, 15, 0, 0, 0, time.UTC)
	for email, at := range map[string]time.Time{
		"a@b.c": now.Add(-time.Hour),           // today
		"b@b.c": now.Add(-14 * time.Hour),      // today, 01:00
		"c@b.c": now.Add(-2 * 24 * time.Hour),  // 16 Dec
		"d@b.c": now.Add(-40 * 24 * time.Hour), // outside a 30-day window
	} {
		u, _, _ := s.UpsertUser(ctx, email)
		if _, err := pool.Exec(ctx, `UPDATE users SET created_at = $2 WHERE id = $1`, u.ID, at); err != nil {
			t.Fatal(err)
		}
	}
	days, err := s.SignupsPerDay(ctx, 30, now)
	if err != nil || len(days) != 30 {
		t.Fatalf("%d days, %v", len(days), err)
	}
	if days[0].Day != "2026-11-19" || days[29].Day != "2026-12-18" {
		t.Fatalf("window %s..%s", days[0].Day, days[29].Day)
	}
	if days[29].Count != 2 || days[27].Count != 1 || days[28].Count != 0 {
		t.Fatalf("counts: %+v", days[27:])
	}
	sum := 0
	for _, d := range days {
		sum += d.Count
	}
	if sum != 3 {
		t.Fatalf("the 40-day-old signup must fall outside: sum %d", sum)
	}
}
