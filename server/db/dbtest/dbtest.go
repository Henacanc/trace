// Package dbtest gives each test its own migrated Postgres schema.
// Start the database with `make test-db`; set TEST_DATABASE_URL to use another one.
package dbtest

import (
	"context"
	"crypto/rand"
	"encoding/hex"
	"os"
	"testing"

	"github.com/jackc/pgx/v5/pgxpool"

	"trace-server/db"
)

const defaultURL = "postgres://postgres:test@127.0.0.1:55432/trace_test?sslmode=disable"

// New returns a pool whose search_path is a fresh schema with all migrations applied.
// The schema is dropped when the test ends. A missing database fails the test, so a
// forgotten `make test-db` can never look like a pass.
func New(t *testing.T) *pgxpool.Pool {
	t.Helper()
	url := os.Getenv("TEST_DATABASE_URL")
	if url == "" {
		url = defaultURL
	}
	ctx := context.Background()
	admin, err := db.Open(ctx, url)
	if err != nil {
		t.Fatalf("test database unavailable (run `make test-db`): %v", err)
	}
	b := make([]byte, 6)
	rand.Read(b) //nolint:errcheck
	schema := "t_" + hex.EncodeToString(b)
	if _, err := admin.Exec(ctx, "CREATE SCHEMA "+schema); err != nil {
		t.Fatal(err)
	}
	cfg, err := pgxpool.ParseConfig(url)
	if err != nil {
		t.Fatal(err)
	}
	cfg.ConnConfig.RuntimeParams["search_path"] = schema
	pool, err := pgxpool.NewWithConfig(ctx, cfg)
	if err != nil {
		t.Fatal(err)
	}
	if _, err := db.Migrate(ctx, pool); err != nil {
		t.Fatalf("migrate: %v", err)
	}
	t.Cleanup(func() {
		pool.Close()
		admin.Exec(context.Background(), "DROP SCHEMA "+schema+" CASCADE") //nolint:errcheck
		admin.Close()
	})
	return pool
}
