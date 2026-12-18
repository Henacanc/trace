package billing

import (
	"context"
	"fmt"
	"net/http"
	"net/http/httptest"
	"net/url"
	"strings"
	"testing"
	"time"
)

func fakeStripe(t *testing.T, reply string) (*Stripe, *url.Values, *string) {
	t.Helper()
	var form url.Values
	var path string
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		r.ParseForm() //nolint:errcheck
		form, path = r.PostForm, r.URL.Path
		if u, _, _ := r.BasicAuth(); u != "sk_test_x" && r.Header.Get("Authorization") != "Bearer sk_test_x" {
			t.Errorf("missing API key")
		}
		w.Header().Set("Content-Type", "application/json")
		w.Write([]byte(reply)) //nolint:errcheck
	}))
	t.Cleanup(srv.Close)
	return newStripe("sk_test_x", srv.URL), &form, &path
}

func TestCheckoutNewCustomer(t *testing.T) {
	s, form, path := fakeStripe(t, `{"id":"cs_1","object":"checkout.session","url":"https://checkout.stripe.com/c/cs_1"}`)
	got, err := s.StartCheckout(context.Background(), Checkout{
		UserID: "u-1", Email: "a@b.c", PriceID: "price_pro",
		SuccessURL: "https://usetrace.dev/signup/?step=done&plan=pro", CancelURL: "https://usetrace.dev/signup/?step=plan",
	})
	if err != nil || got.URL != "https://checkout.stripe.com/c/cs_1" || got.ID != "cs_1" {
		t.Fatalf("%+v %v", got, err)
	}
	f := *form
	want := map[string]string{
		"mode": "subscription", "client_reference_id": "u-1", "customer_email": "a@b.c",
		"line_items[0][price]": "price_pro", "line_items[0][quantity]": "1",
		"success_url": "https://usetrace.dev/signup/?step=done&plan=pro", "cancel_url": "https://usetrace.dev/signup/?step=plan",
		"subscription_data[metadata][user_id]": "u-1",
	}
	if *path != "/v1/checkout/sessions" {
		t.Fatalf("path %s", *path)
	}
	for k, v := range want {
		if f.Get(k) != v {
			t.Errorf("%s = %q, want %q", k, f.Get(k), v)
		}
	}
	if f.Get("customer") != "" {
		t.Error("a new customer must not send customer")
	}
}

func TestCheckoutReturningCustomer(t *testing.T) {
	s, form, _ := fakeStripe(t, `{"id":"cs_1","url":"https://checkout.stripe.com/c/cs_1"}`)
	if _, err := s.StartCheckout(context.Background(), Checkout{UserID: "u-1", Email: "a@b.c", CustomerID: "cus_9", PriceID: "p"}); err != nil {
		t.Fatal(err)
	}
	if (*form).Get("customer") != "cus_9" || (*form).Get("customer_email") != "" {
		t.Fatalf("returning customer: %v", *form)
	}
}

func TestPortal(t *testing.T) {
	s, form, path := fakeStripe(t, `{"id":"bps_1","url":"https://billing.stripe.com/p/1"}`)
	got, err := s.PortalURL(context.Background(), "cus_9", "https://usetrace.dev/")
	if err != nil || got != "https://billing.stripe.com/p/1" || *path != "/v1/billing_portal/sessions" {
		t.Fatalf("%q %v %s", got, err, *path)
	}
	if (*form).Get("customer") != "cus_9" || (*form).Get("return_url") != "https://usetrace.dev/" {
		t.Fatalf("form %v", *form)
	}
}

func TestStripeErrorIsReturned(t *testing.T) {
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		w.WriteHeader(400)
		w.Write([]byte(`{"error":{"type":"invalid_request_error","message":"No such price"}}`)) //nolint:errcheck
	}))
	defer srv.Close()
	s := newStripe("sk_test_x", srv.URL)
	if _, err := s.StartCheckout(context.Background(), Checkout{UserID: "u", Email: "a@b.c", PriceID: "bad"}); err == nil {
		t.Fatal("want an error")
	}
}

func TestSubscriptionReadsStripesRecord(t *testing.T) {
	s, _, path := fakeStripe(t, `{"id":"sub_1","object":"subscription","customer":"cus_1","status":"past_due",
		"metadata":{"user_id":"u-1"},"current_period_end":1800000000,
		"items":{"object":"list","data":[{"id":"si_1","object":"subscription_item","price":{"id":"price_pro","object":"price"}}]}}`)
	got, err := s.Subscription(context.Background(), "sub_1")
	if err != nil {
		t.Fatal(err)
	}
	if *path != "/v1/subscriptions/sub_1" || got.ID != "sub_1" || got.Customer != "cus_1" || got.Status != "past_due" ||
		got.UserID != "u-1" || !got.Has("price_pro") || got.Has("") || got.Has("price_other") ||
		got.PeriodEnd == nil || got.PeriodEnd.Unix() != 1800000000 {
		t.Fatalf("%s %+v", *path, got)
	}
}

