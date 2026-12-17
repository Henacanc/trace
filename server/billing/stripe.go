// Package billing talks to Stripe: Checkout for Pro, and the customer portal.
package billing

import (
	"context"
	"fmt"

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

// CheckoutURL starts a subscription Checkout and returns the page to send the person to.
func (s *Stripe) CheckoutURL(ctx context.Context, c Checkout) (string, error) {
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
	p.Context = ctx
	sess, err := s.api.CheckoutSessions.New(p)
	if err != nil {
		return "", fmt.Errorf("stripe checkout: %w", err)
	}
	return sess.URL, nil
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
