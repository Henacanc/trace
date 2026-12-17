// Command trace-server is Trace's account, billing and license API.
//
//	trace-server            serve (migrates the database first)
//	trace-server -migrate   apply migrations and exit (needs only DATABASE_URL)
package main

import (
	"context"
	"errors"
	"flag"
	"fmt"
	"log"
	"net/http"
	"os"
	"os/signal"
	"syscall"
	"time"

	"trace-server/billing"
	"trace-server/config"
	"trace-server/db"
	"trace-server/handlers"
	"trace-server/mail"
	"trace-server/middleware"
	"trace-server/models"
)

func main() {
	migrateOnly := flag.Bool("migrate", false, "apply database migrations and exit")
	flag.Parse()
	ctx, stop := signal.NotifyContext(context.Background(), os.Interrupt, syscall.SIGTERM)
	defer stop()
	if err := run(ctx, *migrateOnly); err != nil {
		log.Fatal(err)
	}
}

func run(ctx context.Context, migrateOnly bool) error {
	if migrateOnly {
		url := os.Getenv("DATABASE_URL")
		if url == "" {
			return errors.New("DATABASE_URL is not set")
		}
		return migrate(ctx, url)
	}

	cfg, err := config.Load(os.Getenv)
	if err != nil {
		return err
	}
	signer, err := models.NewSigner(cfg.LicenseSigningKey)
	if err != nil {
		return fmt.Errorf("LICENSE_SIGNING_KEY: %w", err)
	}
	if err := migrate(ctx, cfg.DatabaseURL); err != nil {
		return err
	}
	pool, err := db.Open(ctx, cfg.DatabaseURL)
	if err != nil {
		return err
	}
	defer pool.Close()
	store := db.NewStore(pool)

	srv := &handlers.Server{
		Store:  store,
		Tokens: middleware.Tokens{Secret: cfg.JWTSecret},
		Mail:   mail.NewResend(cfg.ResendAPIKey, cfg.EmailFrom),
		Pay:    billing.NewStripe(cfg.StripeSecretKey),
		Signer: signer,
		Cfg:    cfg,
	}
	go cleanupLoop(ctx, store)

	httpSrv := &http.Server{
		Addr:              cfg.Addr,
		Handler:           srv.Routes(),
		ReadHeaderTimeout: 10 * time.Second,
		ReadTimeout:       20 * time.Second,
		WriteTimeout:      30 * time.Second,
		IdleTimeout:       90 * time.Second,
		MaxHeaderBytes:    16 << 10,
	}
	errc := make(chan error, 1)
	go func() {
		ipMode := "the connection's address (TRUST_PROXY off)"
		if cfg.TrustProxy {
			ipMode = "X-Forwarded-For from a loopback or private-network proxy (TRUST_PROXY on)"
		}
		log.Printf("trace-server listening on %s (site %s); rate limits key on %s", cfg.Addr, cfg.SiteOrigin, ipMode)
		errc <- httpSrv.ListenAndServe()
	}()
	select {
	case err := <-errc:
		return err
	case <-ctx.Done():
	}
	log.Print("shutting down")
	shutdownCtx, cancel := context.WithTimeout(context.Background(), 15*time.Second)
	defer cancel()
	return httpSrv.Shutdown(shutdownCtx)
}

func migrate(ctx context.Context, url string) error {
	pool, err := db.Open(ctx, url)
	if err != nil {
		return err
	}
	defer pool.Close()
	applied, err := db.Migrate(ctx, pool)
	for _, name := range applied {
		log.Printf("migrated %s", name)
	}
	return err
}

// cleanupLoop removes expired sessions and stale codes every hour.
func cleanupLoop(ctx context.Context, store *db.Store) {
	t := time.NewTicker(time.Hour)
	defer t.Stop()
	for {
		if s, c, err := store.Cleanup(ctx); err != nil && ctx.Err() == nil {
			log.Printf("cleanup: %v", err)
		} else if s+c > 0 {
			log.Printf("cleanup: %d sessions, %d codes", s, c)
		}
		select {
		case <-ctx.Done():
			return
		case <-t.C:
		}
	}
}
