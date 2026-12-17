package handlers

import (
	"context"
	"encoding/json"
	"fmt"
	"net/http/httptest"
	"strings"
	"testing"
	"time"

	"github.com/stripe/stripe-go/v76/webhook"

	"trace-server/billing"
	"trace-server/models"
)

// newer Stripe API versions put current_period_end on the items only.
const apiVersion = "2025-03-31.basil"

func (e *env) userID(tok string) string {
	e.t.Helper()
	r := e.do("GET", "/auth/me", nil, "Authorization", "Bearer "+tok).want(e.t, 200)
	return r.body["user"].(map[string]any)["id"].(string)
}

// webhook posts a Stripe event signed with secret.
func (e *env) webhook(id, typ string, created time.Time, object map[string]any, secret string) resp {
	e.t.Helper()
	e.pay.mirror(typ, object)
	payload, _ := json.Marshal(map[string]any{
		"id": id, "object": "event", "type": typ, "api_version": apiVersion,
		"created": created.Unix(), "data": map[string]any{"object": object},
	})
	signed := webhook.GenerateTestSignedPayload(&webhook.UnsignedPayload{Payload: payload, Secret: secret, Timestamp: time.Now()})
	return e.do("POST", "/billing/webhook", string(payload), "Stripe-Signature", signed.Header)
}

func checkoutObject(userID string) map[string]any {
	return map[string]any{
		"id": "cs_1", "object": "checkout.session", "mode": "subscription", "payment_status": "paid",
		"client_reference_id": userID, "customer": "cus_1", "subscription": "sub_1",
	}
}

func subObject(status string, periodEnd int64) map[string]any {
	return map[string]any{
		"id": "sub_1", "object": "subscription", "customer": "cus_1", "status": status,
		"items": map[string]any{"object": "list", "data": []any{map[string]any{"id": "si_1", "current_period_end": periodEnd}}},
	}
}

func TestCheckoutNeedsSignIn(t *testing.T) {
	e := newEnv(t)
	e.do("POST", "/billing/checkout", map[string]any{"plan": "pro"}).want(t, 401)
	e.do("POST", "/billing/portal", nil).want(t, 401)
}

func TestCheckoutPro(t *testing.T) {
	e := newEnv(t)
	tok := e.signIn("a@example.com")
	r := e.do("POST", "/billing/checkout", map[string]any{"plan": "pro"}, "Authorization", "Bearer "+tok).want(t, 200)
	if r.body["url"] != "https://checkout.stripe.test/c/1" {
		t.Fatalf("body %s", r.Body)
	}
	c := e.pay.checkout
	if c.UserID != e.userID(tok) || c.Email != "a@example.com" || c.PriceID != "price_pro" || c.CustomerID != "" {
		t.Fatalf("checkout %+v", c)
	}
	if c.SuccessURL != "http://localhost:8080/signup/?step=done&plan=pro" || c.CancelURL != "http://localhost:8080/signup/?step=plan" {
		t.Fatalf("return URLs %q %q", c.SuccessURL, c.CancelURL)
	}
}

func TestCheckoutOtherPlans(t *testing.T) {
	e := newEnv(t)
	tok := e.signIn("a@example.com")
	auth := []string{"Authorization", "Bearer " + tok}
	r := e.do("POST", "/billing/checkout", map[string]any{"plan": "free"}, auth...).want(t, 200)
	if _, has := r.body["url"]; has || e.pay.checkout != nil {
		t.Fatalf("free needs no checkout: %s", r.Body)
	}
	if !strings.Contains(e.do("POST", "/billing/checkout", map[string]any{"plan": "enterprise"}, auth...).want(t, 400).body["error"].(string), "hello@usetrace.dev") {
		t.Fatal("enterprise should point to the contact address")
	}
	if !strings.Contains(e.do("POST", "/billing/checkout", map[string]any{"plan": "team"}, auth...).want(t, 400).body["error"].(string), "coming soon") {
		t.Fatal("team should say coming soon")
	}
	e.do("POST", "/billing/checkout", map[string]any{"plan": "gold"}, auth...).want(t, 400)
	e.pay.fail = true
	e.do("POST", "/billing/checkout", map[string]any{"plan": "pro"}, auth...).want(t, 502)
}

