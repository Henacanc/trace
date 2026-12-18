-- When each person last signed in, for the admin panel. Sessions are deleted on sign-out,
-- so this lives on the user. Refreshing a session is not a sign-in.
ALTER TABLE users ADD COLUMN last_sign_in_at timestamptz;
UPDATE users u SET last_sign_in_at = s.at
	FROM (SELECT user_id, max(signed_in_at) AS at FROM sessions GROUP BY user_id) s
	WHERE s.user_id = u.id;
