// Package mail sends Trace's two emails (sign-in code, license key) through Resend.
package mail

import (
	"context"
	"fmt"
	"html"

	"github.com/resend/resend-go/v2"
)

// Resend sends mail from a fixed address.
type Resend struct {
	client *resend.Client
	from   string
}

// NewResend makes a sender with the API key and From address.
func NewResend(apiKey, from string) *Resend {
	return &Resend{client: resend.NewClient(apiKey), from: from}
}

// SendCode emails a six-digit sign-in code.
func (m *Resend) SendCode(ctx context.Context, to, code string) error {
	text := fmt.Sprintf("Your Trace sign-in code is %s\n\nIt works once and expires in 10 minutes.\n"+
		"If you didn't ask for it, you can ignore this email.\n", code)
	body := fmt.Sprintf(`<p>Your Trace sign-in code is</p>
<p style="font:600 28px/1.2 ui-monospace,Menlo,monospace;letter-spacing:4px">%s</p>
<p>It works once and expires in 10 minutes.<br>If you didn't ask for it, you can ignore this email.</p>`,
		html.EscapeString(code))
	return m.send(ctx, to, code+" is your Trace code", text, body)
}

// SendLicense emails a license key after payment.
func (m *Resend) SendLicense(ctx context.Context, to, key string) error {
	text := "Thanks for buying Trace Pro.\n\nYour license key:\n\n" + key + "\n\n" +
		"Open Trace, go to Settings → License, and paste it in. Keep this email: the key is only sent once.\n"
	body := fmt.Sprintf(`<p>Thanks for buying Trace Pro.</p><p>Your license key:</p>
<p style="font:14px/1.5 ui-monospace,Menlo,monospace;word-break:break-all;padding:12px;border:1px solid #ccc">%s</p>
<p>Open Trace, go to <b>Settings → License</b>, and paste it in. Keep this email: the key is only sent once.</p>`,
		html.EscapeString(key))
	return m.send(ctx, to, "Your Trace Pro license key", text, body)
}

func (m *Resend) send(ctx context.Context, to, subject, text, body string) error {
	_, err := m.client.Emails.SendWithContext(ctx, &resend.SendEmailRequest{
		From: m.from, To: []string{to}, Subject: subject, Text: text, Html: body,
	})
	if err != nil {
		return fmt.Errorf("resend: %w", err)
	}
	return nil
}
