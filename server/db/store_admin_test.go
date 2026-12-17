package db_test

import (
	"context"
	"errors"
	"testing"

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
		st.LicensesLive != 1 || st.LicensesRevoked != 1 {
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
