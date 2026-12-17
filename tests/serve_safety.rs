//! `trace serve` listens on loopback, which any web page the user visits can reach. It must
//! refuse browser requests (cross-site reads and writes, DNS rebinding) and stay responsive.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

struct Server { child: Child, port: u16, dir: PathBuf }
impl Drop for Server {
    fn drop(&mut self) { let _ = self.child.kill(); let _ = std::fs::remove_dir_all(&self.dir); }
}

fn trace(dir: &Path) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_trace"));
    c.current_dir(dir).env("HOME", dir.with_extension("home")).env_remove("TRACE_GRAPH").env_remove("TRACE_CLAUDE_ID");
    c
}

fn serve(tag: &str) -> Server {
    let dir = std::env::temp_dir().join(format!("trace-serve-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    assert!(trace(&dir).args(["init", "--project", "p"]).status().unwrap().success());
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let child = trace(&dir).args(["serve", "--port", &port.to_string()]).stdout(Stdio::null()).spawn().unwrap();
    let start = Instant::now();
    while TcpStream::connect(("127.0.0.1", port)).is_err() {
        assert!(start.elapsed() < Duration::from_secs(10), "serve did not start");
        std::thread::sleep(Duration::from_millis(20));
    }
    Server { child, port, dir }
}

/// Sends one raw request; returns (status, whole response text).
fn send(s: &Server, method: &str, path: &str, headers: &[(&str, &str)], body: &str) -> (u16, String) {
    let mut c = TcpStream::connect(("127.0.0.1", s.port)).unwrap();
    c.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let mut req = format!("{method} {path} HTTP/1.1\r\nConnection: close\r\nContent-Length: {}\r\n", body.len());
    if !headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("host")) {
        req.push_str(&format!("Host: 127.0.0.1:{}\r\n", s.port));
    }
    for (k, v) in headers { req.push_str(&format!("{k}: {v}\r\n")); }
    req.push_str("\r\n");
    req.push_str(body);
    c.write_all(req.as_bytes()).unwrap();
    let mut out = String::new();
    c.read_to_string(&mut out).expect("no answer within 5s");
    let status = out.split_whitespace().nth(1).and_then(|s| s.parse().ok()).unwrap_or(0);
    (status, out)
}

fn node_count(s: &Server) -> usize {
    let g: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(s.dir.join(".trace/graph.json")).unwrap()).unwrap();
    g["nodes"].as_object().unwrap().len()
}

const PUSH: &str = r#"{"type":"code","summary":"s","detail":"d","by":"a"}"#;
const JSON: (&str, &str) = ("Content-Type", "application/json");

#[test]
fn an_agent_can_push_and_read() {
    let s = serve("ok");
    let before = node_count(&s);
    let (code, resp) = send(&s, "POST", "/api/push", &[JSON], PUSH);
    assert_eq!(code, 200, "{resp}");
    assert_eq!(node_count(&s), before + 1);
    assert_eq!(send(&s, "GET", "/api/status", &[], "").0, 200);
    assert!(!resp.to_ascii_lowercase().contains("access-control-allow-origin"), "no CORS grant: {resp}");
}

#[test]
fn web_pages_cannot_write_or_read() {
    let s = serve("origin");
    let before = node_count(&s);
    // A "simple" cross-site POST (no preflight): text/plain, with the page's Origin.
    assert_eq!(send(&s, "POST", "/api/push", &[("Origin", "https://evil.example"), ("Content-Type", "text/plain")], PUSH).0, 403);
    assert_eq!(send(&s, "POST", "/api/push", &[("Origin", "https://evil.example"), JSON], PUSH).0, 403);
    assert_eq!(send(&s, "GET", "/api/nodes", &[("Origin", "https://evil.example")], "").0, 403);
    assert_eq!(send(&s, "POST", "/api/push", &[("Origin", "null"), JSON], PUSH).0, 403);
    // No Origin, but not JSON either (forms, sendBeacon, curl mistakes).
    assert_eq!(send(&s, "POST", "/api/push", &[("Content-Type", "text/plain")], PUSH).0, 415);
    assert_eq!(node_count(&s), before, "a refused request wrote a node");
}

#[test]
fn dns_rebinding_is_refused() {
    let s = serve("host");
    assert_eq!(send(&s, "GET", "/api/nodes", &[("Host", "evil.example:7384")], "").0, 403);
    assert_eq!(send(&s, "GET", "/api/nodes", &[("Host", "localhost")], "").0, 200);
    assert_eq!(send(&s, "GET", "/api/nodes", &[("Host", "[::1]:80")], "").0, 200);
}

#[test]
fn errors_are_valid_json() {
    let s = serve("errjson");
    let (code, resp) = send(&s, "POST", "/api/push", &[JSON], r#"{"type":"code","summary":"x\" broken"#);
    assert!(code >= 400);
    let body = resp.split("\r\n\r\n").nth(1).unwrap_or("");
    serde_json::from_str::<serde_json::Value>(body).unwrap_or_else(|e| panic!("not JSON ({e}): {body}"));
}

#[test]
fn a_huge_query_answers_quickly() {
    let s = serve("bigquery");
    // A big graph: 300 nodes of ~3 KB each.
    let mut g: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(s.dir.join(".trace/graph.json")).unwrap()).unwrap();
    let text = "lorem ipsum dolor sit amet ".repeat(120);
    for i in 1..=300 {
        let id = format!("node_{i:03}");
        g["nodes"][&id] = serde_json::json!({"id": id, "type": "code", "summary": text, "detail": text,
            "created_by": "a", "timestamp": "2026-01-01T00:00:00Z", "connects": [], "status": "done", "tags": []});
    }
    g["meta"]["node_counter"] = 300.into();
    std::fs::write(s.dir.join(".trace/graph.json"), g.to_string()).unwrap();
    let q = "word%20".repeat(60_000);
    let start = Instant::now();
    let (code, _) = send(&s, "GET", &format!("/api/search?q={q}&top=999999999"), &[], "");
    assert_eq!(code, 200);
    assert!(start.elapsed() < Duration::from_secs(3), "took {:?}", start.elapsed());
}
