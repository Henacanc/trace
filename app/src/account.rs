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
/// Only https is used, or plain http to this machine (local testing): anything else would
/// send the session token across the network unencrypted, so it falls back to production.
pub fn api_base(config: &AppConfig) -> String {
    let env = std::env::var("TRACE_API_URL").unwrap_or_default();
    let chosen = [env.as_str(), config.account_api.as_str()].into_iter()
        .map(|v| v.trim().trim_end_matches('/'))
        .find(|v| !v.is_empty());
    match chosen {
        Some(v) if safe_base(v) => v.to_string(),
        Some(v) => {
            static WARNED: std::sync::Once = std::sync::Once::new();
            let v = v.to_string();
            WARNED.call_once(move || eprintln!(
                "[trace-app] ignoring account server {v}: only https, or http to this machine; using {DEFAULT_API}"));
            DEFAULT_API.to_string()
        }
        None => DEFAULT_API.to_string(),
    }
}

/// Where the stored token was issued. Refresh and logout go there, never to a server
/// configured later (which would receive the token).
const SERVER_KEY: &str = "account_server";

/// The server the stored token belongs to.
pub fn token_server(config: &AppConfig) -> String {
    config.extra.get(SERVER_KEY).and_then(|v| v.as_str()).filter(|s| safe_base(s))
        .map(str::to_string).unwrap_or_else(|| api_base(config))
}

fn safe_base(url: &str) -> bool {
    let Some((scheme, rest)) = url.split_once("://") else { return false };
    let authority = rest.split('/').next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') { return false; }
    match scheme {
        "https" => true,
        "http" => {
            let host = if let Some(v6) = authority.strip_prefix('[') {
                v6.split(']').next().unwrap_or("")
            } else {
                authority.rsplit_once(':').map_or(authority, |(h, _)| h)
            };
            host == "localhost" || host.parse::<std::net::IpAddr>().is_ok_and(|ip| ip.is_loopback())
        }
        _ => false,
    }
}

/// Reads a JWT's claims (no signature check: see the module comment).
pub fn decode_claims(token: &str) -> Option<Claims> {
    use base64::Engine as _;
    let mut parts = token.trim().split('.');
    let (_, payload, _, None) = (parts.next()?, parts.next()?, parts.next()?, parts.next()) else { return None };
    let raw = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(payload).ok()?;
    serde_json::from_slice(&raw).ok()
}

/// The file key a token falls back to when there is no keyring (and older versions used).
const FILE_KEY: &str = "auth_token";

/// The session token, if signed in.
pub fn token(config: &AppConfig) -> Option<&str> { config.session.token.as_deref() }
fn stored_token(config: &AppConfig) -> Option<&str> { token(config) }

/// At launch: read the token from the keyring, once. A token found in config.json (an older
/// version, or no keyring last time) is moved into the keyring when it takes it. Returns
/// true when config.json should be saved (to drop the token from it).
///
/// A keyring that can't be read (locked, no Secret Service) leaves the session unknown, not
/// signed out: the plan stays as it is, and Settings says why.
pub fn load_token(config: &mut AppConfig) -> bool {
    if let Some(t) = config.extra.get(FILE_KEY).and_then(|v| v.as_str()).map(str::to_string) {
        config.session.token = Some(t);
        return keep_token(config);
    }
    match config.session.store.get() {
        Ok(t) => { config.session.token = t; config.session.note = None; }
        Err(e) => {
            config.session.token = None;
            config.session.note = Some(format!("Couldn't read your sign-in from the system keyring ({e}). Unlock it and restart Trace, or sign in again."));
        }
    }
    false
}

/// Puts the current token in the keyring, or, with none available, in config.json (0600),
/// noting that in Settings. Returns true when config.json lost the token.
fn keep_token(config: &mut AppConfig) -> bool {
    let Some(t) = config.session.token.clone() else { return false };
    match config.session.store.set(&t) {
        Ok(()) => {
            config.session.note = None;
            config.extra.remove(FILE_KEY).is_some()
        }
        Err(e) => {
            config.extra.insert(FILE_KEY.into(), t.into());
            config.session.note = Some(format!("No system keyring is available ({e}), so your sign-in is kept in ~/.trace/config.json, readable only by you."));
            false
        }
    }
}

