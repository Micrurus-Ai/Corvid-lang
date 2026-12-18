//! Undo a reversible action's change from a built server, as `corvid serve`
//! undoes it: a signed-in person's call records the rows it wrote, the
//! entry offers undo, and `POST /__activity/<id>/undo` puts the rows back
//! or removes the row it added; a second undo is refused; a newer edit makes the undo a typed conflict
//! and is kept; someone else's entry is not found. Each server runs the
//! same requests on its own project, database and stores, and every
//! answer is compared.

mod serve_support;

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

const DESK: &str = r#"identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        editor: "desk.edit"

database desk:
    engine: sqlite
    location: "desk.sqlite"

table Ticket:
    key id: Int
    subject: String

traces: none

action open_ticket(id: Int, subject: String) -> String requires permission("desk.edit"):
    return match Ticket.insert(Ticket(id, subject)):
        Ok(kept) -> kept.subject
        Err(_) -> "taken"

action rename(id: Int, subject: String, revision: Int) -> String requires permission("desk.edit"):
    return match Ticket.save(Ticket(id, subject, revision)):
        Ok(saved) -> saved.subject + " r" + saved.revision.to_string()
        Err(_) -> "conflict"

agent main() -> String:
    return "desk"
"#;

struct Guard(Child);

impl Drop for Guard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn corvid(dir: &Path, args: &[&str]) {
    let out = Command::new(env!("CARGO_BIN_EXE_corvid")).args(args).current_dir(dir).env_remove("CORVID_RUNTIME_STATICLIB_OVERRIDE").output().unwrap();
    assert!(out.status.success(), "corvid {args:?}:\n{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
}

/// A project of `DESK`, migrated, with its session store under `state`.
fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), DESK).unwrap();
    corvid(dir.path(), &["migrate", "plan", "main.cor"]);
    corvid(dir.path(), &["migrate", "up", "--database", "desk.sqlite"]);
    std::fs::create_dir_all(dir.path().join("state")).unwrap();
    dir
}

const SECRETS: [(&str, &str); 3] = [
    ("CORVID_CSRF_SECRET", serve_support::CSRF_SECRET),
    ("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id"),
    ("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret"),
];

fn start_served(dir: &Path) -> (Guard, u16) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).current_dir(dir).env("CORVID_SERVE_DATA_DIR", dir.join("state")).envs(SECRETS).stderr(Stdio::inherit());
    let (child, port) = serve_support::serve_on_its_own_port(&mut command);
    (Guard(child), port)
}

fn server_binary(dir: &Path) -> PathBuf {
    dir.join("target").join("server").join(if cfg!(windows) { "main_server.exe" } else { "main_server" })
}

fn start_built(dir: &Path) -> (Guard, u16) {
    corvid(dir, &["build", "main.cor", "--target=server"]);
    let child = Command::new(server_binary(dir))
        .env("CORVID_PORT", "0")
        .env("CORVID_SERVE_DATA_DIR", dir.join("state"))
        .envs(SECRETS)
        .current_dir(dir)
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("start the built server");
    let mut child = Guard(child);
    let mut reader = BufReader::new(child.0.stdout.take().expect("server stdout"));
    let mut line = String::new();
    let start = Instant::now();
    while line.is_empty() && start.elapsed() < Duration::from_secs(20) {
        reader.read_line(&mut line).expect("read the listening line");
    }
    let addr = line.trim().strip_prefix("listening: http://").unwrap_or_else(|| panic!("unexpected server stdout line: {line:?}")).to_string();
    let port = addr.rsplit(':').next().and_then(|port| port.parse().ok()).expect("a port");
    (child, port)
}

/// An answer without what differs between two servers' runs of the same
/// requests: entry ids and times.
fn without_ids_and_times(mut value: Value) -> Value {
    match &mut value {
        Value::Object(fields) => {
            for name in ["id", "requested_ms", "at_ms"] {
                fields.remove(name);
            }
            for field in fields.values_mut() {
                *field = without_ids_and_times(field.take());
            }
        }
        Value::Array(items) => {
            for item in items.iter_mut() {
                *item = without_ids_and_times(item.take());
            }
        }
        _ => {}
    }
    value
}

/// The subject and revision of every ticket the database holds, by key.
fn tickets(dir: &Path) -> Vec<(i64, String, i64)> {
    let db = rusqlite::Connection::open(dir.join("desk.sqlite")).unwrap();
    let mut rows = db.prepare("SELECT id, subject, revision FROM Ticket ORDER BY id").unwrap();
    rows.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?))).unwrap().map(Result::unwrap).collect()
}

