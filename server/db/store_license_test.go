package db_test

import (
	"time"

	"context"
	"errors"
	"testing"

	"trace-server/db"
	"trace-server/db/dbtest"
	"trace-server/models"
)

func paidUser(t *testing.T, s *db.Store, email string) (models.User, string) {
	t.Helper()
	ctx := context.Background()
	u, _, _ := s.UpsertUser(ctx, email)
	res, err := s.CompleteCheckout(ctx, "evt_"+email, u.ID, "cus_"+email, "sub_"+email, db.LiveSub{Pro: true, At: time.Now()}, fakeKey)
	if err != nil {
		t.Fatal(err)
	}
	return u, res.Key
}

func TestLicenseLookupAndActivate(t *testing.T) {
	s := db.NewStore(dbtest.New(t))
	ctx := context.Background()
	u, key := paidUser(t, s, "a@b.c")

	st, err := s.LicenseStatus(ctx, key)
	if err != nil || st.License.UserID != u.ID || st.UserPlan != models.PlanPro || st.License.ActivatedAt != nil {
		t.Fatalf("status %+v %v", st, err)
	}
	if _, err := s.LicenseStatus(ctx, "KEY-unknown"); !errors.Is(err, db.ErrUnknownLicense) {
		t.Fatalf("want ErrUnknownLicense, got %v", err)
	}

	first, err := s.ActivateLicense(ctx, key)
	if err != nil || first.License.ActivatedAt == nil {
		t.Fatalf("activate: %+v %v", first, err)
	}
	second, _ := s.ActivateLicense(ctx, key)
	if !second.License.ActivatedAt.Equal(*first.License.ActivatedAt) {
		t.Fatal("activating again must keep the first activation time")
	}
	if _, err := s.ActivateLicense(ctx, "KEY-unknown"); !errors.Is(err, db.ErrUnknownLicense) {
		t.Fatalf("want ErrUnknownLicense, got %v", err)
	}
}

func TestRevokeLicense(t *testing.T) {
	s := db.NewStore(dbtest.New(t))
	ctx := context.Background()
	owner, key := paidUser(t, s, "a@b.c")
	other, _ := paidUser(t, s, "x@y.z")

	if _, err := s.RevokeLicense(ctx, key, other.ID); !errors.Is(err, db.ErrUnknownLicense) {
		t.Fatalf("someone else's key: want ErrUnknownLicense, got %v", err)
	}
	st, err := s.RevokeLicense(ctx, key, owner.ID)
	if err != nil || st.License.RevokedAt == nil || st.Email != "a@b.c" {
		t.Fatalf("owner revoke: %+v %v", st, err)
	}
	again, err := s.RevokeLicense(ctx, key, "") // admin: any owner
	if err != nil || !again.License.RevokedAt.Equal(*st.License.RevokedAt) {
		t.Fatalf("revoking twice keeps the first time: %+v %v", again, err)
	}
	if got, _ := s.LicenseStatus(ctx, key); got.License.RevokedAt == nil {
		t.Fatal("status should show the revocation")
	}
}

func TestIssueLicense(t *testing.T) {
	s := db.NewStore(dbtest.New(t))
	ctx := context.Background()
	u, _, _ := s.UpsertUser(ctx, "a@b.c")
	key, err := s.IssueLicense(ctx, u.ID, models.PlanEnterprise, fakeKey)
	if err != nil {
		t.Fatal(err)
	}
	st, err := s.LicenseStatus(ctx, key)
	if err != nil || st.License.Plan != models.PlanEnterprise {
		t.Fatalf("%+v %v", st, err)
	}
	if _, err := s.IssueLicense(ctx, u.ID, models.PlanFree, fakeKey); err == nil {
		t.Fatal("free licenses don't exist")
	}
}
