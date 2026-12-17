-- Wrong sign-in codes are counted per (email, client address) and per email, each over
-- 24 hours, in their own table. Replaces 002's single per-email counter, which let anyone
-- lock any email out of sign-in for a day.
ALTER TABLE codes
    DROP COLUMN wrong_today,
    DROP COLUMN wrong_window_started_at;

CREATE TABLE code_failures (
    email text        NOT NULL,
    ip    text        NOT NULL,
    at    timestamptz NOT NULL
);
CREATE INDEX code_failures_email_at ON code_failures (email, at);