/// The requests both servers are sent, in order: each answer without ids
/// and times, and the tickets the database holds after each step.
fn a_morning_of_mistakes(dir: &Path, port: u16) -> Vec<(String, u16, Value, Vec<(i64, String, i64)>)> {
    let data = dir.join("state");
    let ana = serve_support::seed_actor(&data, "ana", "editor");
    let bob = serve_support::seed_actor(&data, "bob", "editor");
    let nobody: Vec<(String, String)> = Vec::new();
    let mut seen = Vec::new();
    let mut send = |step: &str, method: &str, path: &str, body: Value, headers: &[(String, String)]| -> Value {
        let body = if body.is_null() { String::new() } else { body.to_string() };
        let (status, _, answer) = serve_support::request(port, method, path, &body, headers).unwrap_or_else(|| panic!("{step}: no answer"));
        seen.push((step.to_string(), status, without_ids_and_times(answer.clone()), tickets(dir)));
        answer
    };
    let newest = |send: &mut dyn FnMut(&str, &str, &str, Value, &[(String, String)]) -> Value, step: &str| -> String {
        let feed = send(step, "GET", "/__activity", Value::Null, &ana);
        feed["activity"][0]["id"].as_str().unwrap_or_else(|| panic!("{step}: no entry in {feed}")).to_string()
    };

    send("open ticket 1", "POST", "/actions/open_ticket", json!({"id": 1, "subject": "Printer"}), &ana);
    let opened = newest(&mut send, "the feed after opening");
    send("rename ticket 1", "POST", "/actions/rename", json!({"id": 1, "subject": "Scanner", "revision": 1}), &ana);
    let renamed = newest(&mut send, "the feed after renaming");
    send("someone else's entry is not theirs to undo", "POST", &format!("/__activity/{renamed}/undo"), Value::Null, &bob);
    send("nobody signed in", "POST", &format!("/__activity/{renamed}/undo"), Value::Null, &nobody);
    send("reading the undo route is not undoing", "GET", &format!("/__activity/{renamed}/undo"), Value::Null, &ana);
    send("undo the rename", "POST", &format!("/__activity/{renamed}/undo"), Value::Null, &ana);
    send("undo it again", "POST", &format!("/__activity/{renamed}/undo"), Value::Null, &ana);
    send("undo the opening", "POST", &format!("/__activity/{opened}/undo"), Value::Null, &ana);

    send("open ticket 2", "POST", "/actions/open_ticket", json!({"id": 2, "subject": "Desk"}), &ana);
    let opened_two = newest(&mut send, "the feed after opening ticket 2");
    send("undo opening ticket 2", "POST", &format!("/__activity/{opened_two}/undo"), Value::Null, &ana);
    send("open ticket 2 again", "POST", "/actions/open_ticket", json!({"id": 2, "subject": "Desk"}), &ana);
    send("rename ticket 2", "POST", "/actions/rename", json!({"id": 2, "subject": "Chair", "revision": 1}), &ana);
    let first_rename = newest(&mut send, "the feed after the first rename");
    send("bob renames it after", "POST", "/actions/rename", json!({"id": 2, "subject": "Lamp", "revision": 2}), &bob);
    send("undo under a newer edit", "POST", &format!("/__activity/{first_rename}/undo"), Value::Null, &ana);
    send("the entry after the conflict", "GET", &format!("/__activity/{first_rename}"), Value::Null, &ana);
    seen
}

#[test]
fn a_built_server_undoes_a_change_as_corvid_serve_does() {
    let served_dir = project();
    let built_dir = project();
    let served = {
        let (_served, port) = start_served(served_dir.path());
        a_morning_of_mistakes(served_dir.path(), port)
    };
    let built = {
        let (_built, port) = start_built(built_dir.path());
        a_morning_of_mistakes(built_dir.path(), port)
    };

    let status = |step: &str| served.iter().find(|(name, ..)| name == step).map(|(_, status, ..)| *status).unwrap();
    let rows = |step: &str| served.iter().find(|(name, ..)| name == step).map(|(.., rows)| rows.clone()).unwrap();
    assert_eq!(status("undo the rename"), 200, "{served:#?}");
    assert_eq!(rows("undo the rename"), vec![(1, "Printer".to_string(), 3)], "the rename is undone, at a revision of its own");
    assert_eq!(status("undo it again"), 422, "{served:#?}");
    assert_eq!(status("someone else's entry is not theirs to undo"), 404, "{served:#?}");
    assert_eq!(status("nobody signed in"), 401, "{served:#?}");
    // Undoing the rename was itself a change to the row, so the opening's
    // undo finds the row moved on, and keeps it.
    assert_eq!(status("undo the opening"), 409, "{served:#?}");
    assert_eq!(rows("undo the opening"), vec![(1, "Printer".to_string(), 3)], "the row the undo restored is kept");
    assert_eq!(status("undo opening ticket 2"), 200, "{served:#?}");
    assert_eq!(rows("undo opening ticket 2"), vec![(1, "Printer".to_string(), 3)], "the opened ticket is gone");
    assert_eq!(status("undo under a newer edit"), 409, "{served:#?}");
    assert_eq!(rows("undo under a newer edit"), vec![(1, "Printer".to_string(), 3), (2, "Lamp".to_string(), 3)], "bob's newer edit is kept");

    assert_eq!(built.len(), served.len());
    for (served, built) in served.iter().zip(&built) {
        assert_eq!(built, served, "{}: corvid serve answered {:?}, the built server {:?}", served.0, served, built);
    }
}
