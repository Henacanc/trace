//! `trace context` returns 10 nodes on Free (5 hot + 5 warm) and 25 on Pro and
//! Enterprise (5 hot + 20 warm). The plan comes from ~/.trace/config.json, which the
//! app writes after sign-in; no file or no plan means Free.

use std::path::{Path, PathBuf};
use std::process::Command;

fn home(dir: &Path) -> PathBuf { dir.with_extension("home") }

fn trace(dir: &Path) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_trace"));
    c.current_dir(dir).env("HOME", home(dir))
        .env_remove("TRACE_GRAPH").env_remove("TRACE_CLAUDE_ID");
    c
}

/// A graph with 30 nodes, so the plan (not the graph's size) decides the count.
fn graph_of_30(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("trace-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(home(&dir));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir_all(home(&dir).join(".trace")).unwrap();
    assert!(trace(&dir).args(["init", "--project", tag]).status().unwrap().success());
    for i in 0..30 {
        let s = trace(&dir).args(["push", "--type", "code", "--summary", &format!("auth change {i}"),
            "--detail", "d", "--by", "backend"]).status().unwrap();
        assert!(s.success());
    }
    dir
}

fn set_plan(dir: &Path, config: &str) {
    std::fs::write(home(dir).join(".trace/config.json"), config).unwrap();
}

/// (hot, warm) lengths from `trace context`.
fn context(dir: &Path) -> (usize, usize) {
    let out = trace(dir).args(["context", "--task", "auth change"]).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    (v["hot"].as_array().unwrap().len(), v["warm"].as_array().unwrap().len())
}

#[test]
fn context_size_follows_the_plan() {
    let dir = graph_of_30("ctx-plan");

    assert_eq!(context(&dir), (5, 5), "no config.json means Free");
    set_plan(&dir, r#"{"plan":"free"}"#);
    assert_eq!(context(&dir), (5, 5));
    set_plan(&dir, r#"{"plan":"pro"}"#);
    assert_eq!(context(&dir), (5, 20), "Pro returns 25 nodes");
    set_plan(&dir, r#"{"plan":" Enterprise "}"#);
    assert_eq!(context(&dir), (5, 20), "Enterprise matches Pro; case and spaces ignored");
    set_plan(&dir, r#"{"plan":"gold"}"#);
    assert_eq!(context(&dir), (5, 5), "an unknown plan is Free");
    set_plan(&dir, "not json");
    assert_eq!(context(&dir), (5, 5), "a broken config is Free, not an error");

    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(home(&dir));
}
