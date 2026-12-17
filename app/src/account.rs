//! Signing in to a Trace account from the app: email → 6-digit code → a session token
//! (a JWT from the server) whose claims say the plan. The plan is written to `plan` in
//! ~/.trace/config.json, which the app's limits and trace-mcp read.
//!
//! The app reads the token's claims without checking its signature (the server's secret
//! never ships). The server checks it on every call it serves.

use serde::Deserialize;

use crate::settings::AppConfig;

/// Production account server.
pub const DEFAULT_API: &str = "https://api.usetrace.dev";
/// A token older than this is swapped for a fresh one at launch, picking up plan changes.
pub const REFRESH_AFTER_SECS: i64 = 7 * 24 * 60 * 60;

/// What a session token says.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Claims {
    pub email: String,
    pub plan: String,
    pub user_id: String,
    pub iat: i64,
    pub exp: i64,
}

/// What to do about the stored token when the app starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Launch { Nothing, Refresh, SignOut }

/// Why a background refresh didn't produce a new token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RefreshError {
    /// The server ended the session (signed out elsewhere, expired, revoked).
    SignedOut,
    /// No answer (offline, server down). Keep the current plan.
    Unreachable,
}

/// The server to talk to: `TRACE_API_URL`, then `account_api` in the config, then production.
pub fn api_base(config: &AppConfig) -> String {
    let pick = std::env::var("TRACE_API_URL").ok().filter(|v| !v.trim().is_empty())
        .or_else(|| Some(config.account_api.clone()).filter(|v| !v.trim().is_empty()))
        .unwrap_or_else(|| DEFAULT_API.to_string());
    pick.trim().trim_end_matches('/').to_string()
}

/// Reads a JWT's claims (no signature check: see the module comment).
pub fn decode_claims(token: &str) -> Option<Claims> {
    use base64::Engine as _;
    let mut parts = token.trim().split('.');
    let (_, payload, _, None) = (parts.next()?, parts.next()?, parts.next()?, parts.next()) else { return None };
    let raw = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(payload).ok()?;
    serde_json::from_slice(&raw).ok()
}

fn stored_token(config: &AppConfig) -> Option<&str> {
    config.extra.get("auth_token").and_then(|v| v.as_str())
}

/// The signed-in account, if the stored token is readable.
pub fn signed_in(config: &AppConfig) -> Option<Claims> { decode_claims(stored_token(config)?) }

pub fn launch_action(config: &AppConfig, now: i64) -> Launch {
    let Some(token) = stored_token(config) else { return Launch::Nothing };
    match decode_claims(token) {
        None => Launch::SignOut,
        Some(c) if now >= c.exp => Launch::SignOut,
        Some(c) if now - c.iat > REFRESH_AFTER_SECS => Launch::Refresh,
        Some(_) => Launch::Nothing,
    }
}

/// Stores a token from the server and takes the plan from it.
pub fn sign_in_with(config: &mut AppConfig, token: &str) -> Result<Claims, String> {
    let claims = decode_claims(token)
        .filter(|c| matches!(c.plan.as_str(), "free" | "pro" | "enterprise"))
        .ok_or_else(|| "The server's answer couldn't be read. Try again in a minute.".to_string())?;
    config.extra.insert("auth_token".into(), token.trim().into());
    config.extra.insert("account_email".into(), claims.email.clone().into());
    config.extra.insert("plan".into(), claims.plan.clone().into());
    Ok(claims)
}

/// Forgets the token and goes back to Free.
pub fn sign_out(config: &mut AppConfig) {
    config.extra.remove("auth_token");
    config.extra.remove("account_email");
    config.extra.insert("plan".into(), "free".into());
}

/// Applies a background refresh. Returns true when the config changed and should be saved.
/// Offline, or an answer that can't be read, keeps the current plan.
pub fn apply_refresh(config: &mut AppConfig, result: Result<String, RefreshError>) -> bool {
    match result {
        Ok(token) => sign_in_with(config, &token).is_ok(),
        Err(RefreshError::SignedOut) => { sign_out(config); true }
        Err(RefreshError::Unreachable) => false,
    }
}

const UNREACHABLE: &str = "Couldn't reach Trace's server. Check your connection and try again.";
const SERVER_TROUBLE: &str = "Something went wrong on our side. Try again in a minute.";

enum CallError {
    /// The server answered with an error status and (usually) a message for people.
    Status(u16, String),
    Transport,
}

