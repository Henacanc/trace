package db_test

import (
	"context"
	"encoding/hex"
	"errors"
	"testing"
	"time"

	"trace-server/db"
	"trace-server/db/dbtest"
	"trace-server/models"
)

// fakeKey stands in for the Ed25519 signer: the key just names the license id.
func fakeKey(id [16]byte) string { return "KEY-" + hex.EncodeToString(id[:]) }

func userPlan(t *testing.T, s *db.Store, id string) (plan, sub string, renews *time.Time) {
	t.Helper()
	err := s.Pool().QueryRow(context.Background(),
		`SELECT plan, coalesce(stripe_subscription_id, ''), plan_renews_at FROM users WHERE id = $1`, id).Scan(&plan, &sub, &renews)
	if err != nil {
		t.Fatal(err)
	}
	return
}

func TestCompleteCheckout(t *testing.T) {
	s := db.NewStore(dbtest.New(t))
	ctx := context.Background()
	u, _, _ := s.UpsertUser(ctx, "a@b.c")

	res, err := s.CompleteCheckout(ctx, "evt_1", u.ID, "cus_1", "sub_1", db.LiveSub{Pro: true, At: t0}, fakeKey)
	if err != nil {
		t.Fatal(err)
	}
	if res.Email != "a@b.c" || res.Key == "" || !res.NewKey {
		t.Fatalf("result %+v", res)
	}
	if plan, sub, _ := userPlan(t, s, u.ID); plan != "pro" || sub != "sub_1" {
		t.Fatalf("plan %s sub %s", plan, sub)
	}
	var licPlan string
	var keyID string
	if err := s.Pool().QueryRow(ctx, `SELECT plan, replace(id::text, '-', '') FROM licenses WHERE key = $1 AND user_id = $2`, res.Key, u.ID).Scan(&licPlan, &keyID); err != nil || licPlan != "pro" {
		t.Fatalf("license row: plan %q err %v", licPlan, err)
	}
	if res.Key != "KEY-"+keyID {
		t.Fatalf("the signed id must be the row id: key %s row %s", res.Key, keyID)
	}

	if _, err := s.CompleteCheckout(ctx, "evt_1", u.ID, "cus_1", "sub_1", db.LiveSub{Pro: true, At: t0}, fakeKey); !errors.Is(err, db.ErrDuplicateEvent) {
		t.Fatalf("same event twice: want ErrDuplicateEvent, got %v", err)
	}
	again, err := s.CompleteCheckout(ctx, "evt_2", u.ID, "cus_1", "sub_2", db.LiveSub{Pro: true, At: t0}, fakeKey)
	if err != nil || again.Key != res.Key || again.NewKey {
		t.Fatalf("re-subscribing should resend the same key: %+v %v", again, err)
	}

	s.Pool().Exec(ctx, `UPDATE licenses SET revoked_at = now()`) //nolint:errcheck
	fresh, err := s.CompleteCheckout(ctx, "evt_3", u.ID, "cus_1", "sub_3", db.LiveSub{Pro: true, At: t0}, fakeKey)
	if err != nil || fresh.Key == res.Key || !fresh.NewKey {
		t.Fatalf("a revoked key must not be resent: %+v %v", fresh, err)
	}
}

func TestCompleteCheckoutUnknownUserIsNotRecorded(t *testing.T) {
	s := db.NewStore(dbtest.New(t))
	ctx := context.Background()
	for _, id := range []string{"00000000-0000-0000-0000-000000000000", "garbage", ""} {
		if _, err := s.CompleteCheckout(ctx, "evt_x", id, "cus_1", "sub_1", db.LiveSub{Pro: true, At: t0}, fakeKey); !errors.Is(err, db.ErrUnknownUser) {
			t.Fatalf("user %q: want ErrUnknownUser, got %v", id, err)
		}
	}
	var n int
	s.Pool().QueryRow(ctx, `SELECT count(*) FROM stripe_events`).Scan(&n) //nolint:errcheck
	if n != 0 {
		t.Fatal("a failed event must stay unrecorded so Stripe's retry can apply it")
	}
}

