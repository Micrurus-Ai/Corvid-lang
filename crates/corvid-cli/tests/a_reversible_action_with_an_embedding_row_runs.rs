//! A reversible action that writes a row holding an embedding runs on
//! `corvid serve` and on a built server alike, and its activity entry says
//! plainly that undo cannot put that row back yet: the entry carries the
//! reason, and asking to undo it is refused with the same reason. Each
//! server runs the same requests on its own project and database, and
//! every answer is compared. The model is a tiny local one written by the
//! test, so no provider is called.
#![cfg(feature = "local-models")]

mod serve_support;

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

use corvid_models::testing::TinySentenceEncoder;
use serde_json::{json, Value};

const NOTES: &str = r#"import model "models/minilm" as minilm effects: local_inference

effect local_inference:
    cost: $0.001
    reversible: true

identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        editor: "notes.edit"

database notes:
    engine: sqlite
    location: "notes.sqlite"

table Passage:
    key id: String
    text: String
    meaning: Embedding<minilm>

traces: none

action remember(id: String, text: String) -> String requires permission("notes.edit"):
    return match Passage.insert(Passage(id, text, minilm.embed(text))):
        Ok(kept) -> kept.id + " r" + kept.revision.to_string()
        Err(_) -> "taken"

agent main() -> String:
    return "notes"
"#;

const CANNOT_RESTORE: &str = "Undo cannot put back a `Passage` row yet, because it holds an embedding.";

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

/// A project of `NOTES` beside its model folder, migrated, with its
/// session store under `state`.
fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    TinySentenceEncoder::default().write(&dir.path().join("models/minilm"));
    std::fs::write(dir.path().join("main.cor"), NOTES).unwrap();
    corvid(dir.path(), &["migrate", "plan", "main.cor"]);
    corvid(dir.path(), &["migrate", "up", "--database", "notes.sqlite"]);
    std::fs::create_dir_all(dir.path().join("state")).unwrap();
    dir
}

const SECRETS: [(&str, &str); 4] = [
    ("CORVID_CSRF_SECRET", serve_support::CSRF_SECRET),
    ("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id"),
    ("CORVID_PUBLIC_URL", "http://127.0.0.1"),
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
    let mut command = Command::new(server_binary(dir));
    command.env("CORVID_PORT", "0").env("CORVID_SERVE_DATA_DIR", dir.join("state")).envs(SECRETS).current_dir(dir).stderr(Stdio::inherit());
    let (child, port) = serve_support::serve_on_its_own_port(&mut command);
    (Guard(child), port)
}

/// An answer without what differs between two servers' runs of the same
/// requests: entry ids and times, and the cost, which `corvid serve`
/// counts from its own trace.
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

/// The id and text of every passage the database holds.
fn passages(dir: &Path) -> Vec<(String, String)> {
    let db = rusqlite::Connection::open(dir.join("notes.sqlite")).unwrap();
    let mut rows = db.prepare("SELECT id, text FROM Passage ORDER BY id").unwrap();
    rows.query_map([], |row| Ok((row.get(0)?, row.get(1)?))).unwrap().map(Result::unwrap).collect()
}

/// The requests both servers are sent, in order: each step's status, its
/// answer without ids and times, and the passages after it.
fn remember_then_undo(dir: &Path, port: u16) -> Vec<(String, u16, Value, Vec<(String, String)>)> {
    let ana = serve_support::seed_actor(&dir.join("state"), "ana", "editor");
    let mut seen = Vec::new();
    let mut send = |step: &str, method: &str, path: &str, body: Value| -> Value {
        let body = if body.is_null() { String::new() } else { body.to_string() };
        let (status, _, answer) = serve_support::request(port, method, path, &body, &ana).unwrap_or_else(|| panic!("{step}: no answer"));
        seen.push((step.to_string(), status, without_ids_and_times(answer.clone()), passages(dir)));
        answer
    };
    send("remember a passage", "POST", "/actions/remember", json!({"id": "river", "text": "the river runs north"}));
    let feed = send("the feed after remembering", "GET", "/__activity", Value::Null);
    let entry = feed["activity"][0]["id"].as_str().unwrap_or_else(|| panic!("no entry in {feed}")).to_string();
    send("undo the passage", "POST", &format!("/__activity/{entry}/undo"), Value::Null);
    seen
}

#[test]
fn a_reversible_action_writing_an_embedding_row_runs_alike_and_says_undo_cannot_restore_it() {
    let served_dir = project();
    let built_dir = project();
    let served = {
        let (_served, port) = start_served(served_dir.path());
        remember_then_undo(served_dir.path(), port)
    };
    let built = {
        let (_built, port) = start_built(built_dir.path());
        remember_then_undo(built_dir.path(), port)
    };

    let step = |name: &str| served.iter().find(|(step, ..)| step == name).cloned().unwrap();
    let (_, status, answer, rows) = step("remember a passage");
    assert_eq!((status, answer), (200, json!("river r1")), "the action runs on corvid serve: {served:#?}");
    assert_eq!(rows, vec![("river".to_string(), "the river runs north".to_string())]);
    let (_, _, feed, _) = step("the feed after remembering");
    assert_eq!(feed["activity"][0]["undo"], json!({"available": false, "detail": CANNOT_RESTORE}), "the entry says why: {feed}");
    let (_, status, answer, rows) = step("undo the passage");
    assert_eq!(status, 422, "{served:#?}");
    assert_eq!(answer["detail"], CANNOT_RESTORE, "the refusal says why: {answer}");
    assert_eq!(rows.len(), 1, "the passage is kept");

    assert_eq!(built.len(), served.len());
    for (served, built) in served.iter().zip(&built) {
        assert_eq!(built, served, "{}: corvid serve answered {:?}, the built server {:?}", served.0, served, built);
    }
}