/// Blocking calls to the account server. Run them off the UI thread.
pub struct Api { base: String, agent: ureq::Agent }

impl Api {
    pub fn new(base: &str) -> Self {
        let agent = ureq::AgentBuilder::new()
            .timeout(std::time::Duration::from_secs(15))
            .redirects(0)
            .build();
        Api { base: base.trim_end_matches('/').to_string(), agent }
    }

    fn post(&self, path: &str, token: Option<&str>, body: serde_json::Value) -> Result<serde_json::Value, CallError> {
        let mut req = self.agent.post(&format!("{}{path}", self.base));
        if let Some(t) = token { req = req.set("Authorization", &format!("Bearer {t}")); }
        match req.send_json(body) {
            Ok(resp) => resp.into_json().map_err(|_| CallError::Status(200, SERVER_TROUBLE.into())),
            Err(ureq::Error::Status(code, resp)) => {
                let msg = resp.into_json::<serde_json::Value>().ok()
                    .and_then(|v| v.get("error").and_then(|e| e.as_str()).map(str::to_string))
                    .unwrap_or_else(|| SERVER_TROUBLE.into());
                Err(CallError::Status(code, msg))
            }
            Err(ureq::Error::Transport(_)) => Err(CallError::Transport),
        }
    }

    fn message(e: CallError) -> String {
        match e { CallError::Status(_, m) => m, CallError::Transport => UNREACHABLE.into() }
    }

    /// Emails a sign-in code.
    pub fn request_code(&self, email: &str) -> Result<(), String> {
        self.post("/auth/signup", None, serde_json::json!({ "email": email, "intent": "signin" }))
            .map(|_| ()).map_err(Self::message)
    }

    /// Exchanges the code for a session token.
    pub fn verify(&self, email: &str, code: &str) -> Result<String, String> {
        let v = self.post("/auth/verify", None, serde_json::json!({ "email": email, "code": code, "want_token": true }))
            .map_err(Self::message)?;
        v.get("token").and_then(|t| t.as_str()).map(str::to_string).ok_or_else(|| SERVER_TROUBLE.into())
    }

    /// Swaps a token for a fresh one carrying the current plan.
    pub fn refresh(&self, token: &str) -> Result<String, RefreshError> {
        match self.post("/auth/refresh", Some(token), serde_json::json!({})) {
            Ok(v) => v.get("token").and_then(|t| t.as_str()).map(str::to_string).ok_or(RefreshError::Unreachable),
            Err(CallError::Status(401, _)) => Err(RefreshError::SignedOut),
            Err(_) => Err(RefreshError::Unreachable),
        }
    }

