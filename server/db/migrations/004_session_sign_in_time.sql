-- Each session remembers when its person actually signed in, carried across refreshes,
-- so refreshing can't keep one sign-in alive forever.
ALTER TABLE sessions ADD COLUMN signed_in_at timestamptz NOT NULL DEFAULT now();
UPDATE sessions SET signed_in_at = created_at;