func TestWebhookRejectsBadSignature(t *testing.T) {
	e := newEnv(t)
	e.webhook("evt_1", "checkout.session.completed", e.now, checkoutObject("x"), "whsec_wrong").want(t, 400)
	e.do("POST", "/billing/webhook", `{"id":"evt_1"}`).want(t, 400)
}

func TestPaidCheckoutMakesProAndEmailsAValidKey(t *testing.T) {
	e := newEnv(t)
	tok := e.signIn("a@example.com")
	uid := e.userID(tok)
	e.webhook("evt_1", "checkout.session.completed", e.now, checkoutObject(uid), "whsec_test").want(t, 200)

	me := e.do("GET", "/auth/me", nil, "Authorization", "Bearer "+tok).want(t, 200)
	if me.body["user"].(map[string]any)["plan"] != "pro" {
		t.Fatalf("plan not pro: %s", me.Body)
	}
	key := e.mail.licenses["a@example.com"]
	p, err := models.ParseKey(key, e.srv.Signer.PublicKey())
	if err != nil || p.Plan != models.PlanPro {
		t.Fatalf("emailed key %q does not verify: %v", key, err)
	}

	// Stripe retries: the same event must not send a second email.
	delete(e.mail.licenses, "a@example.com")
	e.webhook("evt_1", "checkout.session.completed", e.now, checkoutObject(uid), "whsec_test").want(t, 200)
	if _, sent := e.mail.licenses["a@example.com"]; sent {
		t.Fatal("a replayed event sent the key again")
	}

	// Portal now works for this customer.
	r := e.do("POST", "/billing/portal", nil, "Authorization", "Bearer "+tok).want(t, 200)
	if r.body["url"] != "https://billing.stripe.test/p/1" || e.pay.portal != [2]string{"cus_1", "http://localhost:8080/"} {
		t.Fatalf("portal %s %v", r.Body, e.pay.portal)
	}
	// And a second checkout is refused.
	e.do("POST", "/billing/checkout", map[string]any{"plan": "pro"}, "Authorization", "Bearer "+tok).want(t, 409)
}

func TestLicenseEmailFailureIsRetriedByStripe(t *testing.T) {
	e := newEnv(t)
	uid := e.userID(e.signIn("a@example.com"))
	e.mail.fail = true
	e.webhook("evt_1", "checkout.session.completed", e.now, checkoutObject(uid), "whsec_test").want(t, 500)
	e.mail.fail = false
	e.webhook("evt_1", "checkout.session.completed", e.now, checkoutObject(uid), "whsec_test").want(t, 200)
	if e.mail.licenses["a@example.com"] == "" {
		t.Fatal("the retry should deliver the key")
	}
	var n int
	e.store.Pool().QueryRow(context.Background(), `SELECT count(*) FROM licenses`).Scan(&n) //nolint:errcheck
	if n != 1 {
		t.Fatalf("the retry must reuse the first key, have %d licenses", n)
	}
}

func TestCheckoutEventsThatAreNotOurs(t *testing.T) {
	e := newEnv(t)
	obj := checkoutObject("00000000-0000-0000-0000-000000000000")
	e.webhook("evt_1", "checkout.session.completed", e.now, obj, "whsec_test").want(t, 200)
	obj = checkoutObject("")
	e.webhook("evt_2", "checkout.session.completed", e.now, obj, "whsec_test").want(t, 200)
	obj["mode"] = "payment"
	e.webhook("evt_3", "checkout.session.completed", e.now, obj, "whsec_test").want(t, 200)
	if len(e.mail.licenses) != 0 {
		t.Fatal("no key should be sent")
	}
}

