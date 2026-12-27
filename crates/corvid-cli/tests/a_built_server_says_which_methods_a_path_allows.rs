//! A request with a method its path does not declare is answered `405` by
//! both servers with the same `allow` header: each method the path
//! declares, in the order the program declares them, a `GET` followed by
//! the `HEAD` it also answers. That holds for a route, an action, the
//! sign-in routes, the activity feed and the approvals a reviewer decides.

mod serve_support;

use std::path::Path;
use std::process::{Child, Command};

const BOARD: &str = r#"identity users:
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

action ping(n: Int) -> Int requires authenticated:
    return n

@approval(role: "reviewer", risk: "board_change", data: "internal", expires_ms: 900000, max_cost_usd: $1.0, irreversible: false)
action wipe_column(column: Int) -> Int requires authenticated:
    return wipe(column)

server board:
    route GET "/both" -> json String requires anyone:
        return "read"
    route POST "/both" -> json String requires anyone:
        return "written"
    route POST "/written" -> json String requires anyone:
        return "written"
    route POST "/order" -> json String requires anyone:
        return "written"
    route GET "/order" -> json String requires anyone:
        return "read"
    route GET "/cards/{id: Int}" -> json Int requires anyone:
        return path.id
"#;

const SETTINGS: [(&str, &str); 4] = [
    ("CORVID_CSRF_SECRET", serve_support::CSRF_SECRET),
    ("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id"),
    ("CORVID_PUBLIC_URL", "http://127.0.0.1"),
    ("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret"),
];

/// Each request, and the `allow` both servers must send.
const ASKED: [(&str, &str, &str); 14] = [
    ("DELETE", "/both", "GET,HEAD,POST"),
    ("GET", "/written", "POST"),
    ("PUT", "/order", "POST,GET,HEAD"),
    ("DELETE", "/cards/3", "GET,HEAD"),
    ("PUT", "/actions/ping", "POST"),
    ("GET", "/actions/ping", "POST"),
    ("POST", "/auth/google/callback", "GET,HEAD"),
    ("GET", "/auth/logout", "POST"),
    ("POST", "/auth/session", "GET,HEAD"),
    ("DELETE", "/__activity", "GET,HEAD"),
    ("GET", "/__activity/entry/undo", "POST"),
    ("DELETE", "/__approvals", "GET,HEAD"),
    ("DELETE", "/__approvals/held", "GET,HEAD"),
    ("GET", "/__approvals/held/approve", "POST"),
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
    std::fs::write(dir.path().join("main.cor"), BOARD).unwrap();
    std::fs::create_dir_all(dir.path().join("state")).unwrap();
    dir
}

fn start(mut command: Command, dir: &Path) -> (Guard, u16) {
    command.env("CORVID_SERVE_DATA_DIR", dir.join("state")).envs(SETTINGS);
    let (child, port) = serve_support::serve_on_its_own_port(&mut command);
    (Guard(child), port)
}

/// The status, the `allow` header and the body of each request.
fn answers(port: u16) -> Vec<(String, u16, Option<String>, serde_json::Value)> {
    ASKED
        .iter()
        .map(|(method, path, _)| {
            let (status, headers, body) = serve_support::request(port, method, path, "", &[]).unwrap_or_else(|| panic!("{method} {path}: no answer"));
            let allow = headers.into_iter().find(|(name, _)| name == "allow").map(|(_, value)| value);
            (format!("{method} {path}"), status, allow, body)
        })
        .collect()
}

#[test]
fn a_built_server_says_which_methods_a_path_allows_as_corvid_serve_does() {
    let served_project = project();
    let built_project = project();
    let mut serve = Command::new(env!("CARGO_BIN_EXE_corvid"));
    serve.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).current_dir(served_project.path());
    let (_served, served_port) = start(serve, served_project.path());
    let (_built, built_port) = start(serve_support::built_server(built_project.path()), built_project.path());
    let served = answers(served_port);
    let built = answers(built_port);
    for ((asked, status, allow, _), (_, _, expected)) in served.iter().zip(ASKED) {
        assert_eq!((*status, allow.as_deref()), (405, Some(expected)), "corvid serve, {asked}");
    }
    assert_eq!(built, served, "the built server answers each 405 as corvid serve does");
}
