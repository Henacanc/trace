//! Several agents pushing at the same moment must not overwrite each other's nodes.

use std::process::Command;

fn trace(dir: &std::path::Path) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_trace"));
    c.current_dir(dir).env("HOME", dir).env_remove("TRACE_GRAPH").env_remove("TRACE_CLAUDE_ID");
    c
}

#[test]
fn parallel_pushes_keep_every_node() {
    let dir = std::env::temp_dir().join(format!("trace-concurrency-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    assert!(trace(&dir).args(["init", "--project", "race"]).status().unwrap().success());

    const N: usize = 24;
    let children: Vec<_> = (0..N)
        .map(|i| trace(&dir)
            .args(["push", "--type", "code", "--summary", &format!("push {i}"), "--detail", "x", "--by", &format!("agent{}", i % 3)])
            .stdout(std::process::Stdio::null())
            .spawn().unwrap())
        .collect();
    for mut c in children { assert!(c.wait().unwrap().success(), "a push failed"); }

    let graph: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join(".trace/graph.json")).unwrap()).unwrap();
    let summaries: std::collections::HashSet<String> = graph["nodes"].as_object().unwrap().values()
        .filter_map(|n| n["summary"].as_str())
        .filter(|s| s.starts_with("push "))
        .map(String::from)
        .collect();
    assert_eq!(summaries.len(), N, "lost {} of {N} concurrent pushes", N - summaries.len());
    assert!(!dir.join(".trace/.graph.lock").exists(), "lock file left behind");
    let _ = std::fs::remove_dir_all(&dir);
}
