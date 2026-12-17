package db_test

import (
	"context"
	"testing"
	"time"

	"trace-server/db"
	"trace-server/db/dbtest"
)

func TestCleanupDropsOnlyDeadRows(t *testing.T) {
	s := db.NewStore(dbtest.New(t))
	ctx := context.Background()
	u, _, _ := s.UpsertUser(ctx, "a@b.c")
	s.CreateSession(ctx, "live", u.ID, time.Now().Add(time.Hour))         //nolint:errcheck
	s.CreateSession(ctx, "dead", u.ID, time.Now().Add(-time.Hour))        //nolint:errcheck
	s.PutCode(ctx, "old@b.c", []byte("h"), time.Now().Add(-48*time.Hour)) //nolint:errcheck
	s.PutCode(ctx, "new@b.c", []byte("h"), time.Now())                    //nolint:errcheck

	sessions, codes, err := s.Cleanup(ctx)
	if err != nil || sessions != 1 || codes != 1 {
		t.Fatalf("removed %d sessions, %d codes, err %v", sessions, codes, err)
	}
	if _, err := s.SessionUser(ctx, "live", u.ID); err != nil {
		t.Fatal("live session removed")
	}
}
