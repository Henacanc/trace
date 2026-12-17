//! A graph folder can come from a cloned repository, so its contents are untrusted:
//! nothing in it may hang the CLI, redirect its writes, or make it overwrite nodes.

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

fn fresh(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("trace-safety-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    assert!(trace(&dir).args(["init", "--project", "p"]).status().unwrap().success());
    dir
}

fn trace(dir: &Path) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_trace"));
    c.current_dir(dir).env("HOME", dir.with_extension("home")).env_remove("TRACE_GRAPH").env_remove("TRACE_CLAUDE_ID");
    c
}

/// Runs a push, killing it if it takes longer than `secs`.
fn push_within(dir: &Path, secs: u64) -> Output {
    let mut child = trace(dir)
        .args(["push", "--type", "code", "--summary", "s", "--detail", "d", "--by", "a"])
        .stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let start = Instant::now();
    while child.try_wait().unwrap().is_none() {
        if start.elapsed() > Duration::from_secs(secs) {
            child.kill().unwrap();
            panic!("push still running after {secs}s (spinning or hung)");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    child.wait_with_output().unwrap()
}

fn graph(dir: &Path) -> serde_json::Value {
    serde_json::from_str(&std::fs::read_to_string(dir.join(".trace/graph.json")).unwrap()).unwrap()
}

fn set_graph(dir: &Path, g: &serde_json::Value) {
    std::fs::write(dir.join(".trace/graph.json"), serde_json::to_string(g).unwrap()).unwrap();
}

#[test]
fn a_lock_path_that_is_a_directory_fails_instead_of_spinning() {
    let dir = fresh("lockdir");
    let lock = dir.join(".trace/.graph.lock");
    std::fs::create_dir_all(lock.join("x")).unwrap();
    std::fs::File::open(&lock).unwrap().set_modified(std::time::SystemTime::now() - Duration::from_secs(3600)).unwrap();
    let out = push_within(&dir, 5);
    assert!(!out.status.success());
}

#[test]
fn an_old_lock_file_does_not_block() {
    let dir = fresh("oldlock");
    std::fs::write(dir.join(".trace/.graph.lock"), "4242").unwrap();
    let out = push_within(&dir, 3);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
}

#[test]
fn a_counter_at_its_limit_refuses_instead_of_wrapping() {
    let dir = fresh("counter-max");
    push_within(&dir, 5);
    let mut g = graph(&dir);
    let first = g["nodes"].as_object().unwrap().keys().next().unwrap().clone();
    g["nodes"]["node_000"] = g["nodes"][&first].clone();
    g["nodes"]["node_000"]["id"] = "node_000".into();
    g["nodes"]["node_000"]["summary"] = "keep me".into();
    g["meta"]["node_counter"] = u64::MAX.into();
    set_graph(&dir, &g);
    let out = push_within(&dir, 5);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success() && !err.contains("panicked"), "want a clean error, got: {err}");
    assert_eq!(graph(&dir)["nodes"]["node_000"]["summary"], "keep me");
}

#[test]
fn a_counter_behind_the_nodes_never_overwrites_one() {
    let dir = fresh("counter-behind");
    for _ in 0..2 { push_within(&dir, 5); }
    let before = graph(&dir)["nodes"].as_object().unwrap().len();
    let mut g = graph(&dir);
    g["meta"]["node_counter"] = 0.into();
    set_graph(&dir, &g);
    assert!(push_within(&dir, 5).status.success());
    assert_eq!(graph(&dir)["nodes"].as_object().unwrap().len(), before + 1, "a push replaced an existing node");
}

#[cfg(unix)]
#[test]
fn a_lock_path_that_is_a_symlink_is_refused() {
    let dir = fresh("locklink");
    let target = dir.join("created-elsewhere");
    std::os::unix::fs::symlink(&target, dir.join(".trace/.graph.lock")).unwrap();
    let out = push_within(&dir, 5);
    assert!(!out.status.success());
    assert!(!target.exists(), "the lock followed a planted symlink and created {}", target.display());
}

fn graph_bytes(p: &Path) -> Vec<u8> { std::fs::read(p).unwrap() }

#[test]
fn graphs_at_or_above_home_are_never_used() {
    // base/.trace/graph.json sits above home; home/.trace is the registry folder.
    let base = fresh("above");
    let home = base.join("home");
    let proj = home.join("proj");
    std::fs::create_dir_all(&proj).unwrap();
    std::fs::create_dir_all(home.join(".trace")).unwrap();
    std::fs::copy(base.join(".trace/graph.json"), home.join(".trace/graph.json")).unwrap();
    let (above, at_home) = (graph_bytes(&base.join(".trace/graph.json")), graph_bytes(&home.join(".trace/graph.json")));
    let out = Command::new(env!("CARGO_BIN_EXE_trace")).current_dir(&proj).env("HOME", &home)
        .env_remove("TRACE_GRAPH").env_remove("TRACE_CLAUDE_ID")
        .args(["push", "--type", "code", "--summary", "s", "--detail", "d", "--by", "a"]).output().unwrap();
    assert!(!out.status.success(), "pushed into a graph outside the project");
    assert_eq!(graph_bytes(&base.join(".trace/graph.json")), above);
    assert_eq!(graph_bytes(&home.join(".trace/graph.json")), at_home);
}

#[test]
fn init_refuses_the_home_folder() {
    let dir = std::env::temp_dir().join(format!("trace-safety-inithome-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_trace")).current_dir(&dir).env("HOME", &dir)
        .env_remove("TRACE_GRAPH").args(["init", "--project", "p"]).output().unwrap();
    assert!(!out.status.success());
    assert!(!dir.join(".trace/graph.json").exists(), "a graph inside ~/.trace");
}

#[test]
fn without_home_nothing_is_written_to_the_working_folder() {
    let dir = std::env::temp_dir().join(format!("trace-safety-nohome-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("proj")).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_trace")).current_dir(dir.join("proj")).env_remove("HOME")
        .env_remove("TRACE_GRAPH").args(["init", "--project", "p"]).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    // The project graph is fine; the registry (normally ~/.trace) must not land in the project.
    assert!(!dir.join("proj/.trace/projects.json").exists(), "registry written into the project");
}

#[test]
fn a_broken_registry_is_never_overwritten() {
    let dir = fresh("badreg");
    let reg = dir.with_extension("home").join(".trace/projects.json");
    std::fs::create_dir_all(reg.parent().unwrap()).unwrap();
    std::fs::write(&reg, "{ not json, but the user's data").unwrap();
    // Another project registers itself under the same home.
    let second = dir.with_extension("second");
    let _ = std::fs::remove_dir_all(&second);
    std::fs::create_dir_all(&second).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_trace")).current_dir(&second).env("HOME", dir.with_extension("home"))
        .env_remove("TRACE_GRAPH").args(["init", "--project", "second"]).output().unwrap();
    assert!(String::from_utf8_lossy(&out.stderr).contains("projects.json"), "say why it wasn't registered");
    push_within(&dir, 5);
    assert_eq!(std::fs::read_to_string(&reg).unwrap(), "{ not json, but the user's data");
}

#[cfg(unix)]
#[test]
fn a_new_trace_home_is_private() {
    use std::os::unix::fs::PermissionsExt;
    let dir = fresh("homeperm");
    let mode = std::fs::metadata(dir.with_extension("home").join(".trace")).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o700, "~/.trace is {mode:o}");
}

