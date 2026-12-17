# Trace server. `make test-db` once, then `make test`.

GO       ?= GOTOOLCHAIN=local go
DOCKER   ?= docker
PG_NAME  ?= trace-pg-test
PG_PORT  ?= 55432
PG_IMAGE ?= postgres:16
BIN      ?= bin/trace-server

.PHONY: build vet test test-db test-db-stop keygen migrate run

build: ## Build bin/trace-server
	$(GO) build -o $(BIN) .

vet:
	$(GO) vet ./...

test: ## Run every test (needs `make test-db`)
	$(GO) test ./...

test-db: ## Start a throwaway Postgres on 127.0.0.1:$(PG_PORT) (reuses the container)
	@if $(DOCKER) ps -a --format '{{.Names}}' | grep -qx '$(PG_NAME)'; then \
		$(DOCKER) start $(PG_NAME) >/dev/null; \
	else \
		$(DOCKER) run -d --name $(PG_NAME) -e POSTGRES_PASSWORD=test -e POSTGRES_DB=trace_test \
			-p 127.0.0.1:$(PG_PORT):5432 $(PG_IMAGE) >/dev/null; \
	fi
	@for i in $$(seq 1 30); do \
		$(DOCKER) exec $(PG_NAME) pg_isready -U postgres -h 127.0.0.1 >/dev/null 2>&1 && \
			{ echo "Postgres ready on 127.0.0.1:$(PG_PORT)"; exit 0; }; \
		sleep 1; \
	done; echo "Postgres did not start; see: $(DOCKER) logs $(PG_NAME)" >&2; exit 1

test-db-stop: ## Remove the test Postgres container (test data only)
	$(DOCKER) rm -f $(PG_NAME)

keygen: ## Print a new LICENSE_SIGNING_KEY / LICENSE_PUBLIC_KEY pair
	@$(GO) run ./cmd/keygen

migrate: ## Apply migrations to $$DATABASE_URL and exit
	$(GO) run . -migrate

run: build ## Run the server with the environment from .env, if present
	@set -a; [ -f .env ] && . ./.env; set +a; ./$(BIN)
