//! A safeguard records which model hit the guardrail, from TRACE_MODEL / TRACE_EFFORT /
//! TRACE_PROVIDER, in the node's `agent` object. And a CLI push never drops fields
//! that other tools (the app) wrote on existing nodes.

use std::path::{Path, PathBuf};
use std::process::Command;

fn trace(dir: &Path) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_trace"));
    c.current_dir(dir).env("HOME", dir.with_extension("home"))
        .env_remove("TRACE_GRAPH").env_remove("TRACE_CLAUDE_ID")
        .env_remove("TRACE_MODEL").env_remove("TRACE_EFFORT").env_remove("TRACE_PROVIDER")
        .env_remove("TRACE_SESSION_ID").env_remove("TRACE_CONTEXT_USED").env_remove("TRACE_CONTEXT_MAX");
    c
}

fn fresh(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("trace-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    assert!(trace(&dir).args(["init", "--project", tag]).status().unwrap().success());
    dir
}

fn push(dir: &Path, env: &[(&str, &str)], ty: &str, summary: &str) -> String {
    let mut c = trace(dir);
    c.args(["push", "--type", ty, "--summary", summary, "--detail", "plain detail", "--by", "backend"]);
    for (k, v) in env { c.env(k, v); }
    let out = c.output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

fn graph(dir: &Path) -> serde_json::Value {
    serde_json::from_str(&std::fs::read_to_string(dir.join(".trace/graph.json")).unwrap()).unwrap()
}

#[test]
fn safeguard_records_model_effort_and_provider() {
    let dir = fresh("sg-agent");
    let id = push(&dir, &[("TRACE_MODEL", "claude-sonnet-4-6"), ("TRACE_EFFORT", "high"), ("TRACE_PROVIDER", "Anthropic")],
        "safeguard", "Refused to log raw tokens");
    let n = &graph(&dir)["nodes"][&id];
    assert_eq!(n["agent"]["name"], "backend");
    assert_eq!(n["agent"]["model"], "claude-sonnet-4-6");
    assert_eq!(n["agent"]["effort"], "high");
    assert_eq!(n["agent"]["provider"], "Anthropic");
    assert_eq!(n["detail"], "plain detail", "detail stays the agent's own text");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn only_the_fields_that_are_set_are_recorded() {
    let dir = fresh("sg-partial");
    let id = push(&dir, &[("TRACE_EFFORT", "low")], "safeguard", "Effort only");
    let agent = &graph(&dir)["nodes"][&id]["agent"];
    assert_eq!(agent["effort"], "low");
    assert!(agent.get("model").is_none() && agent.get("provider").is_none(), "{agent}");

    let id = push(&dir, &[], "safeguard", "Nothing set");
    assert!(graph(&dir)["nodes"][&id].get("agent").is_none(), "no env, no agent object");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_push_keeps_fields_other_tools_wrote() {
    let dir = fresh("sg-keep");
    let id = push(&dir, &[], "plan", "A plan");
    let path = dir.join(".trace/graph.json");
    let mut g = graph(&dir);
    g["nodes"][&id]["plan_version"] = 3.into();
    g["nodes"][&id]["agent"] = serde_json::json!({ "name": "backend", "model": "m1" });
    std::fs::write(&path, serde_json::to_string(&g).unwrap()).unwrap();

    push(&dir, &[], "code", "Another push");
    let n = &graph(&dir)["nodes"][&id];
    assert_eq!(n["plan_version"], 3, "unknown field dropped");
    assert_eq!(n["agent"]["model"], "m1", "agent dropped");
    let _ = std::fs::remove_dir_all(&dir);
}