/// The signed-in account, if the stored token is readable.
pub fn signed_in(config: &AppConfig) -> Option<Claims> { decode_claims(stored_token(config)?) }

pub fn launch_action(config: &AppConfig, now: i64) -> Launch {
    let Some(token) = stored_token(config) else { return Launch::Nothing };
    match decode_claims(token) {
        None => Launch::SignOut,
        Some(c) if now >= c.exp => Launch::SignOut,
        Some(c) if now.saturating_sub(c.iat) > REFRESH_AFTER_SECS => Launch::Refresh,
        Some(_) => Launch::Nothing,
    }
}

/// Stores a token from the server (the one configured now) and takes the plan from it.
pub fn sign_in_with(config: &mut AppConfig, token: &str) -> Result<Claims, String> {
    let server = api_base(config);
    store_session(config, token, &server)
}

fn store_session(config: &mut AppConfig, token: &str, server: &str) -> Result<Claims, String> {
    let claims = decode_claims(token)
        .filter(|c| matches!(c.plan.as_str(), "free" | "pro" | "enterprise"))
        .ok_or_else(|| "The server's answer couldn't be read. Try again in a minute.".to_string())?;
    config.session.token = Some(token.trim().into());
    keep_token(config);
    config.extra.insert("account_email".into(), claims.email.clone().into());
    config.extra.insert(SERVER_KEY.into(), server.into());
    config.extra.insert("plan".into(), claims.plan.clone().into());
    Ok(claims)
}

/// Signs out here and queues the session to be ended on the server (see `end_logouts`):
/// the app is Free at once, and a logout the server doesn't confirm (offline, an error,
/// the app closed first) is retried at later launches instead of leaving the session
/// usable on the server until it expires.
pub fn sign_out(config: &mut AppConfig) {
    if let Some(token) = config.session.token.clone() {
        let server = token_server(config);
        queue_logout(config, PendingLogout { server, token });
        config.session.flush_requested = true;
    }
    forget_session(config);
}

/// Forgets the token and goes back to Free, without queueing a logout: for sessions the
/// server has already ended or refuses (expired, revoked, unreadable).
pub fn forget_session(config: &mut AppConfig) {
    config.session.token = None;
    config.extra.remove(SERVER_KEY);
    config.extra.remove(FILE_KEY);
    config.session.note = config.session.store.delete().err()
        .map(|e| format!("Signed out, but the system keyring wouldn't remove the old sign-in ({e})."));
    config.extra.remove("account_email");
    config.extra.insert("plan".into(), "free".into());
}

/// A session signed out here whose end the server hasn't confirmed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingLogout { pub server: String, pub token: String }

/// Where the queue goes when there is no keyring: config.json (0600), like the token.
const PENDING_FILE_KEY: &str = "logout_pending";
/// A queue longer than this drops its oldest entries.
const MAX_PENDING: usize = 16;
/// Serializes read-modify-write of the keyring queue (the UI thread queues, a worker ends).
static PENDING_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn parse_pending(raw: &str) -> Vec<PendingLogout> {
    raw.lines().filter_map(|l| l.split_once('\t'))
        .map(|(server, token)| PendingLogout { server: server.into(), token: token.into() })
        .filter(|p| safe_base(&p.server) && !p.token.is_empty())
        .collect()
}

fn join_pending(list: &[PendingLogout]) -> String {
    list.iter().map(|p| format!("{}\t{}", p.server, p.token)).collect::<Vec<_>>().join("\n")
}

fn file_pending(config: &AppConfig) -> Vec<PendingLogout> {
    config.extra.get(PENDING_FILE_KEY).and_then(|v| v.as_str()).map(parse_pending).unwrap_or_default()
}

