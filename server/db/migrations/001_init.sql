-- Trace accounts, sign-in codes, sessions, licenses and Stripe bookkeeping.

CREATE TABLE users (
    id                     uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    email                  text NOT NULL UNIQUE,              -- stored lower-case
    plan                   text NOT NULL DEFAULT 'free' CHECK (plan IN ('free', 'pro', 'enterprise')),
    stripe_customer_id     text UNIQUE,
    stripe_subscription_id text,
    plan_renews_at         timestamptz,                        -- end of the paid period
    stripe_synced_at       timestamptz,                        -- created time of the last subscription event applied
    created_at             timestamptz NOT NULL DEFAULT now(),
    updated_at             timestamptz NOT NULL DEFAULT now()
);

-- One pending sign-in code per email. Only an HMAC-SHA256 of the code is stored.
CREATE TABLE codes (
    email             text PRIMARY KEY,
    code_hash         bytea NOT NULL,
    expires_at        timestamptz NOT NULL,
    attempts          integer NOT NULL DEFAULT 0,             -- wrong guesses on this code
    sends             integer NOT NULL DEFAULT 1,             -- codes sent in the current window
    window_started_at timestamptz NOT NULL DEFAULT now()      -- start of the 10-minute send window
);

-- token is the JWT's jti, never the JWT itself.
CREATE TABLE sessions (
    token      text PRIMARY KEY,
    user_id    uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    created_at timestamptz NOT NULL DEFAULT now(),
    expires_at timestamptz NOT NULL
);
CREATE INDEX sessions_user_id ON sessions (user_id);

CREATE TABLE licenses (
    id           uuid PRIMARY KEY,                             -- also signed into the key
    key          text NOT NULL UNIQUE,
    user_id      uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    plan         text NOT NULL CHECK (plan IN ('pro', 'enterprise')),
    created_at   timestamptz NOT NULL DEFAULT now(),
    activated_at timestamptz,
    revoked_at   timestamptz
);
CREATE INDEX licenses_user_id ON licenses (user_id);

-- Stripe retries webhooks; an event id is processed once.
CREATE TABLE stripe_events (
    id          text PRIMARY KEY,
    type        text NOT NULL,
    received_at timestamptz NOT NULL DEFAULT now()
);
