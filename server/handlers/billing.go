package handlers

import (
	"bytes"
	"context"
	"encoding/json"
	"errors"
	"io"
	"log"
	"net/http"
	"time"

	"github.com/stripe/stripe-go/v76/webhook"

	"trace-server/billing"
	"trace-server/db"
	"trace-server/httpx"
	"trace-server/middleware"
	"trace-server/models"
)

// maxWebhookBody is larger than MaxBody: Stripe events carry whole objects.
const maxWebhookBody = 256 << 10

// Checkout starts Stripe Checkout for Pro. Free needs nothing; Enterprise is sold by
// email and Team isn't on sale yet.
func (s *Server) Checkout(w http.ResponseWriter, r *http.Request) {
	user, _, _ := middleware.UserFrom(r.Context())
	var in struct {
		Plan string `json:"plan"`
	}
	if !httpx.Decode(w, r, &in) {
		return
	}
	switch in.Plan {
	case "free":
		httpx.JSON(w, http.StatusOK, map[string]any{})
		return
	case "pro":
	case "enterprise":
		httpx.Error(w, http.StatusBadRequest, "Enterprise is set up by email. Write to hello@usetrace.dev.")
		return
	case "team":
		httpx.Error(w, http.StatusBadRequest, "Team is coming soon. Write to hello@usetrace.dev to hear when it's ready.")
		return
	default:
		httpx.Error(w, http.StatusBadRequest, "Choose Free or Pro.")
		return
	}
	// One person has at most one payable Checkout: a second click, tab or retry gets the
	// session already open, and nothing new starts while a paid one is being confirmed.
	// Requests for the same person run one at a time (WithCheckout locks the user).
	ctx, cancel := context.WithTimeout(r.Context(), checkoutTimeout)
	defer cancel()
	now := s.now()
	var refusal error
	sess, err := s.Store.WithCheckout(ctx, user.ID, func(plan models.Plan, open *db.OpenCheckout) (*db.OpenCheckout, error) {
		if plan != models.PlanFree {
			refusal = errors.New("You're already on " + planName(plan) + ". Manage billing from your account.")
			return nil, refusal
		}
		if open != nil {
			status, err := s.Pay.CheckoutStatus(ctx, open.SessionID)
			if err != nil {
				return nil, err
			}
			switch status {
			case "open":
				return open, nil
			case "complete":
				// Paid; the webhook makes the account Pro shortly. If it never does (a
				// payment Stripe later declined), stop blocking after a while.
				if now.Before(open.ExpiresAt.Add(confirmWindow)) {
					refusal = errors.New("Your payment went through and is being confirmed. Refresh in a minute.")
					return nil, refusal
				}
			}
		}
		started, err := s.Pay.StartCheckout(ctx, billing.Checkout{
			UserID: user.ID, Email: user.Email, CustomerID: user.StripeCustomerID, PriceID: s.Cfg.StripePricePro,
			SuccessURL: s.Cfg.SiteOrigin + "/signup/?step=done&plan=pro",
			CancelURL:  s.Cfg.SiteOrigin + "/signup/?step=plan",
			ExpiresAt:  now.Add(checkoutTTL),
		})
		if err != nil {
			return nil, err
		}
		exp := started.ExpiresAt
		if exp.IsZero() {
			exp = now.Add(checkoutTTL)
		}
		return &db.OpenCheckout{SessionID: started.ID, URL: started.URL, ExpiresAt: exp, CreatedAt: now}, nil
	})
	switch {
	case refusal != nil:
		httpx.Error(w, http.StatusConflict, refusal.Error())
		return
	case err != nil:
		httpx.LogError("checkout", err)
		httpx.Error(w, http.StatusBadGateway, "Payment is unavailable right now. Try again in a minute.")
		return
	}
	httpx.JSON(w, http.StatusOK, map[string]string{"url": sess.URL})
}

const (
	// checkoutTTL is how long a Checkout we start stays payable. Stripe's minimum is 30
	// minutes; a short life keeps the "reuse the open one" window small.
	checkoutTTL = 31 * time.Minute
	// confirmWindow is how long after a paid Checkout's expiry we wait for its webhook
	// before letting the person start another.
	confirmWindow = time.Hour
	// checkoutTimeout bounds the Stripe calls made while the person's row is locked.
	checkoutTimeout = 20 * time.Second
)

// Portal opens Stripe's billing portal, where people change cards, see invoices and cancel.
func (s *Server) Portal(w http.ResponseWriter, r *http.Request) {
	user, _, _ := middleware.UserFrom(r.Context())
	if user.StripeCustomerID == "" {
		httpx.Error(w, http.StatusBadRequest, "There's no billing on this account yet.")
		return
	}
	url, err := s.Pay.PortalURL(r.Context(), user.StripeCustomerID, s.Cfg.SiteOrigin+"/")
	if err != nil {
		httpx.LogError("portal", err)
		httpx.Error(w, http.StatusBadGateway, "Billing is unavailable right now. Try again in a minute.")
		return
	}
	httpx.JSON(w, http.StatusOK, map[string]string{"url": url})
}

