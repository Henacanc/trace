package billing

import (
	"context"
	"net/http"
	"net/http/httptest"
	"net/url"
	"testing"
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
	got, err := s.CheckoutURL(context.Background(), Checkout{
		UserID: "u-1", Email: "a@b.c", PriceID: "price_pro",
		SuccessURL: "https://usetrace.dev/signup/?step=done&plan=pro", CancelURL: "https://usetrace.dev/signup/?step=plan",
	})
	if err != nil || got != "https://checkout.stripe.com/c/cs_1" {
		t.Fatalf("%q %v", got, err)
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
	if _, err := s.CheckoutURL(context.Background(), Checkout{UserID: "u-1", Email: "a@b.c", CustomerID: "cus_9", PriceID: "p"}); err != nil {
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
	if _, err := s.CheckoutURL(context.Background(), Checkout{UserID: "u", Email: "a@b.c", PriceID: "bad"}); err == nil {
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