func TestCheckoutExpiresAndReportsExpiry(t *testing.T) {
	s, form, _ := fakeStripe(t, `{"id":"cs_1","url":"https://checkout.stripe.com/c/cs_1","expires_at":1800001800}`)
	exp := time.Unix(1800001800, 0)
	got, err := s.StartCheckout(context.Background(), Checkout{UserID: "u", Email: "a@b.c", PriceID: "p", ExpiresAt: exp})
	if err != nil {
		t.Fatal(err)
	}
	if (*form).Get("expires_at") != "1800001800" || !got.ExpiresAt.Equal(exp) {
		t.Fatalf("expires_at sent %q, session %+v", (*form).Get("expires_at"), got)
	}
}

func TestCheckoutStatus(t *testing.T) {
	s, _, path := fakeStripe(t, `{"id":"cs_1","object":"checkout.session","status":"complete"}`)
	got, err := s.CheckoutStatus(context.Background(), "cs_1")
	if err != nil || got != "complete" || *path != "/v1/checkout/sessions/cs_1" {
		t.Fatalf("%q %v %s", got, err, *path)
	}
}

// stripeRoutes answers by "METHOD path" and records every call.
func stripeRoutes(t *testing.T, routes map[string]string) (*Stripe, *[]string, *[]http.Header, *[]string) {
	t.Helper()
	var calls, bodies []string
	var headers []http.Header
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		r.ParseForm() //nolint:errcheck
		key := r.Method + " " + r.URL.Path
		calls, headers, bodies = append(calls, key), append(headers, r.Header.Clone()), append(bodies, r.PostForm.Encode())
		reply, ok := routes[key]
		if !ok {
			t.Errorf("unexpected Stripe call %s", key)
			w.WriteHeader(404)
			reply = `{"error":{"type":"invalid_request_error","message":"no route"}}`
		}
		if strings.HasPrefix(reply, "400 ") {
			w.WriteHeader(400)
			reply = reply[4:]
		}
		w.Header().Set("Content-Type", "application/json")
		fmt.Fprint(w, reply)
	}))
	t.Cleanup(srv.Close)
	return newStripe("sk_test_x", srv.URL), &calls, &headers, &bodies
}

func TestCancelAndRefundDuplicate(t *testing.T) {
	s, calls, headers, bodies := stripeRoutes(t, map[string]string{
		"GET /v1/subscriptions/sub_2":    `{"id":"sub_2","status":"active","latest_invoice":{"id":"in_1","paid":true,"payment_intent":"pi_1"}}`,
		"DELETE /v1/subscriptions/sub_2": `{"id":"sub_2","status":"canceled"}`,
		"POST /v1/refunds":               `{"id":"re_1","status":"succeeded"}`,
	})
	if err := s.CancelAndRefund(context.Background(), "sub_2"); err != nil {
		t.Fatal(err)
	}
	want := []string{"GET /v1/subscriptions/sub_2", "DELETE /v1/subscriptions/sub_2", "POST /v1/refunds"}
	if strings.Join(*calls, ",") != strings.Join(want, ",") {
		t.Fatalf("calls %v", *calls)
	}
	if !strings.Contains((*bodies)[2], "payment_intent=pi_1") {
		t.Fatalf("refund body %q", (*bodies)[2])
	}
	if (*headers)[2].Get("Idempotency-Key") != "trace-duplicate-refund-sub_2" {
		t.Fatalf("refund must be idempotent per subscription, got %q", (*headers)[2].Get("Idempotency-Key"))
	}
}

func TestCancelAndRefundIsSafeToRetry(t *testing.T) {
	s, calls, _, _ := stripeRoutes(t, map[string]string{
		"GET /v1/subscriptions/sub_2": `{"id":"sub_2","status":"canceled","latest_invoice":{"id":"in_1","paid":true,"payment_intent":"pi_1"}}`,
		"POST /v1/refunds":            `400 {"error":{"type":"invalid_request_error","code":"charge_already_refunded","message":"already refunded"}}`,
	})
	if err := s.CancelAndRefund(context.Background(), "sub_2"); err != nil {
		t.Fatalf("a retry after a full refund must succeed: %v", err)
	}
	for _, c := range *calls {
		if strings.HasPrefix(c, "DELETE") {
			t.Fatal("an already-cancelled subscription must not be cancelled again")
		}
	}
}

func TestCancelAndRefundUnpaidSkipsRefund(t *testing.T) {
	s, calls, _, _ := stripeRoutes(t, map[string]string{
		"GET /v1/subscriptions/sub_2":    `{"id":"sub_2","status":"incomplete","latest_invoice":{"id":"in_1","paid":false}}`,
		"DELETE /v1/subscriptions/sub_2": `{"id":"sub_2","status":"canceled"}`,
	})
	if err := s.CancelAndRefund(context.Background(), "sub_2"); err != nil || len(*calls) != 2 {
		t.Fatalf("%v %v", err, *calls)
	}
}
