# trace-server

Accounts, billing and license keys for Trace. Go, PostgreSQL, Stripe, Resend.

```sh
make test-db      # throwaway Postgres 16 in Docker on 127.0.0.1:55432
make test         # every test, against that database
make keygen       # a new license signing key pair
make build        # bin/trace-server
make migrate      # apply migrations to $DATABASE_URL and exit
make run          # build, load .env, serve
```

The server applies migrations itself at startup, so `make migrate` is only for running them
ahead of a deploy.

## Configuration

All variables are required except those with a default. A missing or invalid value stops
startup with one message listing every problem. So does using one value for two secrets
(`JWT_SECRET`, `STRIPE_SECRET_KEY`, `STRIPE_WEBHOOK_SECRET`, `RESEND_API_KEY`,
`ADMIN_SECRET`, `LICENSE_SIGNING_KEY`): generate each one separately.

| Variable | |
|---|---|
| `DATABASE_URL` | `postgres://…` |
| `JWT_SECRET` | 32+ random bytes. Signs sessions and keys the sign-in code hashes. Rotating it signs everyone out |
| `STRIPE_SECRET_KEY` | `sk_live_…` / `sk_test_…` |
| `STRIPE_WEBHOOK_SECRET` | `whsec_…` of the webhook endpoint below |
| `STRIPE_PRICE_PRO` | Price ID of the $9/month Pro subscription |
| `RESEND_API_KEY` | `re_…` |
| `EMAIL_FROM` | default `Trace <hello@usetrace.dev>`; the domain must be verified in Resend |
| `ADMIN_SECRET` | 24+ characters, sent as `X-Admin-Secret` |
| `LICENSE_SIGNING_KEY` | from `make keygen`. Keep secret; changing it invalidates every key already sent |
| `SITE_ORIGIN` | the website's exact origin, e.g. `https://usetrace.dev`: https, no path. The only CORS origin; also the base of Stripe's return URLs. Plain `http://` is accepted only for a loopback host (`localhost`, `127.0.0.1`, `[::1]`) |
| `ADDR` | default `127.0.0.1:8787` (put a TLS proxy in front; set `0.0.0.0:8787` only if clients reach the server directly, and then leave `TRUST_PROXY` off) |
| `TRUST_PROXY` | `true` (or `1`) behind a reverse proxy, to rate-limit by the last `X-Forwarded-For` value (the one the proxy adds). The header only counts on connections from loopback or a private network, where the proxy sits; anything other than `true`/`1`/`false`/`0` stops the server at startup |

`make keygen` also prints `LICENSE_PUBLIC_KEY`: the app embeds it to check keys offline.

## Deploying

- Serve the API on the same site as the pages (e.g. `api.usetrace.dev`). The session cookie is
  `HttpOnly; SameSite=Strict`, and `Secure` unless `SITE_ORIGIN` is plain-http loopback.
  The site and API must share a registrable domain (`usetrace.dev` / `api.usetrace.dev`).
- In Stripe, add a webhook endpoint `https://<api>/billing/webhook` with the events
  `checkout.session.completed`, `customer.subscription.created`, `customer.subscription.updated`,
  `customer.subscription.deleted` and `invoice.payment_failed`. Turn on the customer portal.
  Each event only names the subscription: the server reads its current state from Stripe
  (`STRIPE_SECRET_KEY` needs read access to subscriptions) and grants Pro only for an active,
  trialing or past-due subscription to `STRIPE_PRICE_PRO`. Late or reordered events can't undo
  a cancellation, and a Payment Link for another price on the same account never gives Pro.
- Rate limits (per client address): `/auth/*` 20 a minute; `/billing` (not the webhook), `/license` and `/admin` 60 a minute. They are kept in memory, per process. With several instances, each has its own budget.
- `GET /healthz` answers 200 while the database is reachable.

## API

Session tokens are HS256 JWTs. Besides `sub`, `jti`, `iat` and `exp` they carry `email`,
`plan` and `user_id` for the app to read; the server itself always takes the plan from the
database.