func TestSyncSubscription(t *testing.T) {
	s := db.NewStore(dbtest.New(t))
	ctx := context.Background()
	u, _, _ := s.UpsertUser(ctx, "a@b.c")
	s.CompleteCheckout(ctx, "evt_1", u.ID, "cus_1", "sub_1", db.LiveSub{Pro: true, At: t0}, fakeKey) //nolint:errcheck
	at := func(min int) time.Time { return t0.Add(time.Duration(min) * time.Minute) }

	end := time.Date(2027, 1, 17, 0, 0, 0, 0, time.UTC)
	if err := s.SyncSubscription(ctx, "evt_2", at(1), "cus_1", "sub_1", "", true, &end); err != nil {
		t.Fatal(err)
	}
	if plan, _, renews := userPlan(t, s, u.ID); plan != "pro" || renews == nil || !renews.Equal(end) {
		t.Fatalf("active: plan %s renews %v", plan, renews)
	}
	if err := s.SyncSubscription(ctx, "evt_2", at(1), "cus_1", "sub_1", "", false, nil); !errors.Is(err, db.ErrDuplicateEvent) {
		t.Fatalf("want ErrDuplicateEvent, got %v", err)
	}
	if err := s.SyncSubscription(ctx, "evt_3", at(3), "cus_1", "sub_1", "", false, nil); err != nil {
		t.Fatal(err)
	}
	if plan, _, renews := userPlan(t, s, u.ID); plan != "free" || renews != nil {
		t.Fatalf("ended: plan %s renews %v", plan, renews)
	}

	// Stripe does not promise order: an "active" created before the cancel is stale.
	if err := s.SyncSubscription(ctx, "evt_late", at(2), "cus_1", "sub_1", "", true, &end); err != nil {
		t.Fatal(err)
	}
	if plan, _, _ := userPlan(t, s, u.ID); plan != "free" {
		t.Fatalf("a stale event re-activated the plan: %s", plan)
	}
	// A newer event for the same subscription (it was paid after all) does apply.
	if err := s.SyncSubscription(ctx, "evt_4", at(4), "cus_1", "sub_1", "", true, &end); err != nil {
		t.Fatal(err)
	}
	if plan, _, _ := userPlan(t, s, u.ID); plan != "pro" {
		t.Fatalf("reactivation ignored: %s", plan)
	}

	// Events for an old subscription must not touch the current one.
	s.CompleteCheckout(ctx, "evt_5", u.ID, "cus_1", "sub_new", db.LiveSub{Pro: true, At: at(5)}, fakeKey) //nolint:errcheck
	if err := s.SyncSubscription(ctx, "evt_6", at(9), "cus_1", "sub_1", "", false, nil); err != nil {
		t.Fatal(err)
	}
	if plan, sub, _ := userPlan(t, s, u.ID); plan != "pro" || sub != "sub_new" {
		t.Fatalf("old subscription ending downgraded the new one: %s %s", plan, sub)
	}

	// Enterprise is set by hand; Stripe never changes it.
	s.Pool().Exec(ctx, `UPDATE users SET plan = 'enterprise'`) //nolint:errcheck
	if err := s.SyncSubscription(ctx, "evt_7", at(10), "cus_1", "sub_new", "", false, nil); err != nil {
		t.Fatal(err)
	}
	if plan, _, _ := userPlan(t, s, u.ID); plan != string(models.PlanEnterprise) {
		t.Fatalf("enterprise was changed to %s", plan)
	}

	// Unknown customers are recorded and ignored.
	if err := s.SyncSubscription(ctx, "evt_8", at(11), "cus_nobody", "sub_9", "", true, &end); err != nil {
		t.Fatal(err)
	}
}

