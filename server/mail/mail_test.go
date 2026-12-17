package mail

import (
	"context"
	"encoding/json"
	"net/http"
	"net/http/httptest"
	"net/url"
	"strings"
	"testing"
)

type sent struct {
	From, Subject, Html, Text string
	To                        []string
}

func fakeResend(t *testing.T, status int) (*Resend, *[]sent) {
	t.Helper()
	var got []sent
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.URL.Path != "/emails" || r.Header.Get("Authorization") != "Bearer re_test" {
			t.Errorf("unexpected request %s %s auth=%q", r.Method, r.URL.Path, r.Header.Get("Authorization"))
		}
		var s sent
		json.NewDecoder(r.Body).Decode(&s) //nolint:errcheck
		got = append(got, s)
		w.WriteHeader(status)
		w.Write([]byte(`{"id":"e1"}`)) //nolint:errcheck
	}))
	t.Cleanup(srv.Close)
	m := NewResend("re_test", "Trace <hello@usetrace.dev>")
	m.client.BaseURL, _ = url.Parse(srv.URL + "/")
	return m, &got
}

func TestSendCode(t *testing.T) {
	m, got := fakeResend(t, 200)
	if err := m.SendCode(context.Background(), "a@b.c", "042137"); err != nil {
		t.Fatal(err)
	}
	s := (*got)[0]
	if s.From != "Trace <hello@usetrace.dev>" || len(s.To) != 1 || s.To[0] != "a@b.c" {
		t.Fatalf("envelope: %+v", s)
	}
	if !strings.Contains(s.Subject, "042137") || !strings.Contains(s.Text, "042137") || !strings.Contains(s.Html, "042137") {
		t.Fatalf("code missing from the email: %+v", s)
	}
	if !strings.Contains(s.Text, "10 minutes") {
		t.Fatalf("email should say when the code expires: %q", s.Text)
	}
}

func TestSendLicensePutsKeyInBody(t *testing.T) {
	m, got := fakeResend(t, 200)
	key := "TRACE-ABCDEFGH-IJKLMNOP"
	if err := m.SendLicense(context.Background(), "a@b.c", key); err != nil {
		t.Fatal(err)
	}
	s := (*got)[0]
	if !strings.Contains(s.Text, key) || !strings.Contains(s.Html, key) || strings.Contains(s.Subject, key) {
		t.Fatalf("key belongs in the body, not the subject: %+v", s)
	}
}

func TestSendFailsOnApiError(t *testing.T) {
	m, _ := fakeResend(t, 422)
	if err := m.SendCode(context.Background(), "a@b.c", "000000"); err == nil {
		t.Fatal("a Resend error must be returned")
	}
}
