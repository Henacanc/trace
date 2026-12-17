-- Wrong sign-in codes per email over 24 hours. A new code does not reset this, so
-- requesting fresh codes can't buy unlimited guesses.
ALTER TABLE codes
    ADD COLUMN wrong_today             integer NOT NULL DEFAULT 0,
    ADD COLUMN wrong_window_started_at timestamptz;