func planName(p models.Plan) string {
	switch p {
	case models.PlanPro:
		return "Pro"
	case models.PlanEnterprise:
		return "Enterprise"
	}
	return "Free"
}

// stripeRef is an id that Stripe sends either as "id" or, when expanded, as {"id": …}.
type stripeRef string

func (r *stripeRef) UnmarshalJSON(b []byte) error {
	if bytes.Equal(b, []byte("null")) {
		*r = ""
		return nil
	}
	var id string
	if json.Unmarshal(b, &id) == nil {
		*r = stripeRef(id)
		return nil
	}
	var obj struct {
		ID string `json:"id"`
	}
	if err := json.Unmarshal(b, &obj); err != nil {
		return err
	}
	*r = stripeRef(obj.ID)
	return nil
}

// Our own small views of Stripe objects, so a newer account API version can't silently
// zero a field the SDK's structs expect elsewhere.
type checkoutSession struct {
	Mode              string    `json:"mode"`
	PaymentStatus     string    `json:"payment_status"`
	ClientReferenceID string    `json:"client_reference_id"`
	Customer          stripeRef `json:"customer"`
	Subscription      stripeRef `json:"subscription"`
}

type subscription struct {
	ID       string    `json:"id"`
	Customer stripeRef `json:"customer"`
	Status   string    `json:"status"`
	Metadata struct {
		UserID string `json:"user_id"` // set by our Checkout (subscription_data.metadata)
	} `json:"metadata"`
	CurrentPeriodEnd int64 `json:"current_period_end"` // API versions before 2025-03-31
	Items            struct {
		Data []struct {
			CurrentPeriodEnd int64 `json:"current_period_end"` // API versions from 2025-03-31
		} `json:"data"`
	} `json:"items"`
}

func (sub subscription) periodEnd() *time.Time {
	end := sub.CurrentPeriodEnd
	for _, it := range sub.Items.Data {
		if it.CurrentPeriodEnd > end {
			end = it.CurrentPeriodEnd
		}
	}
	if end == 0 {
		return nil
	}
	t := time.Unix(end, 0).UTC()
	return &t
}

// active says whether a subscription in this status keeps Pro. past_due keeps it while
// Stripe retries the card.
func (sub subscription) active() bool {
	switch sub.Status {
	case "active", "trialing", "past_due":
		return true
	}
	return false
}

// Webhook applies Stripe events. Each event id is applied once; a failure answers 500
// so Stripe retries it.
func (s *Server) Webhook(w http.ResponseWriter, r *http.Request) {
	body, err := io.ReadAll(http.MaxBytesReader(w, r.Body, maxWebhookBody))
	if err != nil {
		httpx.Error(w, http.StatusRequestEntityTooLarge, "Request too large.")
		return
	}
	event, err := webhook.ConstructEventWithOptions(body, r.Header.Get("Stripe-Signature"), s.Cfg.StripeWebhookSecret,
		webhook.ConstructEventOptions{IgnoreAPIVersionMismatch: true})
	if err != nil {
		httpx.Error(w, http.StatusBadRequest, "Bad Stripe signature.")
		return
	}

	switch event.Type {
	case "checkout.session.completed":
		var cs checkoutSession
		if err := json.Unmarshal(event.Data.Raw, &cs); err != nil {
			httpx.Error(w, http.StatusBadRequest, "Unreadable checkout session.")
			return
		}
		if cs.Mode != "subscription" || cs.PaymentStatus == "unpaid" || cs.ClientReferenceID == "" {
			log.Printf("webhook %s: checkout not for a paid subscription, ignored", event.ID)
			break
		}
		s.completeCheckout(w, r, event.ID, cs)
		return

	case "customer.subscription.created", "customer.subscription.updated", "customer.subscription.deleted":
		var sub subscription
		if err := json.Unmarshal(event.Data.Raw, &sub); err != nil || sub.ID == "" {
			httpx.Error(w, http.StatusBadRequest, "Unreadable subscription.")
			return
		}
		// The event only says which subscription changed; Stripe's current record says how.
		live, err := s.Pay.Subscription(r.Context(), sub.ID)
		if err != nil {
			httpx.Internal(w, "fetch subscription", err)
			return
		}
		err = s.Store.SyncSubscription(r.Context(), event.ID, s.now(), live.Customer, live.ID, live.UserID,
			s.paysForPro(live), live.PeriodEnd)
		if err != nil && !errors.Is(err, db.ErrDuplicateEvent) {
			httpx.Internal(w, "sync subscription", err)
			return
		}

	case "invoice.payment_failed":
		// Stripe retries the charge and emails the customer; the subscription events
		// that follow change the plan if it finally fails.
		log.Printf("webhook %s: invoice payment failed", event.ID)
	}
	httpx.JSON(w, http.StatusOK, map[string]bool{"received": true})
}

// paysForPro says whether Stripe's record of a subscription keeps Pro: a live status and
// our Pro price (a Payment Link or a test price on the same account must not).
func (s *Server) paysForPro(sub billing.Sub) bool {
	switch sub.Status {
	case "active", "trialing", "past_due": // past_due keeps Pro while Stripe retries the card
		return sub.Has(s.Cfg.StripePricePro)
	}
	return false
}

