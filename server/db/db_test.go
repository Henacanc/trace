package db_test

import (
	"context"
	"testing"

	"trace-server/db"
	"trace-server/db/dbtest"
)

func TestMigrateCreatesEveryTableOnceAndIsRepeatable(t *testing.T) {
	pool := dbtest.New(t) // already migrated once
	ctx := context.Background()
	for _, table := range []string{"users", "codes", "code_failures", "sessions", "licenses", "stripe_events"} {
		var ok bool
		if err := pool.QueryRow(ctx, `SELECT to_regclass($1) IS NOT NULL`, table).Scan(&ok); err != nil || !ok {
			t.Fatalf("table %s missing (err %v)", table, err)
		}
	}
	again, err := db.Migrate(ctx, pool)
	if err != nil || len(again) != 0 {
		t.Fatalf("second run should apply nothing, applied %v, err %v", again, err)
	}
}

func TestPlanIsConstrained(t *testing.T) {
	pool := dbtest.New(t)
	_, err := pool.Exec(context.Background(), `INSERT INTO users (email, plan) VALUES ('a@b.c', 'team')`)
	if err == nil {
		t.Fatal("plan 'team' should be rejected by the CHECK constraint")
	}
}
