// Package billing talks to Stripe: Checkout for Pro, and the customer portal.
package billing

import (
	"context"
	"errors"
	"fmt"
	"time"

	"github.com/stripe/stripe-go/v76"
	"github.com/stripe/stripe-go/v76/client"
)

// Checkout describes one Pro checkout.
type Checkout struct {
	UserID     string // sent as client_reference_id; the webhook maps the payment back with it
	Email      string // prefills Checkout for a first purchase
	CustomerID string // set for returning customers, so Stripe reuses their record
	PriceID    string
	SuccessURL string
	CancelURL  string
	ExpiresAt  time.Time // zero means Stripe's default (24 h); Stripe accepts 30 min to 24 h
}

// Session is a Checkout session we started.
type Session struct {
	ID        string
	URL       string
	ExpiresAt time.Time
}

// Stripe creates Checkout and billing-portal sessions.
type Stripe struct{ api *client.API }

// NewStripe uses the live Stripe API with secretKey.
func NewStripe(secretKey string) *Stripe { return newStripe(secretKey, "") }

func newStripe(key, baseURL string) *Stripe {
	cfg := &stripe.BackendConfig{}
	if baseURL != "" {
		cfg.URL = stripe.String(baseURL)
		cfg.MaxNetworkRetries = stripe.Int64(0)
	}
	return &Stripe{api: client.New(key, stripe.NewBackendsWithConfig(cfg))}
}

// StartCheckout starts a subscription Checkout and returns the session to send the person to.
func (s *Stripe) StartCheckout(ctx context.Context, c Checkout) (Session, error) {
	p := &stripe.CheckoutSessionParams{
		Mode:              stripe.String(string(stripe.CheckoutSessionModeSubscription)),
		ClientReferenceID: stripe.String(c.UserID),
		LineItems:         []*stripe.CheckoutSessionLineItemParams{{Price: stripe.String(c.PriceID), Quantity: stripe.Int64(1)}},
		SuccessURL:        stripe.String(c.SuccessURL),
		CancelURL:         stripe.String(c.CancelURL),
		SubscriptionData:  &stripe.CheckoutSessionSubscriptionDataParams{Metadata: map[string]string{"user_id": c.UserID}},
	}
	if c.CustomerID != "" {
		p.Customer = stripe.String(c.CustomerID)
	} else {
		p.CustomerEmail = stripe.String(c.Email)
	}
	if !c.ExpiresAt.IsZero() {
		p.ExpiresAt = stripe.Int64(c.ExpiresAt.Unix())
	}
	p.Context = ctx
	sess, err := s.api.CheckoutSessions.New(p)
	if err != nil {
		return Session{}, fmt.Errorf("stripe checkout: %w", err)
	}
	out := Session{ID: sess.ID, URL: sess.URL}
	if sess.ExpiresAt > 0 {
		out.ExpiresAt = time.Unix(sess.ExpiresAt, 0).UTC()
	}
	return out, nil
}

// CheckoutStatus returns a Checkout session's status: "open", "complete" or "expired".
func (s *Stripe) CheckoutStatus(ctx context.Context, id string) (string, error) {
	p := &stripe.CheckoutSessionParams{}
	p.Context = ctx
	sess, err := s.api.CheckoutSessions.Get(id, p)
	if err != nil {
		return "", fmt.Errorf("stripe checkout status: %w", err)
	}
	return string(sess.Status), nil
}

// CancelAndRefund ends a subscription at once and refunds what its latest invoice took.
// It is for a duplicate purchase and is safe to call again: an already-cancelled
// subscription is not cancelled twice, and the refund uses a fixed idempotency key and
// treats "already refunded" as done.
func (s *Stripe) CancelAndRefund(ctx context.Context, subID string) error {
	gp := &stripe.SubscriptionParams{}
	gp.Context = ctx
	gp.AddExpand("latest_invoice")
	sub, err := s.api.Subscriptions.Get(subID, gp)
	if err != nil {
		return fmt.Errorf("stripe subscription: %w", err)
	}
	if sub.Status != stripe.SubscriptionStatusCanceled && sub.Status != stripe.SubscriptionStatusIncompleteExpired {
		cp := &stripe.SubscriptionCancelParams{Prorate: stripe.Bool(false), InvoiceNow: stripe.Bool(false)}
		cp.Context = ctx
		if _, err := s.api.Subscriptions.Cancel(subID, cp); err != nil {
			return fmt.Errorf("stripe cancel: %w", err)
		}
	}
	inv := sub.LatestInvoice
	if inv == nil || !inv.Paid {
		return nil // nothing was taken
	}
	rp := &stripe.RefundParams{}
	switch {
	case inv.PaymentIntent != nil && inv.PaymentIntent.ID != "":
		rp.PaymentIntent = stripe.String(inv.PaymentIntent.ID)
	case inv.Charge != nil && inv.Charge.ID != "":
		rp.Charge = stripe.String(inv.Charge.ID)
	default:
		return nil // paid without a charge (a 100% coupon or customer balance)
	}
	rp.Context = ctx
	rp.SetIdempotencyKey("trace-duplicate-refund-" + subID)
	if _, err := s.api.Refunds.New(rp); err != nil {
		var se *stripe.Error
		if errors.As(err, &se) && se.Code == stripe.ErrorCodeChargeAlreadyRefunded {
			return nil
		}
		return fmt.Errorf("stripe refund: %w", err)
	}
	return nil
}

// PortalURL opens Stripe's billing portal (card, invoices, cancel) for a customer.
func (s *Stripe) PortalURL(ctx context.Context, customerID, returnURL string) (string, error) {
	p := &stripe.BillingPortalSessionParams{Customer: stripe.String(customerID), ReturnURL: stripe.String(returnURL)}
	p.Context = ctx
	sess, err := s.api.BillingPortalSessions.New(p)
	if err != nil {
		return "", fmt.Errorf("stripe portal: %w", err)
	}
	return sess.URL, nil
}

// Sub is Stripe's current record of a subscription.
type Sub struct {
	ID        string
	Customer  string
	Status    string
	UserID    string   // metadata user_id, set by our Checkout
	PriceIDs  []string // the prices it bills
	PeriodEnd *time.Time
}

// Has says whether the subscription bills price.
func (s Sub) Has(price string) bool {
	for _, p := range s.PriceIDs {
		if p != "" && p == price {
			return true
		}
	}
	return false
}

// Subscription fetches a subscription's current state. Webhooks use it instead of the
// event's copy, because Stripe delivers events late and out of order.
func (s *Stripe) Subscription(ctx context.Context, id string) (Sub, error) {
	p := &stripe.SubscriptionParams{}
	p.Context = ctx
	sub, err := s.api.Subscriptions.Get(id, p)
	if err != nil {
		return Sub{}, fmt.Errorf("stripe subscription: %w", err)
	}
	out := Sub{ID: sub.ID, Status: string(sub.Status), UserID: sub.Metadata["user_id"]}
	if sub.Customer != nil {
		out.Customer = sub.Customer.ID
	}
	end := sub.CurrentPeriodEnd
	if sub.Items != nil {
		for _, it := range sub.Items.Data {
			if it.Price != nil {
				out.PriceIDs = append(out.PriceIDs, it.Price.ID)
			}
		}
	}
	if end > 0 {
		t := time.Unix(end, 0).UTC()
		out.PeriodEnd = &t
	}
	return out, nil
}