    /// Ends the session on the server. Best effort: signing out locally never waits on it.
    pub fn logout(&self, token: &str) {
        let _ = self.post("/auth/logout", Some(token), serde_json::json!({}));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    // Issued by the Go server's tests (server/middleware/auth_test.go, tokenVector).
    const GO_TOKEN: &str = "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJlbWFpbCI6ImFkYUBleGFtcGxlLmNvbSIsInBsYW4iOiJwcm8iLCJ1c2VyX2lkIjoiNmYxYzJkM2UtMDAwMC00MDAwLTgwMDAtMDAwMDAwMDAwMDAxIiwiaXNzIjoidHJhY2UiLCJzdWIiOiI2ZjFjMmQzZS0wMDAwLTQwMDAtODAwMC0wMDAwMDAwMDAwMDEiLCJleHAiOjE3Njg1OTIwMDAsImlhdCI6MTc2NjAwMDAwMCwianRpIjoiajEifQ.45YbW7x_UVPeTEB7dpixcmJ_sy4ujx6CR_65dD5JD5s";
    const IAT: i64 = 1_766_000_000;
    const EXP: i64 = 1_768_592_000;

    #[test]
    fn reads_tokens_made_by_the_server() {
        let c = decode_claims(GO_TOKEN).unwrap();
        assert_eq!(c, Claims {
            email: "ada@example.com".into(), plan: "pro".into(),
            user_id: "6f1c2d3e-0000-4000-8000-000000000001".into(), iat: IAT, exp: EXP,
        });
        for bad in ["", "abc", "a.b.c", "a.!!!.c", "x.eyJmb28iOjF9.y"] {
            assert_eq!(decode_claims(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn sign_in_and_out_set_the_plan() {
        let mut cfg: AppConfig = serde_json::from_str(r#"{"plan":"free","agent_name":"me"}"#).unwrap();
        assert!(sign_in_with(&mut cfg, "garbage").is_err());
        assert_eq!(cfg.extra["plan"], "free", "a bad token changes nothing");

        sign_in_with(&mut cfg, GO_TOKEN).unwrap();
        assert_eq!(cfg.extra["plan"], "pro");
        assert_eq!(cfg.extra["auth_token"], GO_TOKEN);
        assert_eq!(signed_in(&cfg).unwrap().email, "ada@example.com");
        assert_eq!(cfg.agent_name, "me", "other settings untouched");

        sign_out(&mut cfg);
        assert_eq!(cfg.extra["plan"], "free");
        assert!(!cfg.extra.contains_key("auth_token"));
        assert_eq!(signed_in(&cfg), None);
    }

    #[test]
    fn launch_refreshes_after_a_week_and_signs_out_when_expired() {
        let mut cfg = AppConfig::default();
        assert_eq!(launch_action(&cfg, IAT), Launch::Nothing, "not signed in");
        sign_in_with(&mut cfg, GO_TOKEN).unwrap();
        assert_eq!(launch_action(&cfg, IAT + 3600), Launch::Nothing);
        assert_eq!(launch_action(&cfg, IAT + REFRESH_AFTER_SECS - 1), Launch::Nothing);
        assert_eq!(launch_action(&cfg, IAT + REFRESH_AFTER_SECS + 1), Launch::Refresh);
        assert_eq!(launch_action(&cfg, EXP), Launch::SignOut, "the server would refuse it");
        cfg.extra.insert("auth_token".into(), "garbage".into());
        assert_eq!(launch_action(&cfg, IAT), Launch::SignOut);
    }

    #[test]
    fn refresh_results_offline_never_downgrades() {
        let mut cfg = AppConfig::default();
        sign_in_with(&mut cfg, GO_TOKEN).unwrap();
        assert!(!apply_refresh(&mut cfg, Err(RefreshError::Unreachable)), "nothing to save");
        assert_eq!(cfg.extra["plan"], "pro");
        assert!(!apply_refresh(&mut cfg, Ok("not a token".into())), "unreadable answer: keep what we have");
        assert_eq!(cfg.extra["auth_token"], GO_TOKEN);
        assert!(apply_refresh(&mut cfg, Err(RefreshError::SignedOut)));
        assert_eq!(cfg.extra["plan"], "free");
        assert!(signed_in(&cfg).is_none());
    }

    #[test]
    fn api_base_prefers_config_over_default() {
        let mut cfg = AppConfig::default();
        if std::env::var("TRACE_API_URL").is_err() {
            assert_eq!(api_base(&cfg), DEFAULT_API);
            cfg.account_api = "http://127.0.0.1:8788/".into();
            assert_eq!(api_base(&cfg), "http://127.0.0.1:8788");
        }
    }

    /// A one-request-at-a-time fake server: answers each request with the next reply and
    /// records "METHOD /path | authorization | body".
    fn fake(replies: Vec<(u16, &'static str)>) -> (String, Arc<Mutex<Vec<String>>>) {
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let base = format!("http://{}", server.server_addr().to_ip().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        std::thread::spawn(move || {
            for (status, body) in replies {
                let Ok(mut req) = server.recv() else { return };
                let mut sent = String::new();
                let _ = req.as_reader().read_to_string(&mut sent);
                let auth = req.headers().iter().find(|h| h.field.equiv("Authorization"))
                    .map(|h| h.value.to_string()).unwrap_or_default();
                log.lock().unwrap().push(format!("{} {} | {auth} | {sent}", req.method(), req.url()));
                let _ = req.respond(tiny_http::Response::from_string(body).with_status_code(status));
            }
        });
        (base, seen)
    }

    #[test]
    fn sign_in_calls() {
        let (base, seen) = fake(vec![
            (200, r#"{"ok":true}"#),
            (400, r#"{"error":"That code isn't right. Check the email and try again."}"#),
            (200, r#"{"token":"tok-1","user":{}}"#),
        ]);
        let api = Api::new(&base);
        api.request_code("ada@example.com").unwrap();
        assert_eq!(api.verify("ada@example.com", "000000").unwrap_err(), "That code isn't right. Check the email and try again.");
        assert_eq!(api.verify("ada@example.com", "123456").unwrap(), "tok-1");
        let seen = seen.lock().unwrap();
        assert!(seen[0].starts_with("POST /auth/signup") && seen[0].contains(r#""email":"ada@example.com""#) && seen[0].contains(r#""intent":"signin""#), "{}", seen[0]);
        assert!(seen[2].starts_with("POST /auth/verify") && seen[2].contains(r#""code":"123456""#) && seen[2].contains(r#""want_token":true"#), "{}", seen[2]);
    }

    #[test]
    fn refresh_and_logout_calls() {
        let (base, seen) = fake(vec![
            (200, r#"{"token":"tok-2"}"#),
            (401, r#"{"error":"Your session has ended. Sign in again."}"#),
            (200, r#"{"ok":true}"#),
        ]);
        let api = Api::new(&base);
        assert_eq!(api.refresh("tok-1"), Ok("tok-2".into()));
        assert_eq!(api.refresh("tok-1"), Err(RefreshError::SignedOut));
        api.logout("tok-2");
        let seen = seen.lock().unwrap();
        assert!(seen[0].starts_with("POST /auth/refresh | Bearer tok-1"), "{}", seen[0]);
        assert!(seen[2].starts_with("POST /auth/logout | Bearer tok-2"), "{}", seen[2]);
    }

    /// Against a real trace-server and a fake Resend that serves the last code at
    /// GET /code?to=... Run: TRACE_E2E_API=http://127.0.0.1:8788 TRACE_E2E_MAIL=http://127.0.0.1:8799
    /// TRACE_E2E_ADMIN=<admin secret> TRACE_E2E_CONFIG=<path> cargo test -p trace-app live_ -- --ignored
    #[test]
    #[ignore]
    fn live_sign_in_refresh_and_sign_out() {
        let var = |k: &str| std::env::var(k).unwrap_or_else(|_| panic!("set {k}"));
        let (base, mail, admin, path) = (var("TRACE_E2E_API"), var("TRACE_E2E_MAIL"), var("TRACE_E2E_ADMIN"), var("TRACE_E2E_CONFIG"));
        let email = "ada@example.com";
        let api = Api::new(&base);

        api.request_code(email).unwrap();
        let code = ureq::get(&format!("{mail}/code?to={email}")).call().unwrap().into_string().unwrap();
        assert_eq!(code.len(), 6);
        assert!(api.verify(email, "000000").is_err() || code == "000000");
        let token = api.verify(email, &code).unwrap();
        let mut cfg = AppConfig::default();
        let who = sign_in_with(&mut cfg, &token).unwrap();
        assert_eq!((who.email.as_str(), who.plan.as_str()), (email, "free"));
        crate::settings::save_config_to(std::path::Path::new(&path), &cfg);

        // The plan changes on the server (here: the admin override); a refresh brings it in.
        let me: serde_json::Value = ureq::get(&format!("{base}/auth/me")).set("Authorization", &format!("Bearer {token}"))
            .call().unwrap().into_json().unwrap();
        let uid = me["user"]["id"].as_str().unwrap().to_string();
        ureq::post(&format!("{base}/admin/users/{uid}/plan")).set("X-Admin-Secret", &admin)
            .send_json(serde_json::json!({ "plan": "pro" })).unwrap();
        let fresh = api.refresh(&token).unwrap();
        assert!(apply_refresh(&mut cfg, Ok(fresh.clone())));
        assert_eq!(cfg.extra["plan"], "pro");
        assert_eq!(api.refresh(&token), Err(RefreshError::SignedOut), "the old session ended");
        crate::settings::save_config_to(std::path::Path::new(&path), &cfg);

        api.logout(&fresh);
        assert_eq!(api.refresh(&fresh), Err(RefreshError::SignedOut), "logout ended it on the server");
    }

    #[test]
    fn no_server_is_a_plain_message_and_never_a_sign_out() {
        let api = Api::new("http://127.0.0.1:9"); // discard port: nothing listens
        assert!(api.request_code("ada@example.com").unwrap_err().contains("Couldn't reach"));
        assert_eq!(api.refresh("tok"), Err(RefreshError::Unreachable));
        let (base, _) = fake(vec![(502, "<html>bad gateway</html>")]);
        assert!(Api::new(&base).verify("a@b.c", "123456").unwrap_err().contains("Something went wrong"));
    }
}