#[test]
fn trace_graph_names_the_graph() {
    let dir = fresh("envgraph");
    let other = fresh("envgraph-target");
    let out = trace(&dir).env("TRACE_GRAPH", other.join(".trace/graph.json"))
        .args(["push", "--type", "code", "--summary", "to-target", "--detail", "d", "--by", "a"]).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(String::from_utf8_lossy(&graph_bytes(&other.join(".trace/graph.json"))).contains("to-target"));
}

#[test]
fn graph_json_is_written_in_a_stable_order() {
    let dir = fresh("order");
    for _ in 0..12 { assert!(push_within(&dir, 5).status.success()); }
    let text = std::fs::read_to_string(dir.join(".trace/graph.json")).unwrap();
    let at: Vec<usize> = (1..=12).map(|i| text.find(&format!("\"node_{i:03}\": {{")).expect("node missing")).collect();
    assert!(at.windows(2).all(|w| w[0] < w[1]), "nodes are not in id order, so each push rewrites the whole file");
}

#[test]
fn serve_refuses_to_listen_beyond_this_machine() {
    let dir = fresh("lan");
    let mut child = trace(&dir).args(["serve", "--host", "0.0.0.0", "--port", "0"])
        .stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let start = Instant::now();
    while child.try_wait().unwrap().is_none() {
        if start.elapsed() > Duration::from_secs(3) {
            child.kill().unwrap();
            panic!("trace serve started listening on 0.0.0.0");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let out = child.wait_with_output().unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("--allow-remote"), "{}", String::from_utf8_lossy(&out.stderr));
}

#[test]
fn an_oversized_graph_is_refused() {
    let dir = fresh("hugegraph");
    std::fs::OpenOptions::new().write(true).open(dir.join(".trace/graph.json")).unwrap()
        .set_len((256 << 20) + 1).unwrap(); // sparse: no disk used
    let out = push_within(&dir, 3);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("too large"), "{}", String::from_utf8_lossy(&out.stderr));
}
