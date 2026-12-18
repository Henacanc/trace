-- The Checkout session each person has open, so a second click, tab or retry reuses it
-- instead of starting a second payable Checkout (two subscriptions, two charges).
CREATE TABLE checkout_sessions (
    user_id    uuid PRIMARY KEY REFERENCES users (id) ON DELETE CASCADE,
    session_id text NOT NULL,
    url        text NOT NULL,
    expires_at timestamptz NOT NULL,
    created_at timestamptz NOT NULL
);