func TestSubscriptionEventsKeepPlanInSync(t *testing.T) {
	e := newEnv(t)
	tok := e.signIn("a@example.com")
	uid := e.userID(tok)
	e.webhook("evt_1", "checkout.session.completed", e.now, checkoutObject(uid), "whsec_test").want(t, 200)
	plan := func() map[string]any {
		return e.do("GET", "/auth/me", nil, "Authorization", "Bearer "+tok).want(t, 200).body["user"].(map[string]any)
	}

	end := time.Date(2027, 1, 17, 12, 0, 0, 0, time.UTC)
	e.webhook("evt_2", "customer.subscription.updated", e.now.Add(time.Minute), subObject("active", end.Unix()), "whsec_test").want(t, 200)
	if u := plan(); u["plan"] != "pro" || u["plan_renews_at"] != end.Format(time.RFC3339) {
		t.Fatalf("after update: %v", u)
	}
	e.webhook("evt_3", "customer.subscription.updated", e.now.Add(2*time.Minute), subObject("past_due", end.Unix()), "whsec_test").want(t, 200)
	if plan()["plan"] != "pro" {
		t.Fatal("past_due keeps Pro while Stripe retries the card")
	}
	e.webhook("evt_4", "customer.subscription.deleted", e.now.Add(3*time.Minute), subObject("canceled", end.Unix()), "whsec_test").want(t, 200)
	if u := plan(); u["plan"] != "free" || u["plan_renews_at"] != nil {
		t.Fatalf("after delete: %v", u)
	}
	e.webhook("evt_5", "invoice.payment_failed", e.now, map[string]any{"id": "in_1", "object": "invoice", "customer": "cus_1"}, "whsec_test").want(t, 200)
	e.webhook("evt_6", "customer.created", e.now, map[string]any{"id": "cus_2", "object": "customer"}, "whsec_test").want(t, 200)
}

func TestSubscriptionCreatedBeforeCheckoutKeepsRenewalDate(t *testing.T) {
	e := newEnv(t)
	tok := e.signIn("a@example.com")
	uid := e.userID(tok)
	end := time.Date(2027, 1, 17, 12, 0, 0, 0, time.UTC)
	sub := subObject("active", end.Unix())
	sub["metadata"] = map[string]any{"user_id": uid}
	e.webhook("evt_sub", "customer.subscription.created", e.now, sub, "whsec_test").want(t, 200)
	e.webhook("evt_co", "checkout.session.completed", e.now, checkoutObject(uid), "whsec_test").want(t, 200)
	u := e.do("GET", "/auth/me", nil, "Authorization", "Bearer "+tok).want(t, 200).body["user"].(map[string]any)
	if u["plan"] != "pro" || u["plan_renews_at"] != end.Format(time.RFC3339) || e.mail.licenses["a@example.com"] == "" {
		t.Fatalf("early subscription event lost: %v", u)
	}
}

func TestPortalWithoutBilling(t *testing.T) {
	e := newEnv(t)
	tok := e.signIn("a@example.com")
	e.do("POST", "/billing/portal", nil, "Authorization", "Bearer "+tok).want(t, 400)
}

func TestWebhookBodyLimit(t *testing.T) {
	e := newEnv(t)
	big := fmt.Sprintf(`{"pad":"%s"}`, strings.Repeat("x", 300<<10))
	r := httptest.NewRequest("POST", "/billing/webhook", strings.NewReader(big))
	r.Header.Set("Content-Type", "application/json; charset=utf-8") // as Stripe sends it
	w := httptest.NewRecorder()
	e.h.ServeHTTP(w, r)
	if w.Code != 413 {
		t.Fatalf("want 413, got %d", w.Code)
	}
}

// Stripe's own record of the subscription decides the plan, not the event's (possibly
// stale) copy: a late checkout event must not revive a cancelled subscription.
func TestLateCheckoutEventDoesNotRevivePro(t *testing.T) {
	e := newEnv(t)
	tok := e.signIn("a@example.com")
	uid := e.userID(tok)
	e.pay.setSub(billing.Sub{ID: "sub_1", Customer: "cus_1", Status: "canceled", UserID: uid, PriceIDs: []string{"price_pro"}})
	e.webhook("evt_late", "checkout.session.completed", e.now, checkoutObject(uid), "whsec_test").want(t, 200)
	u := e.do("GET", "/auth/me", nil, "Authorization", "Bearer "+tok).want(t, 200).body["user"].(map[string]any)
	if u["plan"] != "free" || e.mail.licenses["a@example.com"] != "" {
		t.Fatalf("a cancelled subscription became Pro: %v", u)
	}
}