func TestSubscriptionEventBeforeCheckoutUsesMetadataUser(t *testing.T) {
	s := db.NewStore(dbtest.New(t))
	ctx := context.Background()
	u, _, _ := s.UpsertUser(ctx, "a@b.c")
	end := time.Date(2027, 1, 17, 0, 0, 0, 0, time.UTC)

	// Stripe often sends subscription.created before checkout.session.completed.
	if err := s.SyncSubscription(ctx, "evt_sub", t0, "cus_1", "sub_1", u.ID, true, &end); err != nil {
		t.Fatal(err)
	}
	if plan, sub, renews := userPlan(t, s, u.ID); plan != "pro" || sub != "sub_1" || renews == nil || !renews.Equal(end) {
		t.Fatalf("early event lost: plan %s sub %q renews %v", plan, sub, renews)
	}
	res, err := s.CompleteCheckout(ctx, "evt_co", u.ID, "cus_1", "sub_1", db.LiveSub{Pro: true, RenewsAt: &end, At: t0}, fakeKey)
	if err != nil || !res.NewKey {
		t.Fatalf("checkout after the early event: %+v %v", res, err)
	}
	if _, _, renews := userPlan(t, s, u.ID); renews == nil {
		t.Fatal("checkout must not clear the renewal date")
	}

	// Re-subscribing after the first subscription ended: the new one's early event applies.
	s.SyncSubscription(ctx, "evt_end", t0.Add(time.Minute), "cus_1", "sub_1", u.ID, false, nil) //nolint:errcheck
	if err := s.SyncSubscription(ctx, "evt_sub2", t0.Add(2*time.Minute), "cus_1", "sub_2", u.ID, true, &end); err != nil {
		t.Fatal(err)
	}
	if plan, sub, _ := userPlan(t, s, u.ID); plan != "pro" || sub != "sub_2" {
		t.Fatalf("re-subscribe: plan %s sub %s", plan, sub)
	}
	// While on sub_2, a late event for sub_1 carrying the same user id changes nothing.
	s.SyncSubscription(ctx, "evt_old", t0.Add(3*time.Minute), "cus_1", "sub_1", u.ID, false, nil) //nolint:errcheck
	if plan, sub, _ := userPlan(t, s, u.ID); plan != "pro" || sub != "sub_2" {
		t.Fatalf("old subscription touched the new one: plan %s sub %s", plan, sub)
	}
	// A malformed metadata user id is ignored, not an error.
	if err := s.SyncSubscription(ctx, "evt_bad", t0.Add(4*time.Minute), "cus_x", "sub_x", "nope", true, &end); err != nil {
		t.Fatal(err)
	}
}

func TestForgetEventAllowsRetry(t *testing.T) {
	s := db.NewStore(dbtest.New(t))
	ctx := context.Background()
	u, _, _ := s.UpsertUser(ctx, "a@b.c")
	s.CompleteCheckout(ctx, "evt_1", u.ID, "cus_1", "sub_1", db.LiveSub{Pro: true, At: t0}, fakeKey) //nolint:errcheck
	if err := s.ForgetEvent(ctx, "evt_1"); err != nil {
		t.Fatal(err)
	}
	if _, err := s.CompleteCheckout(ctx, "evt_1", u.ID, "cus_1", "sub_1", db.LiveSub{Pro: true, At: t0}, fakeKey); err != nil {
		t.Fatalf("after ForgetEvent the event should apply again: %v", err)
	}
}

func TestUserByID(t *testing.T) {
	s := db.NewStore(dbtest.New(t))
	ctx := context.Background()
	u, _, _ := s.UpsertUser(ctx, "a@b.c")
	got, err := s.UserByID(ctx, u.ID)
	if err != nil || got.Email != "a@b.c" {
		t.Fatalf("%+v %v", got, err)
	}
	if _, err := s.UserByID(ctx, "nope"); !errors.Is(err, db.ErrUnknownUser) {
		t.Fatalf("want ErrUnknownUser, got %v", err)
	}
}
