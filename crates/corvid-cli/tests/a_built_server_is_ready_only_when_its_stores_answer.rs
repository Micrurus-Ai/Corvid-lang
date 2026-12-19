//! A built server answers `/readyz` as `corvid serve` does: an empty 200
//! while the stores a request needs answer, and 503 with
//! `{"error":"not_ready"}` once the approval queue or the sign-in store
//! does not. Each server runs on its own project and data directory, and
//! each store is made unreadable by writing over its file.

mod serve_support;

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const NOTES: &str = r#"identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        reader: "notes.read"

traces: none

server notes:
    route GET "/notes" -> json String requires anyone:
        return "kept"
"#;

const SETTINGS: [(&str, &str); 3] = [
    ("CORVID_CSRF_SECRET", serve_support::CSRF_SECRET),
    ("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id"),
    ("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret"),
];

struct Guard(Child);

impl Drop for Guard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), NOTES).unwrap();
    std::fs::create_dir_all(dir.path().join("state")).unwrap();
    dir
}

fn start_served(dir: &Path) -> (Guard, u16) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).current_dir(dir).env("CORVID_SERVE_DATA_DIR", dir.join("state")).envs(SETTINGS).stderr(Stdio::null());
    let (child, port) = serve_support::serve_on_its_own_port(&mut command);
    (Guard(child), port)
}

fn start_built(dir: &Path) -> (Guard, u16) {
    let out = Command::new(env!("CARGO_BIN_EXE_corvid")).args(["build", "main.cor", "--target=server"]).current_dir(dir).env_remove("CORVID_RUNTIME_STATICLIB_OVERRIDE").output().unwrap();
    assert!(out.status.success(), "build: {}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    let server: PathBuf = dir.join("target").join("server").join(if cfg!(windows) { "main_server.exe" } else { "main_server" });
    let child = Command::new(server)
        .env("CORVID_PORT", "0")
        .env("CORVID_SERVE_DATA_DIR", dir.join("state"))
        .envs(SETTINGS)
        .current_dir(dir)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("start the built server");
    let mut child = Guard(child);
    let mut reader = BufReader::new(child.0.stdout.take().expect("server stdout"));
    let mut line = String::new();
    let start = Instant::now();
    while line.is_empty() && start.elapsed() < Duration::from_secs(20) {
        reader.read_line(&mut line).expect("read the listening line");
    }
    let port = line.trim().rsplit(':').next().and_then(|port| port.parse().ok()).unwrap_or_else(|| panic!("unexpected server stdout line: {line:?}"));
    (child, port)
}

/// `/readyz`'s status, content type and body.
fn readiness(port: u16) -> (u16, Option<String>, serde_json::Value) {
    let (status, headers, body) = serve_support::request(port, "GET", "/readyz", "", &[]).expect("an answer");
    let content_type = headers.into_iter().find(|(name, _)| name == "content-type").map(|(_, value)| value);
    (status, content_type, body)
}

/// What one server answers: ready, then with its approval queue written
/// over, then with that restored and its sign-in store written over.
fn answers(dir: &Path, port: u16) -> Vec<(u16, Option<String>, serde_json::Value)> {
    let state = dir.join("state");
    let mut answers = vec![readiness(port)];
    for store in ["approvals.sqlite", "auth.sqlite"] {
        let file = state.join(store);
        let kept = std::fs::read(&file).unwrap_or_else(|error| panic!("{store}: {error}"));
        std::fs::write(&file, "this file is not a database; it was written over by the test").unwrap();
        answers.push(readiness(port));
        std::fs::write(&file, kept).unwrap();
    }
    answers.push(readiness(port));
    answers
}

#[test]
fn a_built_server_is_ready_only_when_its_stores_answer_as_corvid_serve_is() {
    let served_project = project();
    let built_project = project();
    let (_served, served_port) = start_served(served_project.path());
    let (_built, built_port) = start_built(built_project.path());
    // The built server opens its stores on the first check, as serve does
    // when it starts.
    assert_eq!(readiness(built_port).0, 200);
    let served = answers(served_project.path(), served_port);
    let built = answers(built_project.path(), built_port);
    let not_ready = (503, Some("application/json".to_string()), serde_json::json!({ "error": "not_ready" }));
    assert_eq!(served[0].0, 200, "corvid serve is ready: {served:?}");
    assert_eq!(served[1], not_ready, "corvid serve without its approval queue");
    assert_eq!(served[2], not_ready, "corvid serve without its sign-in store");
    assert_eq!(served[3].0, 200, "corvid serve is ready again: {served:?}");
    assert_eq!(built, served, "the built server answers /readyz as corvid serve does");
}

/// A program that holds requests for approval always signs people in (a
/// request held for approval must come from a signed-in caller), so a built
/// server for it never starts without the directory its approval queue is
/// kept in: it names `CORVID_SERVE_DATA_DIR` and stops, even with no route
/// of its own. Its handlers are separate processes, so a queue kept in
/// memory, as `corvid serve` keeps one without a data directory, would be
/// lost between requests.
#[test]
fn a_built_server_that_holds_approvals_does_not_start_without_its_data_directory() {
    const WIPES: &str = r#"identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        reviewer: "approvals.decide"

traces: none

agent wipe(column: Int) -> Int:
    approve Wipe(column)
    return column

@approval(role: "reviewer", risk: "board_change", data: "internal", expires_ms: 900000, max_cost_usd: $1.0, irreversible: false)
action wipe_column(column: Int) -> Int requires authenticated:
    return wipe(column)
"#;
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), WIPES).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_corvid")).args(["build", "main.cor", "--target=server"]).current_dir(dir.path()).env_remove("CORVID_RUNTIME_STATICLIB_OVERRIDE").output().unwrap();
    assert!(out.status.success(), "build: {}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    let server = dir.path().join("target").join("server").join(if cfg!(windows) { "main_server.exe" } else { "main_server" });
    let out = Command::new(server).env("CORVID_PORT", "0").env_remove("CORVID_SERVE_DATA_DIR").envs(SETTINGS).current_dir(dir.path()).stdin(Stdio::null()).output().expect("run the built server");
    assert!(!out.status.success(), "the server must not start");
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(said.contains("this server cannot start") && said.contains("`CORVID_SERVE_DATA_DIR` is not set"), "{said}");
}
