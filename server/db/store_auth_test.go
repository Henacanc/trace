package db_test

import (
	"context"
	"errors"
	"fmt"
	"testing"
	"time"

	"trace-server/db"
	"trace-server/db/dbtest"
	"trace-server/models"
)

var t0 = time.Date(2026, 12, 17, 12, 0, 0, 0, time.UTC)

func TestPutCodeAllowsThreeSendsPerWindow(t *testing.T) {
	s := db.NewStore(dbtest.New(t))
	ctx := context.Background()
	for i := 1; i <= 3; i++ {
		if err := s.PutCode(ctx, "a@b.c", []byte{byte(i)}, t0.Add(time.Duration(i)*time.Minute)); err != nil {
			t.Fatalf("send %d: %v", i, err)
		}
	}
	if err := s.PutCode(ctx, "a@b.c", []byte{9}, t0.Add(5*time.Minute)); !errors.Is(err, db.ErrTooManyCodes) {
		t.Fatalf("4th send in window: want ErrTooManyCodes, got %v", err)
	}
	// The limit is per email.
	if err := s.PutCode(ctx, "x@y.z", []byte{1}, t0.Add(5*time.Minute)); err != nil {
		t.Fatal(err)
	}
	// After the window the counter starts again.
	if err := s.PutCode(ctx, "a@b.c", []byte{7}, t0.Add(11*time.Minute)); err != nil {
		t.Fatalf("after window: %v", err)
	}
	if err := s.ConsumeCode(ctx, "a@b.c", "203.0.113.1", []byte{7}, t0.Add(12*time.Minute)); err != nil {
		t.Fatalf("newest code should work: %v", err)
	}
}

func TestConsumeCode(t *testing.T) {
	ctx := context.Background()

	t.Run("right code works once", func(t *testing.T) {
		s := db.NewStore(dbtest.New(t))
		s.PutCode(ctx, "a@b.c", []byte("h"), t0) //nolint:errcheck
		if err := s.ConsumeCode(ctx, "a@b.c", "203.0.113.1", []byte("h"), t0.Add(time.Minute)); err != nil {
			t.Fatal(err)
		}
		if err := s.ConsumeCode(ctx, "a@b.c", "203.0.113.1", []byte("h"), t0.Add(time.Minute)); !errors.Is(err, db.ErrCodeExpired) {
			t.Fatalf("reuse: want ErrCodeExpired, got %v", err)
		}
	})
	t.Run("expires after ten minutes", func(t *testing.T) {
		s := db.NewStore(dbtest.New(t))
		s.PutCode(ctx, "a@b.c", []byte("h"), t0) //nolint:errcheck
		if err := s.ConsumeCode(ctx, "a@b.c", "203.0.113.1", []byte("h"), t0.Add(10*time.Minute+time.Second)); !errors.Is(err, db.ErrCodeExpired) {
			t.Fatalf("want ErrCodeExpired, got %v", err)
		}
	})
	t.Run("no code at all", func(t *testing.T) {
		s := db.NewStore(dbtest.New(t))
		if err := s.ConsumeCode(ctx, "nobody@b.c", "203.0.113.1", []byte("h"), t0); !errors.Is(err, db.ErrCodeExpired) {
			t.Fatalf("want ErrCodeExpired, got %v", err)
		}
	})
	t.Run("locked after five wrong tries, even for the right code", func(t *testing.T) {
		s := db.NewStore(dbtest.New(t))
		s.PutCode(ctx, "a@b.c", []byte("h"), t0) //nolint:errcheck
		for i := 1; i <= 4; i++ {
			if err := s.ConsumeCode(ctx, "a@b.c", "203.0.113.1", []byte("bad"), t0); !errors.Is(err, db.ErrCodeWrong) {
				t.Fatalf("try %d: want ErrCodeWrong, got %v", i, err)
			}
		}
		if err := s.ConsumeCode(ctx, "a@b.c", "203.0.113.1", []byte("bad"), t0); !errors.Is(err, db.ErrCodeLocked) {
			t.Fatalf("5th wrong try: want ErrCodeLocked, got %v", err)
		}
		if err := s.ConsumeCode(ctx, "a@b.c", "203.0.113.1", []byte("h"), t0); !errors.Is(err, db.ErrCodeLocked) {
			t.Fatalf("right code after lockout: want ErrCodeLocked, got %v", err)
		}
		// A new code clears the lock.
		s.PutCode(ctx, "a@b.c", []byte("h2"), t0.Add(time.Minute)) //nolint:errcheck
		if err := s.ConsumeCode(ctx, "a@b.c", "203.0.113.1", []byte("h2"), t0.Add(time.Minute)); err != nil {
			t.Fatalf("new code after lockout: %v", err)
		}
	})
}