fn set_file_pending(config: &mut AppConfig, list: &[PendingLogout]) {
    if list.is_empty() { config.extra.remove(PENDING_FILE_KEY); }
    else { config.extra.insert(PENDING_FILE_KEY.into(), join_pending(list).into()); }
}

fn queue_logout(config: &mut AppConfig, entry: PendingLogout) {
    let _g = PENDING_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let store = config.session.pending.clone();
    if let Ok(current) = store.get() {
        let mut list = current.as_deref().map(parse_pending).unwrap_or_default();
        list.retain(|p| p.token != entry.token);
        list.push(entry.clone());
        let skip = list.len().saturating_sub(MAX_PENDING);
        if store.set(&join_pending(&list[skip..])).is_ok() { return; }
    }
    // No keyring: the private config file, where the token itself was kept.
    let mut list = file_pending(config);
    list.retain(|p| p.token != entry.token);
    list.push(entry);
    let skip = list.len().saturating_sub(MAX_PENDING);
    set_file_pending(config, &list[skip..]);
}

/// The queued sign-outs still worth sending: a token past its expiry is refused by the
/// server anyway, so it is left out (and dropped the next time the queue is written).
pub fn pending_logouts(config: &AppConfig, now: i64) -> Vec<PendingLogout> {
    let mut list = config.session.pending.get().ok().flatten().as_deref().map(parse_pending).unwrap_or_default();
    for p in file_pending(config) {
        if !list.iter().any(|q| q.token == p.token) { list.push(p); }
    }
    list.retain(|p| decode_claims(&p.token).is_some_and(|c| now < c.exp));
    list
}

/// Asks each server to end its session (blocking: run it off the UI thread). Sessions the
/// server ended, or no longer knows, leave the keyring queue; the rest stay for the next
/// try. Returns the tokens that ended, for `drop_ended`.
pub fn end_logouts(store: &dyn crate::token::Store, list: &[PendingLogout], now: i64) -> Vec<String> {
    let ended: Vec<String> = list.iter()
        .filter(|p| Api::new(&p.server).logout(&p.token))
        .map(|p| p.token.clone()).collect();
    let _g = PENDING_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if let Ok(Some(raw)) = store.get() {
        let rest: Vec<PendingLogout> = parse_pending(&raw).into_iter()
            .filter(|p| !ended.contains(&p.token) && still_valid(p, now))
            .collect();
        let _ = if rest.is_empty() { store.delete() } else { store.set(&join_pending(&rest)) };
    }
    ended
}

fn still_valid(p: &PendingLogout, now: i64) -> bool { decode_claims(&p.token).is_some_and(|c| now < c.exp) }

/// Removes ended sessions from the config-file queue (the keyring one is handled by
/// `end_logouts`). Returns true when config.json should be saved.
pub fn drop_ended(config: &mut AppConfig, ended: &[String], now: i64) -> bool {
    let before = file_pending(config);
    let after: Vec<PendingLogout> = before.iter()
        .filter(|p| !ended.contains(&p.token) && still_valid(p, now)).cloned().collect();
    if after.len() == before.len() { return false; }
    set_file_pending(config, &after);
    true
}

