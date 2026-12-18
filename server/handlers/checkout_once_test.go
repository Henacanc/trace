package handlers

import (
	"context"
	"sync"
	"testing"
	"time"

	"trace-server/billing"
)

// F17: one person, one Pro subscription. A second click, a second tab or a retry must
// never open a second payable Checkout, and a duplicate that gets paid anyway is
// cancelled and refunded instead of billed alongside the first.

func (e *env) checkout(tok string) resp {
	e.t.Helper()
	return e.do("POST", "/billing/checkout", map[string]any{"plan": "pro"}, "Authorization", "Bearer "+tok)
}

func TestRepeatCheckoutReusesTheOpenSession(t *testing.T) {
	e := newEnv(t)
	tok := e.signIn("a@example.com")
	first := e.checkout(tok).want(t, 200).body["url"]
	second := e.checkout(tok).want(t, 200).body["url"]
	if first != second || e.pay.started != 1 {
		t.Fatalf("second click opened another Checkout: %v %v (started %d)", first, second, e.pay.started)
	}
	if exp := e.pay.checkout.ExpiresAt; exp.Before(e.now.Add(30*time.Minute)) || exp.After(e.now.Add(time.Hour)) {
		t.Fatalf("Checkout should expire soon after Stripe's 30-minute minimum, got %v", exp)
	}
}

func TestConcurrentCheckoutsStartOneSession(t *testing.T) {
	e := newEnv(t)
	tok := e.signIn("a@example.com")
	var wg sync.WaitGroup
	urls := make([]any, 8)
	codes := make([]int, 8)
	for i := range urls {
		wg.Add(1)
		go func(i int) {
			defer wg.Done()
			r := e.checkout(tok)
			codes[i], urls[i] = r.Code, r.body["url"]
		}(i)
	}
	wg.Wait()
	for i := range urls {
		if codes[i] != 200 || urls[i] != urls[0] {
			t.Fatalf("request %d: %d %v, want 200 %v", i, codes[i], urls[i], urls[0])
		}
	}
	if e.pay.started != 1 {
		t.Fatalf("%d Checkout sessions started for one person", e.pay.started)
	}
}

func TestCheckoutRefusedWhileAPaymentIsBeingConfirmed(t *testing.T) {
	e := newEnv(t)
	tok := e.signIn("a@example.com")
	e.checkout(tok).want(t, 200)
	e.pay.setSession("cs_1", "complete") // paid; the webhook hasn't arrived yet
	e.checkout(tok).want(t, 409)
	if e.pay.started != 1 {
		t.Fatal("a paid Checkout must not be followed by another one")
	}
}

func TestCheckoutAfterAnExpiredSessionStartsANewOne(t *testing.T) {
	e := newEnv(t)
	tok := e.signIn("a@example.com")
	e.checkout(tok).want(t, 200)
	e.pay.setSession("cs_1", "expired")
	if url := e.checkout(tok).want(t, 200).body["url"]; url != "https://checkout.stripe.test/c/2" || e.pay.started != 2 {
		t.Fatalf("got %v, started %d", url, e.pay.started)
	}
}

func TestStripeDownWhileCheckingTheOpenSession(t *testing.T) {
	e := newEnv(t)
	tok := e.signIn("a@example.com")
	e.checkout(tok).want(t, 200)
	e.pay.fail = true
	e.checkout(tok).want(t, 502)
	e.pay.fail = false
	if e.checkout(tok).want(t, 200).body["url"] != "https://checkout.stripe.test/c/1" || e.pay.started != 1 {
		t.Fatal("after Stripe recovers, the same open session is reused")
	}
}

func TestResubscribingAfterCancelIsNotBlocked(t *testing.T) {
	e := newEnv(t)
	tok := e.signIn("a@example.com")
	uid := e.userID(tok)
	e.checkout(tok).want(t, 200)
	e.pay.setSession("cs_1", "complete")
	e.webhook("evt_1", "checkout.session.completed", e.now, checkoutObject(uid), "whsec_test").want(t, 200)
	e.webhook("evt_2", "customer.subscription.deleted", e.now.Add(time.Minute), subObject("canceled", 0), "whsec_test").want(t, 200)
	e.checkout(tok).want(t, 200)
	if e.pay.started != 2 {
		t.Fatalf("a cancelled subscriber can buy again; started %d", e.pay.started)
	}
}

func TestPaidSessionWhoseWebhookNeverCameStopsBlockingLater(t *testing.T) {
	e := newEnv(t)
	tok := e.signIn("a@example.com")
	e.checkout(tok).want(t, 200)
	e.pay.setSession("cs_1", "complete")
	e.now = e.now.Add(3 * time.Hour)
	e.checkout(tok).want(t, 200)
}