Errors are always `{ "error": "message a person can read" }`. Bodies are JSON, at most 64 KB;
every POST must send `Content-Type: application/json` (anything else gets 415), so a form on
another site can't drive the API.
Signed-in routes take the session cookie (website) or `Authorization: Bearer <token>` (app, CLI).

| Route | Auth | Body → reply |
|---|---|---|
| `POST /auth/signup` | | `{ email, intent? }` → `{ ok }`; emails a 6-digit code. 3 per address per 10 min, 10 per address per 24 h (429 with `Retry-After`) |
| `POST /auth/verify` | | `{ email, code, want_token? }` → `{ user, new_user, expires_at, token? }` and the cookie. Codes expire in 10 min; 5 wrong tries from one client lock the code for that client |
| `GET /auth/me` | user | `{ user }` |
| `POST /auth/refresh` | user | → `{ user, expires_at, token? }`: a new 30-day session whose token has the current plan; the old session ends. Bearer callers get `token`, cookie callers a new cookie. Single-use (a second refresh of the same session gets 401), and refused 90 days after the original sign-in |
| `POST /auth/logout-all` | user | ends every session of this user (all devices); clears the cookie |
| `POST /auth/logout` | | ends the session if any; always clears the cookie |
| `POST /billing/checkout` | user | `{ plan: "free" \| "pro" }` → `{ url }` (Stripe Checkout) or `{}` for Free |
| `POST /billing/portal` | user | → `{ url }` of Stripe's billing portal |
| `POST /billing/webhook` | Stripe signature | Stripe events; each event id is applied once |
| `POST /license/activate` | the key | `{ license_key }` → `{ plan, email, activated_at, renews_at }` |
| `GET /license/validate` | the key | `X-License-Key` header → `{ valid: true, plan, renews_at }` or `{ valid: false, reason: "invalid" \| "revoked" \| "expired" }` |
| `POST /license/revoke` | user | `{ license_key }` of your own key → `{ revoked, replacement_sent }`; a new key is emailed while you pay |
| `GET /admin/users` | admin | `?q=&limit=&offset=` → `{ users, total }` |
| `GET /admin/stats` | admin | user and license counts, `mrr_estimate_usd` |
| `POST /admin/users/{id}/plan` | admin | `{ plan }`; a paid plan without a live key gets one by email |
| `POST /admin/license/revoke` | admin | `{ license_key }`; no replacement |

`/auth/*` allows 20 requests per client per minute. A client is an IPv4 address or an
IPv6 /64. Wrong sign-in codes lock per client and email: 5 per code, 10 a day. There is
no lock per email alone, so wrong guesses from other clients never stop the owner signing
in with the right code. Guessing from many clients is bounded per code instead: 25 wrong
tries in all burn the code (the owner requests a new one), so with 10 codes a day an
email takes at most 250 guesses a day, 1 in 4,000 for a 6-digit code.

No CAPTCHA yet. The cost: anyone who knows an email can spend its 10 codes for the day
(3 per 10 min), and its owner can't get a new code until the first is 24 hours old.
Signed-in sessions are unaffected. If that or guessing from many clients shows up, add a
CAPTCHA to `/auth/signup`.

## Known limits

- Two Checkout pages opened before either is paid (Back from Stripe, or two tabs) can both be
  paid. The second payment's subscription replaces the first in the database, and the first
  keeps billing until it is cancelled in Stripe. Watch for customers with two active
  subscriptions until checkout refuses a second open session.

## License keys

Kept for command-line activation later; the app uses sign-in instead. Each Pro purchase
still mints a key (emailed for the record) and the `/license/*` routes work.
`TRACE-` followed by base32 in groups of 8: version, license id, plan, issue time and an
Ed25519 signature over them. Pasted keys may differ in case, spaces and dashes.

## Layout

```
main.go            startup, migrations, graceful shutdown, hourly cleanup
config/            environment
db/                pool, embedded migrations, every query (store*.go), dbtest helper
models/            users, plans, license key format
middleware/        sessions (JWT + jti in `sessions`), admin secret, CORS, rate limit, logging
handlers/          the routes above
billing/           Stripe Checkout and portal
mail/              Resend: sign-in code and license emails
cmd/keygen/        `make keygen`
```
