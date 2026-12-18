//! `trace skill list | info | install | remove` against a fake registry.
//!
//! A registry is a base URL with `index.json` (each skill's files pinned by sha256 and
//! size) and the files under `skills/<name>/`. Installing is a Pro feature; browsing is
//! not. Installed skills live in `.trace/skills/<name>/`, and the project's CLAUDE.md
//! imports each one's CLAUDE.md inside a block `trace skill` manages.

use std::collections::HashMap;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::{Arc, Mutex};

use sha2::{Digest, Sha256};

const POSTGRES_MD: &str = "# Postgres\n\nUse migrations for every schema change.\nCREATE POLICY needs a review.\n";
const POSTGRES_CHECKLIST: &str = "- [ ] index on foreign keys\n";
const DOCKER_MD: &str = "# Docker\n\nPin base images by digest.\n";

fn sha(b: &[u8]) -> String { Sha256::digest(b).iter().map(|x| format!("{x:02x}")).collect() }

/// path -> body served by the fake registry. Tests change it between calls.
type Files = Arc<Mutex<HashMap<String, Vec<u8>>>>;

struct Registry { url: String, files: Files }

/// (name, version, description, [(file, body)]).
type Skill<'a> = (&'a str, &'a str, &'a str, &'a [(&'a str, &'a str)]);

impl Registry {
    fn start() -> Registry {
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let url = format!("http://{}", server.server_addr().to_ip().unwrap());
        let files: Files = Default::default();
        let served = files.clone();
        std::thread::spawn(move || {
            for req in server.incoming_requests() {
                let body = served.lock().unwrap().get(req.url()).cloned();
                let _ = match body {
                    Some(b) => req.respond(tiny_http::Response::from_data(b)),
                    None => req.respond(tiny_http::Response::from_string("Not Found").with_status_code(404)),
                };
            }
        });
        let r = Registry { url, files };
        r.publish(&[("postgres", "1.0.0", "Postgres conventions", &[("CLAUDE.md", POSTGRES_MD), ("checklist.md", POSTGRES_CHECKLIST)]),
                    ("docker", "1.2.0", "Docker conventions", &[("CLAUDE.md", DOCKER_MD)])]);
        r
    }

    /// Serves these skills with an index that pins every file.
    fn publish(&self, skills: &[Skill]) {
        let mut files = self.files.lock().unwrap();
        files.clear();
        let mut index = vec![];
        for (name, version, description, fs) in skills {
            let mut entries = vec![];
            for (path, body) in *fs {
                files.insert(format!("/skills/{name}/{path}"), body.as_bytes().to_vec());
                entries.push(serde_json::json!({ "path": path, "sha256": sha(body.as_bytes()), "size": body.len() }));
            }
            index.push(serde_json::json!({ "name": name, "version": version, "description": description, "files": entries }));
        }
        files.insert("/index.json".into(), serde_json::json!({ "version": 1, "skills": index }).to_string().into_bytes());
    }

    fn set(&self, path: &str, body: &[u8]) { self.files.lock().unwrap().insert(path.into(), body.to_vec()); }

    fn index(&self) -> serde_json::Value {
        serde_json::from_slice(&self.files.lock().unwrap()["/index.json"]).unwrap()
    }
    fn set_index(&self, v: &serde_json::Value) { self.set("/index.json", v.to_string().as_bytes()); }
}

/// A project with a graph, a home folder with `plan`, and a CLAUDE.md of the user's own.
struct Project { dir: PathBuf, home: PathBuf, registry: String }

