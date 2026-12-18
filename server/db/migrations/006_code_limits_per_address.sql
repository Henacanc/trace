-- Sign-in code limits (F9/F1):
-- * each code has a generation, and wrong tries are counted per code and client address,
--   so five wrong tries lock that code for that address only, never for everyone;
-- * at most 10 codes go to one email per 24 hours (day_sends since day_started_at).
ALTER TABLE codes
    ADD COLUMN generation     bigint      NOT NULL DEFAULT 1,
    ADD COLUMN day_sends      integer     NOT NULL DEFAULT 1,
    ADD COLUMN day_started_at timestamptz NOT NULL DEFAULT now();
UPDATE codes SET day_sends = sends, day_started_at = window_started_at;

ALTER TABLE code_failures ADD COLUMN generation bigint;
CREATE INDEX code_failures_email_ip_at ON code_failures (email, ip, at);
