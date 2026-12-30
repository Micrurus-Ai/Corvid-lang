//! Text a request brings with a NUL character in it is refused under its
//! field, on a built server as under `corvid serve`, however it arrives
//! (docs/proposals/text-with-a-nul-character-is-refused.md). PostgreSQL
//! cannot store the character, so there the request was answered `500`; on
//! SQLite it was stored and written into the page.
//!
//! A row stored with one before the refusal is still read.

mod serve_support;

use serde_json::{json, Value};
use std::process::{Child, Command};

const PROGRAM: &str = r#"traces: none

database desk:
    engine: sqlite
    location: "desk.sqlite"

table Job:
    key id: Int numbered
    problem: String

type NewJob:
    problem: String
    parts: List<String>
    notes: Map<String, String>

type Asked:
    problem: String

action log_job(job: Asked) -> Int requires anyone:
    return Job.add(job.problem).id

server desk_api:
    route POST "/jobs" body NewJob -> json Int:
        return Job.add(body.problem).id

    route GET "/jobs" query Asked -> json Int:
        return Job.add(query.problem).id

    route GET "/jobs/{problem}" -> json Int:
        return Job.add(path.problem).id

    route POST "/untyped" body Json -> json Int:
        return Job.add("untyped").id

    route GET "/stored" -> json List<String>:
        return Job.all().map(job -> job.problem)
"#;

const SENTENCE: &str = "Write text without a NUL character (the character with the number 0).";
const JSON: &str = "application/json";
const FORM: &str = "application/x-www-form-urlencoded";

struct Running(Child, u16, #[allow(dead_code)] tempfile::TempDir);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn corvid(dir: &std::path::Path, args: &[&str]) {
    let out = Command::new(env!("CARGO_BIN_EXE_corvid")).args(args).current_dir(dir).output().unwrap();
    assert!(out.status.success(), "corvid {args:?}: {}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
}

/// The program on one of the two servers, its table holding one row that
/// was stored with a NUL character in it.
fn start(built: bool) -> Running {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), PROGRAM).unwrap();
    corvid(dir.path(), &["migrate", "plan", "main.cor"]);
    corvid(dir.path(), &["migrate", "up", "--database", "desk.sqlite"]);
    let database = rusqlite::Connection::open(dir.path().join("desk.sqlite")).unwrap();
    database.execute("INSERT INTO \"Job\" (problem) VALUES (?1)", ["old\0row"]).unwrap();
    drop(database);
    let mut command = if built {
        serve_support::built_server(dir.path())
    } else {
        let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
        command.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).current_dir(dir.path());
        command
    };
    command.env("CORVID_SERVE_STATE", "memory");
    let (child, port) = serve_support::serve_on_its_own_port(&mut command);
    Running(child, port, dir)
}

fn ask(server: &Running, method: &str, path: &str, content_type: &str, body: &str) -> (u16, Value) {
    let (status, _, answer) = serve_support::request_as(server.1, method, path, content_type, body, &[]).unwrap_or_else(|| panic!("{method} {path} was not answered"));
    (status, answer)
}

#[test]
fn text_with_a_nul_character_is_refused_however_it_arrives() {
    let servers = [start(false), start(true)];
    let nul = "ab\0cd";
    let new_job = |problem: &str, part: &str, note: &str| json!({ "problem": problem, "parts": [part], "notes": { note: "x" } }).to_string();
    // Each way text arrives, and the place its refusal names, where the
    // answer lists one.
    let refused = [
        ("POST", "/jobs", JSON, new_job(nul, "a", "b"), Some(json!(["problem"]))),
        ("POST", "/jobs", JSON, new_job("a", nul, "b"), Some(json!(["parts", 0]))),
        ("POST", "/jobs", JSON, new_job("a", "b", nul), Some(json!(["notes", nul]))),
        ("POST", "/actions/log_job", JSON, json!({ "problem": nul }).to_string(), Some(json!(["problem"]))),
        ("POST", "/actions/log_job", FORM, "problem=ab%00cd".to_string(), None),
        ("GET", "/jobs?problem=ab%00cd", FORM, String::new(), None),
        ("GET", "/jobs/ab%00cd", FORM, String::new(), None),
        ("POST", "/untyped", JSON, json!({ "deep": [{ "in": nul }] }).to_string(), None),
        ("POST", "/untyped", JSON, json!({ nul: 1 }).to_string(), None),
    ];
    for (method, path, content_type, body, place) in &refused {
        let [from_serve, from_built] = servers.each_ref().map(|server| ask(server, method, path, content_type, body));
        assert_eq!(from_serve, from_built, "{method} {path} {body}");
        assert_eq!(from_serve.0, 400, "{method} {path} {body}: {}", from_serve.1);
        assert!(from_serve.1.to_string().contains(SENTENCE), "{method} {path} {body}: {}", from_serve.1);
        if let Some(place) = place {
            assert_eq!(from_serve.1["refused"][0]["path"], *place, "{method} {path} {body}: {}", from_serve.1);
        }
    }
    for server in &servers {
        // None of them ran, and the row stored before is still read.
        assert_eq!(ask(server, "GET", "/stored", JSON, ""), (200, json!(["old\0row"])));
        // Other text is taken as before, another control character too.
        assert_eq!(ask(server, "POST", "/actions/log_job", JSON, &json!({ "problem": "a\u{1}b" }).to_string()).0, 200);
        assert_eq!(ask(server, "POST", "/untyped", JSON, &json!({ "deep": ["plain"] }).to_string()).0, 200);
    }
}