impl Project {
    fn new(tag: &str, plan: &str, registry: &Registry) -> Project {
        let dir = std::env::temp_dir().join(format!("trace-skill-{tag}-{}", std::process::id()));
        let home = dir.with_extension("home");
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::create_dir_all(home.join(".trace")).unwrap();
        std::fs::write(home.join(".trace/config.json"), format!(r#"{{"plan":"{plan}"}}"#)).unwrap();
        let p = Project { dir, home, registry: registry.url.clone() };
        assert!(p.trace(&["init", "--project", tag]).status.success());
        std::fs::write(p.dir.join("CLAUDE.md"), "# My project\n\nKeep this line.\n").unwrap();
        p
    }

    fn cmd(&self) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_trace"));
        c.current_dir(&self.dir).env("HOME", &self.home).env("TRACE_SKILLS_REGISTRY", &self.registry)
            .env_remove("TRACE_GRAPH").env_remove("TRACE_CLAUDE_ID");
        c
    }
    fn trace(&self, args: &[&str]) -> Output { self.cmd().args(args).output().unwrap() }

    fn claude_md(&self) -> String { std::fs::read_to_string(self.dir.join("CLAUDE.md")).unwrap_or_default() }
    fn skill(&self, name: &str) -> PathBuf { self.dir.join(".trace/skills").join(name) }
}

fn ok(out: &Output) -> String {
    assert!(out.status.success(), "failed: {}\n{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).into_owned()
}
fn err(out: &Output) -> String {
    assert!(!out.status.success(), "should have failed: {}", String::from_utf8_lossy(&out.stdout));
    String::from_utf8_lossy(&out.stderr).into_owned()
}

const IMPORT: &str = "@.trace/skills/postgres/CLAUDE.md";

#[test]
fn free_can_browse_but_not_install() {
    let reg = Registry::start();
    let p = Project::new("free", "free", &reg);

    let list = ok(&p.trace(&["skill", "list"]));
    assert!(list.contains("postgres") && list.contains("1.0.0") && list.contains("Postgres conventions"), "{list}");
    assert!(list.contains("docker"));

    let info = ok(&p.trace(&["skill", "info", "postgres"]));
    assert!(info.contains("Use migrations for every schema change."), "info shows the instructions: {info}");
    assert!(info.contains("checklist.md"));

    let e = err(&p.trace(&["skill", "install", "postgres"]));
    assert!(e.contains("Pro"), "{e}");
    assert!(!p.skill("postgres").exists());
    assert_eq!(p.claude_md(), "# My project\n\nKeep this line.\n");
}

#[test]
fn pro_installs_files_and_one_import_line() {
    let reg = Registry::start();
    let p = Project::new("install", "pro", &reg);

    let out = ok(&p.trace(&["skill", "install", "postgres"]));
    assert!(out.contains("postgres 1.0.0"), "{out}");
    assert_eq!(std::fs::read_to_string(p.skill("postgres").join("CLAUDE.md")).unwrap(), POSTGRES_MD);
    assert_eq!(std::fs::read_to_string(p.skill("postgres").join("checklist.md")).unwrap(), POSTGRES_CHECKLIST);
    let meta: serde_json::Value = serde_json::from_slice(&std::fs::read(p.skill("postgres").join("skill.json")).unwrap()).unwrap();
    assert_eq!(meta["version"], "1.0.0");

    let md = p.claude_md();
    assert!(md.starts_with("# My project\n\nKeep this line.\n"), "the user's lines are untouched: {md}");
    assert_eq!(md.matches(IMPORT).count(), 1, "{md}");

    // Again: still one line, and listed as installed.
    ok(&p.trace(&["skill", "install", "postgres"]));
    assert_eq!(p.claude_md().matches(IMPORT).count(), 1);
    let list = ok(&p.trace(&["skill", "list"]));
    assert!(list.lines().any(|l| l.contains("postgres") && l.contains("installed")), "{list}");

    // A second skill joins the same block.
    ok(&p.trace(&["skill", "install", "docker"]));
    let md = p.claude_md();
    assert_eq!(md.matches("<!-- trace skills").count(), 1, "one managed block: {md}");
    assert!(md.contains("@.trace/skills/docker/CLAUDE.md"));
}

#[test]
fn install_prints_the_instructions_when_asked() {
    let reg = Registry::start();
    let p = Project::new("print", "enterprise", &reg);
    let out = ok(&p.trace(&["skill", "install", "postgres", "--print"]));
    assert!(out.contains(POSTGRES_MD.trim()), "{out}");
}

#[test]
fn no_claude_md_gets_one_with_the_import() {
    let reg = Registry::start();
    let p = Project::new("nomd", "pro", &reg);
    std::fs::remove_file(p.dir.join("CLAUDE.md")).unwrap();
    ok(&p.trace(&["skill", "install", "postgres"]));
    assert!(p.claude_md().contains(IMPORT));
}

#[test]
fn a_file_that_does_not_match_its_hash_installs_nothing() {
    let reg = Registry::start();
    let p = Project::new("hash", "pro", &reg);
    reg.set("/skills/postgres/checklist.md", b"- [ ] index on foreign KEYS\n"); // same size, other bytes

    let e = err(&p.trace(&["skill", "install", "postgres"]));
    assert!(e.contains("checklist.md") && e.to_lowercase().contains("match"), "{e}");
    assert!(!p.skill("postgres").exists(), "not even the file that matched");
    assert!(!p.claude_md().contains(IMPORT));
    let leftovers: Vec<_> = std::fs::read_dir(p.dir.join(".trace/skills")).map(|d| d.flatten().collect()).unwrap_or_default();
    assert!(leftovers.is_empty(), "no staging folder left: {leftovers:?}");
}

#[test]
fn unsafe_paths_and_names_in_the_index_are_refused() {
    let reg = Registry::start();
    let p = Project::new("paths", "pro", &reg);
    let good = reg.index();

    for bad in ["../escape.md", "/etc/passwd.md", "sub\\x.md", ".hidden.md", "run.sh", "a/../../b.md"] {
        let mut idx = good.clone();
        idx["skills"][0]["files"][1]["path"] = bad.into();
        reg.set_index(&idx);
        let e = err(&p.trace(&["skill", "install", "postgres"]));
        assert!(e.contains("file name"), "{bad}: {e}");
        assert!(!p.skill("postgres").exists());
    }
    assert!(!p.dir.with_file_name("escape.md").exists());

    let mut idx = good.clone();
    idx["skills"][0]["name"] = "../postgres".into();
    reg.set_index(&idx);
    let e = err(&p.trace(&["skill", "install", "../postgres"]));
    assert!(e.contains("skill name"), "{e}");

    // A skill without CLAUDE.md has nothing to import.
    let mut idx = good.clone();
    idx["skills"][1]["files"][0]["path"] = "README.md".into();
    reg.set_index(&idx);
    let e = err(&p.trace(&["skill", "install", "docker"]));
    assert!(e.contains("CLAUDE.md"), "{e}");
}

#[test]
fn a_file_larger_than_the_index_says_is_refused() {
    let reg = Registry::start();
    let p = Project::new("size", "pro", &reg);
    let mut idx = reg.index();
    idx["skills"][0]["files"][0]["size"] = 4.into();
    reg.set_index(&idx);
    let e = err(&p.trace(&["skill", "install", "postgres"]));
    assert!(e.contains("CLAUDE.md"), "{e}");
    assert!(!p.skill("postgres").exists());
}

#[cfg(unix)]
#[test]
fn a_linked_skills_folder_is_not_written_through() {
    let reg = Registry::start();
    let p = Project::new("lnk", "pro", &reg);
    let outside = p.dir.with_extension("outside");
    let _ = std::fs::remove_dir_all(&outside);
    std::fs::create_dir_all(&outside).unwrap();
    std::os::unix::fs::symlink(&outside, p.dir.join(".trace/skills")).unwrap();

    let e = err(&p.trace(&["skill", "install", "postgres"]));
    assert!(e.contains("is a link"), "{e}");
    assert_eq!(std::fs::read_dir(&outside).unwrap().count(), 0, "nothing written outside");
}

#[cfg(unix)]
#[test]
fn a_linked_claude_md_is_left_alone() {
    let reg = Registry::start();
    let p = Project::new("mdlink", "pro", &reg);
    let target = p.dir.with_extension("target.md");
    std::fs::write(&target, "someone else's file\n").unwrap();
    std::fs::remove_file(p.dir.join("CLAUDE.md")).unwrap();
    std::os::unix::fs::symlink(&target, p.dir.join("CLAUDE.md")).unwrap();

    let out = p.trace(&["skill", "install", "postgres"]);
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(text.contains(IMPORT), "tells the user the line to add: {text}");
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "someone else's file\n");
}

#[test]
fn remove_takes_out_the_files_and_the_line() {
    let reg = Registry::start();
    let p = Project::new("remove", "pro", &reg);
    ok(&p.trace(&["skill", "install", "postgres"]));
    ok(&p.trace(&["skill", "install", "docker"]));

    ok(&p.trace(&["skill", "remove", "postgres"]));
    assert!(!p.skill("postgres").exists());
    assert!(p.skill("docker").exists());
    let md = p.claude_md();
    assert!(!md.contains(IMPORT) && md.contains("@.trace/skills/docker/CLAUDE.md"), "{md}");

    ok(&p.trace(&["skill", "remove", "docker"]));
    assert_eq!(p.claude_md(), "# My project\n\nKeep this line.\n", "the block goes when it is empty");

    let e = err(&p.trace(&["skill", "remove", "docker"]));
    assert!(e.contains("isn't installed"), "{e}");
}

#[test]
fn remove_works_on_free_after_a_downgrade() {
    let reg = Registry::start();
    let p = Project::new("downgrade", "pro", &reg);
    ok(&p.trace(&["skill", "install", "postgres"]));
    std::fs::write(p.home.join(".trace/config.json"), r#"{"plan":"free"}"#).unwrap();
    ok(&p.trace(&["skill", "remove", "postgres"]));
    assert!(!p.skill("postgres").exists());
}

#[test]
fn registry_problems_read_plainly() {
    let reg = Registry::start();
    let mut p = Project::new("unreachable", "pro", &reg);

    p.registry = "http://127.0.0.1:9".into(); // nothing listens on the discard port
    let e = err(&p.trace(&["skill", "list"]));
    assert!(e.contains("isn't reachable"), "{e}");

    reg.set("/index.json", b"<html>not json</html>");
    p.registry = reg.url.clone();
    let e = err(&p.trace(&["skill", "list"]));
    assert!(e.contains("index"), "{e}");

    p.registry = format!("{}/missing", reg.url);
    let e = err(&p.trace(&["skill", "list"]));
    assert!(e.contains("isn't reachable") && e.contains("404"), "{e}");

    p.registry = "http://example.com/skills".into();
    let e = err(&p.trace(&["skill", "list"]));
    assert!(e.contains("https"), "plain http only for this computer: {e}");

    let e = err(&p.trace(&["skill", "install", "nope"]));
    assert!(e.contains("https"), "{e}");
}

#[test]
fn unknown_skill_is_named() {
    let reg = Registry::start();
    let p = Project::new("unknown", "pro", &reg);
    let e = err(&p.trace(&["skill", "install", "kubernetes"]));
    assert!(e.contains("kubernetes") && e.contains("postgres"), "names what exists: {e}");
}

#[test]
fn list_json_for_the_app() {
    let reg = Registry::start();
    let p = Project::new("json", "pro", &reg);
    ok(&p.trace(&["skill", "install", "docker"]));
    let v: serde_json::Value = serde_json::from_str(&ok(&p.trace(&["skill", "list", "--json"]))).unwrap();
    assert_eq!(v["can_install"], true);
    assert_eq!(v["installed"][0]["name"], "docker");
    assert_eq!(v["installed"][0]["version"], "1.2.0");
    let names: Vec<_> = v["available"].as_array().unwrap().iter().map(|s| s["name"].as_str().unwrap().to_string()).collect();
    assert_eq!(names, ["docker", "postgres"], "sorted by name");
    assert!(v["error"].is_null());

    // Offline: installed skills still list, with the reason.
    let mut off = Command::new(env!("CARGO_BIN_EXE_trace"));
    off.current_dir(&p.dir).env("HOME", &p.home).env("TRACE_SKILLS_REGISTRY", "http://127.0.0.1:9").env_remove("TRACE_GRAPH");
    let out = off.args(["skill", "list", "--json"]).output().unwrap();
    let v: serde_json::Value = serde_json::from_str(&ok(&out)).unwrap();
    assert_eq!(v["installed"][0]["name"], "docker");
    assert!(v["available"].is_null());
    assert!(v["error"].as_str().unwrap().contains("isn't reachable"));
}

#[test]
fn no_project_no_install() {
    let reg = Registry::start();
    let p = Project::new("noproj", "pro", &reg);
    let empty = p.dir.with_extension("empty");
    let _ = std::fs::remove_dir_all(&empty);
    std::fs::create_dir_all(&empty).unwrap();
    let out = p.cmd().current_dir(&empty).args(["skill", "install", "postgres"]).output().unwrap();
    let e = err(&out);
    assert!(e.contains("trace init"), "{e}");
    assert!(!empty.join(".trace").exists());
}

#[cfg(unix)]
#[test]
fn remove_does_not_follow_a_linked_trace_folder() {
    let reg = Registry::start();
    let p = Project::new("tracelnk", "pro", &reg);
    ok(&p.trace(&["skill", "install", "postgres"]));
    // Move .trace elsewhere and leave a link to it, as a cloned repository could.
    let outside = p.dir.with_extension("outside-trace");
    let _ = std::fs::remove_dir_all(&outside);
    std::fs::rename(p.dir.join(".trace"), &outside).unwrap();
    std::os::unix::fs::symlink(&outside, p.dir.join(".trace")).unwrap();

    let e = err(&p.trace(&["skill", "remove", "postgres"]));
    assert!(e.contains("is a link"), "{e}");
    assert!(outside.join("skills/postgres/CLAUDE.md").exists(), "nothing deleted through the link");
}

#[test]
fn a_windows_line_ending_claude_md_keeps_its_line_endings() {
    let reg = Registry::start();
    let p = Project::new("crlf", "pro", &reg);
    std::fs::write(p.dir.join("CLAUDE.md"), "# Mine\r\n\r\nKeep.\r\n").unwrap();
    ok(&p.trace(&["skill", "install", "postgres"]));
    let md = p.claude_md();
    assert!(md.starts_with("# Mine\r\n\r\nKeep.\r\n"), "{md:?}");
    assert!(!md.replace("\r\n", "").contains('\n'), "every line ends in CRLF: {md:?}");
    ok(&p.trace(&["skill", "remove", "postgres"]));
    assert_eq!(p.claude_md(), "# Mine\r\n\r\nKeep.\r\n");
}
