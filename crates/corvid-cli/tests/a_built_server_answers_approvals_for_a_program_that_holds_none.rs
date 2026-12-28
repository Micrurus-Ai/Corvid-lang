//! `corvid serve` answers the approvals endpoints for every program, one
//! that holds nothing for approval included: nobody signed in is refused, a
//! reviewer is shown that nothing waits, and an approval that does not
//! exist is not found. A built server answers each the same, with a data
//! directory and, for a program that signs no one in, without one.

mod serve_support;

use std::path::Path;
use std::process::{Child, Command};

use serde_json::Value;

/// Signs people in and has a reviewer's role, but holds nothing for
/// approval.
const NOTES: &str = r#"identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        reviewer: "approvals.decide"

traces: none

server notes:
    route GET "/notes" -> json String requires anyone:
        return "kept"
"#;

/// Signs no one in.
const OPEN: &str = r#"traces: none

server notes:
    route GET "/notes" -> json String:
        return "kept"
"#;

const SETTINGS: [(&str, &str); 4] = [
    ("CORVID_CSRF_SECRET", serve_support::CSRF_SECRET),
    ("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id"),
    ("CORVID_PUBLIC_URL", "http://127.0.0.1"),
    ("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret"),
];

struct Guard(Child);

impl Drop for Guard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn project(source: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), source).unwrap();
    dir
}

/// Start `command` in `dir`, keeping its stores in `dir/state` when
/// `keeps_data` holds and in memory when it does not.
fn start(mut command: Command, dir: &Path, keeps_data: bool) -> (Guard, u16) {
    command.env_remove("CORVID_SERVE_DATA_DIR").envs(SETTINGS);
    if keeps_data {
        command.env("CORVID_SERVE_DATA_DIR", dir.join("state"));
    }
    let (child, port) = serve_support::serve_on_its_own_port(&mut command);
    (Guard(child), port)
}

fn served(dir: &Path, keeps_data: bool) -> (Guard, u16) {
    let mut serve = Command::new(env!("CARGO_BIN_EXE_corvid"));
    serve.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).current_dir(dir);
    start(serve, dir, keeps_data)
}

fn built(dir: &Path, keeps_data: bool) -> (Guard, u16) {
    start(serve_support::built_server(dir), dir, keeps_data)
}

/// What each request is answered: its status, its media type and its body.
fn answers(port: u16, asked: &[(&str, &str, &str, Vec<(String, String)>)]) -> Vec<(String, u16, Option<String>, Value)> {
    asked
        .iter()
        .map(|(who, method, path, headers)| {
            let (status, answered, body) = serve_support::request(port, method, path, "", headers).unwrap_or_else(|| panic!("{who}: {method} {path}: no answer"));
            let media = answered.into_iter().find(|(name, _)| name == "content-type").map(|(_, value)| value);
            (format!("{who}: {method} {path}"), status, media, body)
        })
        .collect()
}

/// The four endpoints, asked about an approval that does not exist.
fn every_endpoint(who: &'static str, headers: &[(String, String)]) -> Vec<(&'static str, &'static str, &'static str, Vec<(String, String)>)> {
    [("GET", "/__approvals"), ("GET", "/__approvals/apr-none"), ("POST", "/__approvals/apr-none/approve"), ("POST", "/__approvals/apr-none/deny")]
        .into_iter()
        .map(|(method, path)| (who, method, path, headers.to_vec()))
        .collect()
}

/// Nobody, a reviewer and a person without the role, each signed in to
/// the server whose stores are in `dir/state`.
fn asked_of(dir: &Path) -> Vec<(&'static str, &'static str, &'static str, Vec<(String, String)>)> {
    let state = dir.join("state");
    let reviewer = serve_support::seed_actor(&state, "rhea", "reviewer");
    let reader = serve_support::seed_actor_with(&state, "omar", None);
    let mut asked = every_endpoint("nobody", &[]);
    asked.extend(every_endpoint("a reviewer", &reviewer));
    asked.push(("a reviewer's browser", "GET", "/__approvals", serve_support::with(&reviewer, ("Accept", "text/html"))));
    asked.extend(every_endpoint("a person without the role", &reader));
    asked
}

#[test]
fn a_built_server_answers_approvals_for_a_program_that_holds_none_as_corvid_serve_does() {
    let served_project = project(NOTES);
    let built_project = project(NOTES);
    let (_served, served_port) = served(served_project.path(), true);
    let (_built, built_port) = built(built_project.path(), true);
    let served = answers(served_port, &asked_of(served_project.path()));
    let built = answers(built_port, &asked_of(built_project.path()));
    let status = |asked: &str| served.iter().find(|(said, ..)| said == asked).map(|(_, status, ..)| *status);
    assert_eq!(status("nobody: GET /__approvals"), Some(401), "{served:#?}");
    assert_eq!(status("a reviewer: GET /__approvals"), Some(200), "{served:#?}");
    assert_eq!(status("a reviewer: GET /__approvals/apr-none"), Some(404), "{served:#?}");
    assert_eq!(status("a reviewer: POST /__approvals/apr-none/approve"), Some(404), "{served:#?}");
    assert_eq!(status("a person without the role: GET /__approvals"), Some(403), "{served:#?}");
    assert_eq!(built, served, "the built server answers the approvals endpoints as corvid serve does");
}

#[test]
fn a_built_server_answers_approvals_for_a_program_that_signs_no_one_in_as_corvid_serve_does() {
    for keeps_data in [true, false] {
        let served_project = project(OPEN);
        let built_project = project(OPEN);
        let (_served, served_port) = served(served_project.path(), keeps_data);
        let (_built, built_port) = built(built_project.path(), keeps_data);
        let asked = every_endpoint("nobody", &[]);
        let served = answers(served_port, &asked);
        let built = answers(built_port, &asked);
        assert!(served.iter().all(|(_, status, ..)| *status == 401), "data directory: {keeps_data}: {served:#?}");
        assert_eq!(built, served, "data directory: {keeps_data}: the built server answers as corvid serve does");
    }
}