/// Applies a background refresh. Returns true when the config changed and should be saved.
/// Offline, or an answer that can't be read, keeps the current plan.
pub fn apply_refresh(config: &mut AppConfig, result: Result<String, RefreshError>) -> bool {
    match result {
        Ok(token) => {
            let server = token_server(config);
            store_session(config, &token, &server).is_ok()
        }
        Err(RefreshError::SignedOut) => { forget_session(config); true }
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
        // Answers are small JSON; read at most 64 KiB of one, so a broken or hostile
        // server can't make the app buffer gigabytes.
        fn read(resp: ureq::Response) -> Option<serde_json::Value> {
            use std::io::Read;
            serde_json::from_reader(resp.into_reader().take(64 * 1024)).ok()
        }
        match req.send_json(body) {
            Ok(resp) => read(resp).ok_or_else(|| CallError::Status(200, SERVER_TROUBLE.into())),
            Err(ureq::Error::Status(code, resp)) => {
                let msg = read(resp)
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

    /// Ends the session on the server. True when it has ended: the server confirmed, or
    /// no longer knows the session (401). Offline or a server error is false: try again.
    pub fn logout(&self, token: &str) -> bool {
        match self.post("/auth/logout", Some(token), serde_json::json!({})) {
            Ok(_) | Err(CallError::Status(401, _)) => true,
            Err(_) => false,
        }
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
        assert_eq!(token(&cfg), Some(GO_TOKEN));
        assert_eq!(signed_in(&cfg).unwrap().email, "ada@example.com");
        assert_eq!(cfg.agent_name, "me", "other settings untouched");

        sign_out(&mut cfg);
        assert_eq!(cfg.extra["plan"], "free");
        assert_eq!(token(&cfg), None);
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
        load_token(&mut cfg);
        assert_eq!(launch_action(&cfg, IAT), Launch::SignOut);
    }

    #[test]
    fn refresh_results_offline_never_downgrades() {
        let mut cfg = AppConfig::default();
        sign_in_with(&mut cfg, GO_TOKEN).unwrap();
        assert!(!apply_refresh(&mut cfg, Err(RefreshError::Unreachable)), "nothing to save");
        assert_eq!(cfg.extra["plan"], "pro");
        assert!(!apply_refresh(&mut cfg, Ok("not a token".into())), "unreadable answer: keep what we have");
        assert_eq!(token(&cfg), Some(GO_TOKEN));
        assert!(apply_refresh(&mut cfg, Err(RefreshError::SignedOut)));
        assert_eq!(cfg.extra["plan"], "free");
        assert!(signed_in(&cfg).is_none());
    }

    #[test]
    fn api_base_refuses_plain_http_except_loopback() {
        let mut cfg = AppConfig::default();
        if std::env::var("TRACE_API_URL").is_ok() { return; }
        for (set, want) in [
            ("https://api.example.com", "https://api.example.com"),
            ("http://127.0.0.1:8788", "http://127.0.0.1:8788"),
            ("http://localhost:8788", "http://localhost:8788"),
            ("http://[::1]:8788", "http://[::1]:8788"),
            // The token would cross the network in cleartext: use production instead.
            ("http://api.example.com", DEFAULT_API),
            ("http://localhost.evil.com", DEFAULT_API),
            ("http://127.0.0.1.nip.io", DEFAULT_API),
            ("ftp://api.example.com", DEFAULT_API),
            ("api.example.com", DEFAULT_API),
            ("https://user:pw@api.example.com", DEFAULT_API),
        ] {
            cfg.account_api = set.into();
            assert_eq!(api_base(&cfg), want, "{set}");
        }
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
        assert!(api.logout("tok-2"));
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
        crate::settings::save_config_to(std::path::Path::new(&path), &cfg).unwrap();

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
        crate::settings::save_config_to(std::path::Path::new(&path), &cfg).unwrap();

        assert!(api.logout(&fresh));
        assert_eq!(api.refresh(&fresh), Err(RefreshError::SignedOut), "logout ended it on the server");
    }

    use crate::token::{Memory, Slot, Store};

    /// Like a machine with no Secret Service, or a locked keyring.
    struct NoKeyring;
    impl Store for NoKeyring {
        fn get(&self) -> Result<Option<String>, String> { Err("no keyring here".into()) }
        fn set(&self, _: &str) -> Result<(), String> { Err("no keyring here".into()) }
        fn delete(&self) -> Result<(), String> { Err("no keyring here".into()) }
    }

    /// The config a new launch reads back from disk, using `store`.
    fn relaunch(cfg: &AppConfig, store: Arc<dyn Store>) -> AppConfig {
        let mut next: AppConfig = serde_json::from_str(&serde_json::to_string(cfg).unwrap()).unwrap();
        next.session = Slot::with_store(store);
        next
    }

    #[test]
    fn the_token_lives_in_the_keyring_not_in_config_json() {
        let store = Arc::new(Memory::default());
        let mut cfg = AppConfig { session: Slot::with_store(store.clone()), ..Default::default() };
        sign_in_with(&mut cfg, GO_TOKEN).unwrap();
        assert_eq!(store.get().unwrap().as_deref(), Some(GO_TOKEN));
        let json = serde_json::to_string(&cfg).unwrap();
        assert!(!json.contains(GO_TOKEN), "token written to config.json: {json}");
        assert_eq!(cfg.session.note(), None);

        let mut next = relaunch(&cfg, store.clone());
        assert!(!load_token(&mut next), "nothing to rewrite");
        assert_eq!(signed_in(&next).unwrap().email, "ada@example.com");
        sign_out(&mut next);
        assert_eq!(store.get().unwrap(), None, "sign-out removes it from the keyring");
    }

    #[test]
    fn a_token_left_in_config_json_moves_to_the_keyring() {
        let store = Arc::new(Memory::default());
        let mut cfg: AppConfig = serde_json::from_str(&format!(r#"{{"plan":"pro","auth_token":"{GO_TOKEN}"}}"#)).unwrap();
        cfg.session = Slot::with_store(store.clone());
        assert!(load_token(&mut cfg), "config.json must be rewritten without the token");
        assert!(!cfg.extra.contains_key("auth_token"));
        assert_eq!(store.get().unwrap().as_deref(), Some(GO_TOKEN));
        assert_eq!(signed_in(&cfg).unwrap().plan, "pro");
    }

    #[test]
    fn without_a_keyring_the_token_stays_in_the_private_file_and_says_so() {
        let mut cfg = AppConfig { session: Slot::with_store(Arc::new(NoKeyring)), ..Default::default() };
        sign_in_with(&mut cfg, GO_TOKEN).unwrap();
        assert_eq!(cfg.extra["auth_token"], GO_TOKEN);
        assert!(cfg.session.note().unwrap().contains("config.json"), "{:?}", cfg.session.note());

        let mut next = relaunch(&cfg, Arc::new(NoKeyring));
        load_token(&mut next);
        assert_eq!(signed_in(&next).unwrap().email, "ada@example.com");
        sign_out(&mut next);
        assert!(!next.extra.contains_key("auth_token"));
        assert_eq!(signed_in(&next), None);
    }

    #[test]
    fn an_unreadable_keyring_at_launch_is_not_a_sign_out() {
        let mut cfg: AppConfig = serde_json::from_str(r#"{"plan":"pro","account_email":"ada@example.com"}"#).unwrap();
        cfg.session = Slot::with_store(Arc::new(NoKeyring));
        assert!(!load_token(&mut cfg));
        assert_eq!(launch_action(&cfg, IAT), Launch::Nothing);
        assert_eq!(cfg.extra["plan"], "pro", "trace-mcp reads plan: a locked keyring must not downgrade it");
        assert!(cfg.session.note().is_some(), "the person is told why they look signed out");
    }

    #[test]
    fn a_token_with_an_absurd_issue_time_does_not_overflow() {
        use base64::Engine as _;
        let claims = r#"{"email":"a@b.c","plan":"pro","user_id":"u","iat":-9223372036854775808,"exp":9223372036854775807}"#;
        let tok = format!("x.{}.y", base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(claims));
        let mut cfg = AppConfig::default();
        sign_in_with(&mut cfg, &tok).unwrap();
        assert_eq!(launch_action(&cfg, IAT), Launch::Refresh);
    }

    #[test]
    fn a_huge_answer_is_refused_not_read_whole() {
        let body: &'static str = Box::leak(format!(r#"{{"token":"{}"}}"#, "a".repeat(8 << 20)).into_boxed_str());
        let (base, _) = fake(vec![(200, body)]);
        assert_eq!(Api::new(&base).refresh("t"), Err(RefreshError::Unreachable));
    }

    /// The real platform keyring, across two processes (a store that only lives in memory
    /// would pass a same-process check). Run: cargo test -p trace-app keyring_ -- --ignored
    #[test]
    #[ignore]
    fn keyring_keeps_the_token_for_the_next_process() {
        let user = format!("test-{}", std::process::id());
        let store = crate::token::Keyring { user: user.clone() };
        store.set("tok-across-processes").unwrap();
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--ignored", "--exact", "account::tests::keyring_probe", "--nocapture"])
            .env("TRACE_KEYRING_PROBE", &user).output().unwrap();
        let _ = store.delete();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stdout));
        assert_eq!(store.get().unwrap(), None);
    }

    #[test]
    #[ignore]
    fn keyring_probe() {
        let Ok(user) = std::env::var("TRACE_KEYRING_PROBE") else { return };
        let got = crate::token::Keyring { user }.get().unwrap();
        assert_eq!(got.as_deref(), Some("tok-across-processes"));
    }

    #[test]
    fn the_token_only_goes_back_to_the_server_that_issued_it() {
        let mut cfg = AppConfig { account_api: "http://127.0.0.1:7001".into(), ..Default::default() };
        sign_in_with(&mut cfg, GO_TOKEN).unwrap();
        cfg.account_api = "https://staging.example".into(); // pointed elsewhere later
        assert_eq!(token_server(&cfg), "http://127.0.0.1:7001");
        assert!(apply_refresh(&mut cfg, Ok(GO_TOKEN.into())));
        assert_eq!(token_server(&cfg), "http://127.0.0.1:7001", "a refresh keeps the issuer");
        sign_out(&mut cfg);
        assert_eq!(token_server(&cfg), "https://staging.example");
    }

    // ── Z-4: a sign-out the server didn't confirm is retried, not forgotten ──────

    fn two_stores() -> (Arc<Memory>, Arc<Memory>, AppConfig) {
        let (session, pending) = (Arc::new(Memory::default()), Arc::new(Memory::default()));
        let cfg = AppConfig { session: Slot::with_stores(session.clone(), pending.clone()), ..Default::default() };
        (session, pending, cfg)
    }

    #[test]
    fn signing_out_queues_the_session_until_the_server_ends_it() {
        let (session, pending, mut cfg) = two_stores();
        cfg.account_api = "http://127.0.0.1:7001".into();
        sign_in_with(&mut cfg, GO_TOKEN).unwrap();
        sign_out(&mut cfg);
        assert_eq!(session.get().unwrap(), None, "no longer signed in here");
        assert_eq!(signed_in(&cfg), None);
        assert_eq!(cfg.extra["plan"], "free");
        let queued = pending_logouts(&cfg, IAT);
        assert_eq!(queued, vec![PendingLogout { server: "http://127.0.0.1:7001".into(), token: GO_TOKEN.into() }]);
        assert!(cfg.session.flush_requested, "the app should try to end it now");
        assert!(!serde_json::to_string(&cfg).unwrap().contains(GO_TOKEN), "queued in the keyring, not config.json");

        let mut next = relaunch(&cfg, session);
        next.session = Slot::with_stores(next.session.store.clone(), pending);
        assert_eq!(pending_logouts(&next, IAT), queued, "the queue survives a restart");
    }

    #[test]
    fn a_failed_logout_stays_queued_and_a_confirmed_one_leaves() {
        let (base, seen) = fake(vec![(503, r#"{"error":"down"}"#), (200, r#"{"ok":true}"#)]);
        let (_, pending, mut cfg) = two_stores();
        cfg.account_api = base;
        sign_in_with(&mut cfg, GO_TOKEN).unwrap();
        sign_out(&mut cfg);

        let ended = end_logouts(pending.as_ref(), &pending_logouts(&cfg, IAT), IAT);
        assert!(ended.is_empty());
        assert_eq!(pending_logouts(&cfg, IAT).len(), 1, "a 503 is not an ended session");

        let ended = end_logouts(pending.as_ref(), &pending_logouts(&cfg, IAT), IAT);
        assert_eq!(ended, vec![GO_TOKEN.to_string()]);
        assert!(pending_logouts(&cfg, IAT).is_empty());
        assert_eq!(pending.get().unwrap(), None, "an empty queue leaves nothing in the keyring");
        assert!(seen.lock().unwrap().iter().all(|r| r.starts_with(&format!("POST /auth/logout | Bearer {GO_TOKEN}"))));
    }

    #[test]
    fn a_session_the_server_no_longer_knows_counts_as_ended() {
        let (base, _) = fake(vec![(401, r#"{"error":"Your session has ended."}"#)]);
        let (_, pending, mut cfg) = two_stores();
        cfg.account_api = base;
        sign_in_with(&mut cfg, GO_TOKEN).unwrap();
        sign_out(&mut cfg);
        assert_eq!(end_logouts(pending.as_ref(), &pending_logouts(&cfg, IAT), IAT).len(), 1);
        assert!(pending_logouts(&cfg, IAT).is_empty());
    }

    #[test]
    fn offline_keeps_it_queued() {
        let (_, pending, mut cfg) = two_stores();
        cfg.account_api = "http://127.0.0.1:9".into(); // nothing listens
        sign_in_with(&mut cfg, GO_TOKEN).unwrap();
        sign_out(&mut cfg);
        assert!(end_logouts(pending.as_ref(), &pending_logouts(&cfg, IAT), IAT).is_empty());
        assert_eq!(pending_logouts(&cfg, IAT).len(), 1);
    }

    #[test]
    fn expired_sessions_leave_the_queue_without_a_call() {
        let (_, _, mut cfg) = two_stores();
        cfg.account_api = "http://127.0.0.1:9".into();
        sign_in_with(&mut cfg, GO_TOKEN).unwrap();
        sign_out(&mut cfg);
        assert!(pending_logouts(&cfg, EXP).is_empty(), "the server refuses an expired token anyway");
    }

    #[test]
    fn signing_out_twice_while_offline_queues_both() {
        use base64::Engine as _;
        let other = format!("x.{}.y", base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(
            format!(r#"{{"email":"b@c.d","plan":"free","user_id":"u2","iat":{IAT},"exp":{EXP}}}"#)));
        let (_, _, mut cfg) = two_stores();
        sign_in_with(&mut cfg, GO_TOKEN).unwrap();
        sign_out(&mut cfg);
        sign_in_with(&mut cfg, &other).unwrap();
        sign_out(&mut cfg);
        let tokens: Vec<String> = pending_logouts(&cfg, IAT).into_iter().map(|p| p.token).collect();
        assert_eq!(tokens, vec![GO_TOKEN.to_string(), other]);
    }

    #[test]
    fn a_session_the_server_already_ended_is_not_queued() {
        let (_, _, mut cfg) = two_stores();
        sign_in_with(&mut cfg, GO_TOKEN).unwrap();
        assert!(apply_refresh(&mut cfg, Err(RefreshError::SignedOut)));
        assert_eq!(signed_in(&cfg), None);
        assert!(pending_logouts(&cfg, IAT).is_empty());
    }

    #[test]
    fn without_a_keyring_the_queue_lives_in_the_private_file() {
        let mut cfg = AppConfig { session: Slot::with_stores(Arc::new(NoKeyring), Arc::new(NoKeyring)), ..Default::default() };
        sign_in_with(&mut cfg, GO_TOKEN).unwrap();
        sign_out(&mut cfg);
        assert_eq!(pending_logouts(&cfg, IAT).len(), 1);
        let next = relaunch(&cfg, Arc::new(NoKeyring));
        assert_eq!(pending_logouts(&next, IAT).len(), 1, "kept in config.json (0600) for the next launch");
        let mut next = next;
        drop_ended(&mut next, &[GO_TOKEN.to_string()], IAT);
        assert!(pending_logouts(&next, IAT).is_empty());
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