func TestSubscriptionEventsApplyStripesCurrentState(t *testing.T) {
	e := newEnv(t)
	tok := e.signIn("a@example.com")
	uid := e.userID(tok)
	e.webhook("evt_1", "checkout.session.completed", e.now, checkoutObject(uid), "whsec_test").want(t, 200)
	// Two events in the same second; the "active" one arrives last, but Stripe says canceled.
	e.pay.setSub(billing.Sub{ID: "sub_1", Customer: "cus_1", Status: "canceled", UserID: uid, PriceIDs: []string{"price_pro"}})
	e.pay.frozen = true
	at := e.now.Add(time.Minute)
	e.webhook("evt_2", "customer.subscription.deleted", at, subObject("canceled", 0), "whsec_test").want(t, 200)
	e.webhook("evt_3", "customer.subscription.updated", at, subObject("active", at.Add(720*time.Hour).Unix()), "whsec_test").want(t, 200)
	if p := e.do("GET", "/auth/me", nil, "Authorization", "Bearer "+tok).want(t, 200).body["user"].(map[string]any)["plan"]; p != "free" {
		t.Fatalf("plan %v, want free", p)
	}
}

func TestOnlyOurPriceGivesPro(t *testing.T) {
	e := newEnv(t)
	tok := e.signIn("a@example.com")
	uid := e.userID(tok)
	e.pay.setSub(billing.Sub{ID: "sub_1", Customer: "cus_1", Status: "active", UserID: uid, PriceIDs: []string{"price_cheap"}})
	e.webhook("evt_1", "checkout.session.completed", e.now, checkoutObject(uid), "whsec_test").want(t, 200)
	if p := e.do("GET", "/auth/me", nil, "Authorization", "Bearer "+tok).want(t, 200).body["user"].(map[string]any)["plan"]; p != "free" || e.mail.licenses["a@example.com"] != "" {
		t.Fatalf("another price gave plan %v", p)
	}
}

func TestStripeUnreachableIsRetried(t *testing.T) {
	e := newEnv(t)
	uid := e.userID(e.signIn("a@example.com"))
	e.pay.fail = true
	e.webhook("evt_1", "checkout.session.completed", e.now, checkoutObject(uid), "whsec_test").want(t, 500)
	e.webhook("evt_2", "customer.subscription.updated", e.now, subObject("active", 0), "whsec_test").want(t, 500)
}

func (e *env) stripeIDs(uid string) (string, string) {
	e.t.Helper()
	var cus, sub *string
	e.store.Pool().QueryRow(context.Background(), `SELECT stripe_customer_id, stripe_subscription_id FROM users WHERE id = $1`, uid).Scan(&cus, &sub) //nolint:errcheck
	deref := func(p *string) string {
		if p == nil {
			return ""
		}
		return *p
	}
	return deref(cus), deref(sub)
}

// A checkout for a subscription that doesn't pay for Pro (another price, or one not made by
// our Checkout for this user) must not touch an existing customer's plan or Stripe ids.
func TestForeignCheckoutLeavesAProUserAlone(t *testing.T) {
	e := newEnv(t)
	tok := e.signIn("a@example.com")
	uid := e.userID(tok)
	e.webhook("evt_1", "checkout.session.completed", e.now, checkoutObject(uid), "whsec_test").want(t, 200)

	cheap := checkoutObject(uid)
	cheap["subscription"], cheap["customer"] = "sub_2", "cus_2"
	e.pay.setSub(billing.Sub{ID: "sub_2", Customer: "cus_2", Status: "active", UserID: uid, PriceIDs: []string{"price_cheap"}})
	e.webhook("evt_2", "checkout.session.completed", e.now, cheap, "whsec_test").want(t, 200)

	link := checkoutObject(uid) // a Payment Link: right price, but no user_id metadata from our Checkout
	link["subscription"], link["customer"] = "sub_3", "cus_3"
	e.pay.setSub(billing.Sub{ID: "sub_3", Customer: "cus_3", Status: "active", PriceIDs: []string{"price_pro"}})
	e.webhook("evt_3", "checkout.session.completed", e.now, link, "whsec_test").want(t, 200)

	if p := e.do("GET", "/auth/me", nil, "Authorization", "Bearer "+tok).want(t, 200).body["user"].(map[string]any)["plan"]; p != "pro" {
		t.Fatalf("plan %v", p)
	}
	if cus, sub := e.stripeIDs(uid); cus != "cus_1" || sub != "sub_1" {
		t.Fatalf("stripe ids replaced: %s %s", cus, sub)
	}
}