func dupCheckout(uid, session, sub string) map[string]any {
	return map[string]any{
		"id": session, "object": "checkout.session", "mode": "subscription", "payment_status": "paid",
		"client_reference_id": uid, "customer": "cus_1", "subscription": sub,
	}
}

func (e *env) stripeSubOf(uid string) (string, string) {
	e.t.Helper()
	u, err := e.store.UserByID(context.Background(), uid)
	if err != nil {
		e.t.Fatal(err)
	}
	return string(u.Plan), u.StripeSubscriptionID
}

func TestDuplicatePaidSubscriptionIsCancelledAndRefunded(t *testing.T) {
	e := newEnv(t)
	tok := e.signIn("a@example.com")
	uid := e.userID(tok)
	e.webhook("evt_1", "checkout.session.completed", e.now, checkoutObject(uid), "whsec_test").want(t, 200)
	firstKey := e.mail.licenses["a@example.com"]

	// A second Checkout for the same person is paid too.
	e.webhook("evt_2", "checkout.session.completed", e.now.Add(time.Minute), dupCheckout(uid, "cs_2", "sub_2"), "whsec_test").want(t, 200)
	if len(e.pay.cancelled) != 1 || e.pay.cancelled[0] != "sub_2" {
		t.Fatalf("duplicate not cancelled and refunded: %v", e.pay.cancelled)
	}
	if plan, sub := e.stripeSubOf(uid); plan != "pro" || sub != "sub_1" {
		t.Fatalf("the first subscription must stay the account's: %s %s", plan, sub)
	}
	if e.mail.licenses["a@example.com"] != firstKey {
		t.Fatal("no new key for a refunded duplicate")
	}

	// Stripe retries the event: no second cancel.
	e.webhook("evt_2", "checkout.session.completed", e.now.Add(time.Minute), dupCheckout(uid, "cs_2", "sub_2"), "whsec_test").want(t, 200)
	if len(e.pay.cancelled) != 1 {
		t.Fatalf("retry cancelled again: %v", e.pay.cancelled)
	}

	// The duplicate's own deletion event must not drop the person to Free.
	del := subObject("canceled", 0)
	del["id"] = "sub_2"
	del["metadata"] = map[string]any{"user_id": uid}
	e.webhook("evt_3", "customer.subscription.deleted", e.now.Add(2*time.Minute), del, "whsec_test").want(t, 200)
	if plan, sub := e.stripeSubOf(uid); plan != "pro" || sub != "sub_1" {
		t.Fatalf("duplicate's cancellation touched the account: %s %s", plan, sub)
	}
}

func TestDuplicateCancelFailureIsRetried(t *testing.T) {
	e := newEnv(t)
	tok := e.signIn("a@example.com")
	uid := e.userID(tok)
	e.webhook("evt_1", "checkout.session.completed", e.now, checkoutObject(uid), "whsec_test").want(t, 200)
	e.pay.failCancel = true
	e.webhook("evt_2", "checkout.session.completed", e.now, dupCheckout(uid, "cs_2", "sub_2"), "whsec_test").want(t, 500)
	e.pay.failCancel = false
	e.webhook("evt_2", "checkout.session.completed", e.now, dupCheckout(uid, "cs_2", "sub_2"), "whsec_test").want(t, 200)
	if len(e.pay.cancelled) != 1 {
		t.Fatalf("Stripe's retry must cancel the duplicate: %v", e.pay.cancelled)
	}
}

// Buying again after the first subscription really ended is not a duplicate.
func TestNewSubscriptionAfterTheOldOneEndedIsKept(t *testing.T) {
	e := newEnv(t)
	tok := e.signIn("a@example.com")
	uid := e.userID(tok)
	e.webhook("evt_1", "checkout.session.completed", e.now, checkoutObject(uid), "whsec_test").want(t, 200)
	e.pay.setSub(billing.Sub{ID: "sub_1", Customer: "cus_1", Status: "canceled", UserID: uid, PriceIDs: []string{"price_pro"}})
	e.webhook("evt_2", "checkout.session.completed", e.now.Add(time.Minute), dupCheckout(uid, "cs_2", "sub_2"), "whsec_test").want(t, 200)
	if len(e.pay.cancelled) != 0 {
		t.Fatalf("a real new subscription was refunded: %v", e.pay.cancelled)
	}
	if plan, sub := e.stripeSubOf(uid); plan != "pro" || sub != "sub_2" {
		t.Fatalf("new subscription not applied: %s %s", plan, sub)
	}
}
