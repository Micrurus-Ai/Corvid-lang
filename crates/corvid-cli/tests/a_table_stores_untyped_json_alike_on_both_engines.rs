//! A table column of `JsonValue` is stored and read alike by the
//! interpreter and a built program: the same text lands in the database,
//! each reads the rows the other wrote, and a float keeps its decimal
//! point. `corvid serve` and a built server store a posted body in one and
//! answer it back alike. A built program refused such a table by name
//! before.

mod serve_support;

use std::path::Path;
use std::process::{Child, Command, Output, Stdio};

const STORE: &str = r#"import "std:json" use json_parse

database store:
    engine: sqlite
    location: "store.sqlite"

table Event in store:
    key id: Int numbered
    label: String
    payload: JsonValue
"#;

const PROGRAM: &str = r#"
agent stored(label: String, text: String) -> Int:
    return match json_parse(text):
        Ok(value) -> Event.add(label, value).id
        Err(e) -> 0

agent main() -> String:
    a = stored("float", "{\"x\": 1.0, \"y\": -0.5e3}")
    b = stored("text", "[\"caf\\u00e9\", \"\\ud83d\\ude00\", \"line\\nbreak\"]")
    c = stored("big", "[9007199254740993, true, null, {\"deep\": [[]]}]")
    d = stored("bare", "\"just text\"")
    out = ""
    for event in Event.all():
        out = out + event.id.to_string() + " " + event.label + " " + event.payload.to_json() + "\n"
    return out
"#;

const SERVER: &str = r#"
traces: none

server events:
    route POST "/events" body JsonValue -> json Int:
        return Event.add("posted", body).id

    route GET "/events/{id: Int}" -> json Option<JsonValue>:
        return match Event.get(path.id):
            Some(event) -> Some(event.payload)
            None -> None
"#;

fn corvid(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_corvid")).args(args).current_dir(dir).output().unwrap()
}

fn said(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

/// A directory holding `source` as `main.cor`, its table created.
fn migrated(source: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), source).unwrap();
    for step in [&["migrate", "plan", "main.cor"][..], &["migrate", "up", "--database", "store.sqlite"][..]] {
        let ran = corvid(dir.path(), step);
        assert!(ran.status.success(), "corvid {}: {}", step.join(" "), said(&ran));
    }
    dir
}

/// The rows of `Event`, as the database holds them.
fn stored_rows(dir: &Path) -> Vec<(i64, String, String)> {
    let db = rusqlite::Connection::open(dir.join("store.sqlite")).unwrap();
    let mut rows = db.prepare("SELECT id, label, payload FROM Event ORDER BY id").unwrap();
    rows.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?))).unwrap().map(Result::unwrap).collect()
}

#[test]
fn a_table_stores_untyped_json_alike_on_both_engines() {
    let dir = migrated(&format!("{STORE}{PROGRAM}"));
    let built = corvid(dir.path(), &["build", "main.cor"]);
    assert!(built.status.success(), "{}", said(&built));

    // The interpreter writes four rows and reads them; the built program
    // writes four more and reads all eight.
    let interpreted = corvid(dir.path(), &["run", "main.cor", "--target", "interp"]);
    assert!(interpreted.status.success(), "{}", said(&interpreted));
    let binary = dir.path().join("target").join("bin").join(if cfg!(windows) { "main.exe" } else { "main" });
    let native = Command::new(&binary).current_dir(dir.path()).output().unwrap();
    assert!(native.status.success(), "{}", said(&native));

    let first = String::from_utf8_lossy(&interpreted.stdout).to_string();
    let second = String::from_utf8_lossy(&native.stdout).to_string();
    let expected = r#"1 float {"x":1.0,"y":-500.0}
2 text ["café","😀","line\nbreak"]
3 big [9007199254740993,true,null,{"deep":[[]]}]
4 bare "just text"
"#;
    assert!(first.starts_with(expected), "the interpreter's rows:\n{first}");
    let renumbered: String = expected.lines().map(|line| {
        let (id, rest) = line.split_once(' ').unwrap();
        format!("{} {rest}\n", id.parse::<i64>().unwrap() + 4)
    }).collect();
    assert!(second.starts_with(&format!("{expected}{renumbered}")), "the built program reads the interpreter's rows, then its own:\n{second}");

    // The same text is in the database whichever engine wrote it.
    let rows = stored_rows(dir.path());
    assert_eq!(rows.len(), 8, "{rows:?}");
    for (by_interpreter, by_binary) in rows[..4].iter().zip(&rows[4..]) {
        assert_eq!((&by_interpreter.1, &by_interpreter.2), (&by_binary.1, &by_binary.2), "the interpreter's row, then the built program's");
    }

    // The interpreter reads the built program's rows as its own.
    let again = corvid(dir.path(), &["run", "main.cor", "--target", "interp"]);
    assert!(String::from_utf8_lossy(&again.stdout).starts_with(&format!("{expected}{renumbered}")), "{}", said(&again));
}

/// A server and its port; the server is stopped when this is dropped.
struct Running(Child, u16);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// What a server answers to a posted body stored and read back.
fn store_and_read(port: u16) -> Vec<(u16, serde_json::Value)> {
    let mut answers = Vec::new();
    for (method, path, body) in [
        ("POST", "/events", r#"{"order":[1,{"sku":"a\"b"}],"price":2.0,"gift":null}"#),
        ("POST", "/events", "7"),
        ("GET", "/events/1", ""),
        ("GET", "/events/2", ""),
        ("GET", "/events/3", ""),
        ("POST", "/events", "[1,"),
    ] {
        let (status, _, value) = serve_support::request(port, method, path, body, &[]).expect("the server answers");
        answers.push((status, value));
    }
    answers
}

#[test]
fn both_servers_store_a_posted_json_body_and_answer_it_back_alike() {
    // Each server has its own project and its own database, made by the
    // same migration.
    let served_dir = migrated(&format!("{STORE}{SERVER}"));
    let built_dir = migrated(&format!("{STORE}{SERVER}"));

    let mut serve = Command::new(env!("CARGO_BIN_EXE_corvid"));
    serve
        .args(["serve", "main.cor", "--listen", "127.0.0.1:0"])
        .current_dir(served_dir.path())
        .env("CORVID_CSRF_SECRET", serve_support::CSRF_SECRET)
        .stderr(Stdio::piped());
    let (child, port) = serve_support::serve_on_its_own_port(&mut serve);
    let served = Running(child, port);
    let mut built = serve_support::built_server(built_dir.path());
    let (child, port) = serve_support::serve_on_its_own_port(&mut built);
    let built = Running(child, port);

    let from_serve = store_and_read(served.1);
    let from_built = store_and_read(built.1);
    assert_eq!(&from_serve[..5], &[
        (200, serde_json::json!(1)),
        (200, serde_json::json!(2)),
        (200, serde_json::json!({"order": [1, {"sku": "a\"b"}], "price": 2.0, "gift": null})),
        (200, serde_json::json!(7)),
        (200, serde_json::Value::Null),
    ], "corvid serve's answers: {from_serve:?}");
    assert_eq!(from_serve[5].0, 400, "a body that is not JSON: {from_serve:?}");
    assert_eq!(from_built, from_serve, "the built server's answers, then corvid serve's");
    assert_eq!(stored_rows(built_dir.path()), stored_rows(served_dir.path()), "the built server's rows, then corvid serve's");
}