// guessWrong spends n wrong guesses on email from ip, sending new codes as the send
// window allows. It fails the test if the email locks early, and returns the time reached.
func guessWrong(t *testing.T, s *db.Store, email, ip string, n int, now time.Time) time.Time {
	t.Helper()
	ctx := context.Background()
	for n > 0 {
		if err := s.PutCode(ctx, email, []byte("h"), now); err != nil {
			now = now.Add(11 * time.Minute)
			continue
		}
		for i := 0; i < 4 && n > 0; i++ {
			if err := s.ConsumeCode(ctx, email, ip, []byte("bad"), now); errors.Is(err, db.ErrEmailLocked) {
				t.Fatalf("%s from %s locked early (%d wrong guesses left)", email, ip, n)
			}
			n--
		}
	}
	return now
}

// signInFrom puts a fresh code for email and tries the right one from ip.
func signInFrom(s *db.Store, email, ip string, now time.Time) error {
	ctx := context.Background()
	if err := s.PutCode(ctx, email, []byte("h"), now); err != nil && !errors.Is(err, db.ErrTooManyCodes) {
		return err
	}
	return s.ConsumeCode(ctx, email, ip, []byte("h"), now)
}

func TestOneAddressCantLockSomeoneElseOut(t *testing.T) {
	s := db.NewStore(dbtest.New(t))
	now := guessWrong(t, s, "a@b.c", "10.0.0.1", db.WrongCodesPerIP, t0).Add(11 * time.Minute)
	// The attacker's address is done for the day, even with the right code...
	if err := signInFrom(s, "a@b.c", "10.0.0.1", now); !errors.Is(err, db.ErrEmailLocked) {
		t.Fatalf("attacker IP: want ErrEmailLocked, got %v", err)
	}
	// ...but the owner, elsewhere, signs in.
	if err := signInFrom(s, "a@b.c", "192.0.2.7", now.Add(11*time.Minute)); err != nil {
		t.Fatalf("owner from another address: %v", err)
	}
	// The attacker's lock lifts after 24 hours.
	if err := signInFrom(s, "a@b.c", "10.0.0.1", now.Add(24*time.Hour)); err != nil {
		t.Fatalf("after a day: %v", err)
	}
}

func TestWrongCodesPerEmailAreCappedAcrossAddresses(t *testing.T) {
	s := db.NewStore(dbtest.New(t))
	now := t0
	ips := db.WrongCodesPerEmail / db.WrongCodesPerIP
	for i := 0; i < ips; i++ {
		now = guessWrong(t, s, "a@b.c", fmt.Sprintf("10.0.0.%d", i+1), db.WrongCodesPerIP, now)
	}
	now = now.Add(11 * time.Minute)
	if err := signInFrom(s, "a@b.c", "192.0.2.7", now); !errors.Is(err, db.ErrEmailLocked) {
		t.Fatalf("after %d wrong codes from %d addresses: want ErrEmailLocked, got %v", db.WrongCodesPerEmail, ips, err)
	}
	if err := signInFrom(s, "x@y.z", "10.0.0.1", now); err != nil {
		t.Fatalf("other addresses are unaffected: %v", err)
	}
}

func TestUsersAndSessions(t *testing.T) {
	s := db.NewStore(dbtest.New(t))
	ctx := context.Background()

	u, created, err := s.UpsertUser(ctx, "a@b.c")
	if err != nil || !created || u.ID == "" || u.Plan != models.PlanFree || u.Email != "a@b.c" {
		t.Fatalf("first upsert: %+v created=%v err=%v", u, created, err)
	}
	again, created, err := s.UpsertUser(ctx, "a@b.c")
	if err != nil || created || again.ID != u.ID {
		t.Fatalf("second upsert should return the same user: %+v created=%v err=%v", again, created, err)
	}

	if err := s.CreateSession(ctx, "j1", u.ID, time.Now().Add(time.Hour)); err != nil {
		t.Fatal(err)
	}
	got, err := s.SessionUser(ctx, "j1", u.ID)
	if err != nil || got.ID != u.ID || got.Email != "a@b.c" {
		t.Fatalf("SessionUser: %+v %v", got, err)
	}
	if _, err := s.SessionUser(ctx, "j1", "00000000-0000-0000-0000-000000000000"); !errors.Is(err, models.ErrNoSession) {
		t.Fatalf("other user id: want ErrNoSession, got %v", err)
	}
	if _, err := s.SessionUser(ctx, "j1", "not-a-uuid"); !errors.Is(err, models.ErrNoSession) {
		t.Fatalf("malformed user id: want ErrNoSession, got %v", err)
	}

	if err := s.CreateSession(ctx, "old", u.ID, time.Now().Add(-time.Second)); err != nil {
		t.Fatal(err)
	}
	if _, err := s.SessionUser(ctx, "old", u.ID); !errors.Is(err, models.ErrNoSession) {
		t.Fatalf("expired session: want ErrNoSession, got %v", err)
	}

	if err := s.DeleteSession(ctx, "j1"); err != nil {
		t.Fatal(err)
	}
	if _, err := s.SessionUser(ctx, "j1", u.ID); !errors.Is(err, models.ErrNoSession) {
		t.Fatalf("after logout: want ErrNoSession, got %v", err)
	}
}