func (s *Server) completeCheckout(w http.ResponseWriter, r *http.Request, eventID string, cs checkoutSession) {
	if cs.Subscription == "" {
		log.Printf("webhook %s: checkout without a subscription, ignored", eventID)
		httpx.JSON(w, http.StatusOK, map[string]bool{"received": true})
		return
	}
	live, err := s.Pay.Subscription(r.Context(), string(cs.Subscription))
	if err != nil {
		httpx.Internal(w, "fetch subscription", err)
		return
	}
	if live.ID != string(cs.Subscription) || live.Customer != string(cs.Customer) || live.UserID != cs.ClientReferenceID {
		// Not a subscription our Checkout made for this user (a Payment Link, or a
		// client_reference_id pointing at someone else): it must not touch their account.
		log.Printf("webhook %s: checkout subscription not made by our Checkout for this user, ignored", eventID)
		httpx.JSON(w, http.StatusOK, map[string]bool{"received": true})
		return
	}
	if dup, err := s.duplicateSubscription(r.Context(), cs.ClientReferenceID, live.ID); err != nil {
		httpx.Internal(w, "check duplicate", err)
		return
	} else if dup {
		s.refundDuplicate(w, r, eventID, cs.ClientReferenceID, live.ID)
		return
	}
	res, err := s.Store.CompleteCheckout(r.Context(), eventID, cs.ClientReferenceID, string(cs.Customer), string(cs.Subscription),
		db.LiveSub{Pro: s.paysForPro(live), RenewsAt: live.PeriodEnd, At: s.now()}, s.sign(models.PlanPro))
	switch {
	case errors.Is(err, db.ErrDuplicateEvent):
		httpx.JSON(w, http.StatusOK, map[string]bool{"received": true})
		return
	case errors.Is(err, db.ErrUnknownUser):
		// Retrying won't help; answer 200 and leave it for a person to look at.
		log.Printf("webhook %s: checkout for unknown user %q, ignored", eventID, cs.ClientReferenceID)
		httpx.JSON(w, http.StatusOK, map[string]bool{"received": true})
		return
	case err != nil:
		httpx.Internal(w, "complete checkout", err)
		return
	}
	if res.Key == "" { // not (or no longer) a paid Pro subscription: nothing to send
		log.Printf("webhook %s: checkout subscription does not pay for Pro, no key sent", eventID)
		httpx.JSON(w, http.StatusOK, map[string]bool{"received": true})
		return
	}
	if err := s.Mail.SendLicense(r.Context(), res.Email, res.Key); err != nil {
		// Un-record the event so Stripe's retry sends the (same) key again.
		httpx.LogError("send license", err)
		if ferr := s.Store.ForgetEvent(r.Context(), eventID); ferr != nil {
			httpx.LogError("forget event", ferr)
		}
		httpx.Error(w, http.StatusInternalServerError, "License email failed; retry.")
		return
	}
	httpx.JSON(w, http.StatusOK, map[string]bool{"received": true})
}

// duplicateSubscription says whether subID would be a second Pro subscription for the
// user: they already pay for Pro through a different subscription that Stripe says is
// still live.
func (s *Server) duplicateSubscription(ctx context.Context, userID, subID string) (bool, error) {
	u, err := s.Store.UserByID(ctx, userID)
	if errors.Is(err, db.ErrUnknownUser) {
		return false, nil
	}
	if err != nil {
		return false, err
	}
	if u.Plan != models.PlanPro || u.StripeSubscriptionID == "" || u.StripeSubscriptionID == subID {
		return false, nil
	}
	current, err := s.Pay.Subscription(ctx, u.StripeSubscriptionID)
	if err != nil {
		return false, err
	}
	return s.paysForPro(current), nil
}

// refundDuplicate cancels and refunds a second paid subscription, then records the event.
// A failure answers 500 so Stripe retries; CancelAndRefund is safe to repeat.
func (s *Server) refundDuplicate(w http.ResponseWriter, r *http.Request, eventID, userID, subID string) {
	seen, err := s.Store.EventSeen(r.Context(), eventID)
	if err != nil {
		httpx.Internal(w, "event seen", err)
		return
	}
	if seen {
		httpx.JSON(w, http.StatusOK, map[string]bool{"received": true})
		return
	}
	if err := s.Pay.CancelAndRefund(r.Context(), subID); err != nil {
		httpx.Internal(w, "refund duplicate subscription", err)
		return
	}
	if err := s.Store.RecordEvent(r.Context(), eventID, "checkout.session.completed"); err != nil && !errors.Is(err, db.ErrDuplicateEvent) {
		httpx.Internal(w, "record event", err)
		return
	}
	log.Printf("webhook %s: user %s already pays for Pro; duplicate subscription %s cancelled and refunded", eventID, userID, subID)
	httpx.JSON(w, http.StatusOK, map[string]bool{"received": true})
}
