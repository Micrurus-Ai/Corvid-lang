//! Undoing a delete on a table that numbers its rows (`key id: Int
//! numbered`), on SQLite and on PostgreSQL, from `corvid serve` and from a
//! built server.
//!
//! Undo puts a deleted row back with the number it had. Nothing else writes
//! a number of its own into a numbered table (`insert` is refused there),
//! so this is the one write that could be refused (PostgreSQL's identity
//! column is made `BY DEFAULT` so that it is not) or could leave the
//! table's count behind, so that a later `add` is given the restored row's
//! number again. Each server deletes a middle row and the newest row,
//! undoes both, and adds a row: the restored rows come back with their own
//! numbers and values, and the new row is given a number no row has had.
//! Undoing that add removes it, and the next row is given the number after
//! it. Both servers are sent the same requests on databases of their own,
//! and every answer and every stored row is compared.
//!
//! The PostgreSQL half runs when `CORVID_TEST_POSTGRES_URL` and
//! `CORVID_TEST_POSTGRES_SCRATCH_URL` are set, as in the CI job that runs the
//! table tests on PostgreSQL.

mod serve_support;

use std::path::Path;
use std::process::{Child, Command, Stdio};

use serde_json::{json, Value};

/// The board, on the database `settings` declares.
fn board(settings: &str) -> String {
    format!(
        r#"identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        editor: "board.edit"

database board:
{settings}

table Card:
    key id: Int numbered
    title: String
    column: String

traces: none

action add_card(title: String) -> Int requires permission("board.edit"):
    card = Card.add(title, "To do")
    return card.id

action remove_card(id: Int) -> Result<Card, Conflict<Card>> requires permission("board.edit"):
    return match Card.get(id):
        Some(card) -> Card.delete(card)
        None -> Err(Deleted)

agent main() -> String:
    return "board"
"#
    )
}

/// Where one server's rows are stored.
enum Store {
    Sqlite,
    /// A schema of its own in the PostgreSQL test database, named by this
    /// URL, which every process the test starts is handed.
    Postgres { url: String, schema: String },
}

impl Store {
    fn settings(&self) -> &'static str {
        match self {
            Store::Sqlite => "    engine: sqlite\n    location: \"board.sqlite\"",
            Store::Postgres { .. } => "    engine: postgres\n    location: env(\"CORVID_TEST_UNDO_BOARD_URL\")\n    tls: disabled\n    connections: 2",
        }
    }

    fn apply(&self, command: &mut Command) {
        if let Store::Postgres { url, .. } = self {
            command.env("CORVID_TEST_UNDO_BOARD_URL", url);
        }
    }

    /// Every stored card: its number, title and column, by number.
    fn cards(&self, dir: &Path) -> Vec<(i64, String, String)> {
        match self {
            Store::Sqlite => {
                let db = rusqlite::Connection::open(dir.join("board.sqlite")).unwrap();
                let mut rows = db.prepare("SELECT id, title, \"column\" FROM Card ORDER BY id").unwrap();
                rows.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?))).unwrap().map(Result::unwrap).collect()
            }
            Store::Postgres { url, schema } => {
                let mut db = postgres::Client::connect(url, postgres::NoTls).unwrap();
                db.query(&format!("SELECT id, title, \"column\" FROM {schema}.\"Card\" ORDER BY id"), &[])
                    .unwrap()
                    .iter()
                    .map(|row| (row.get(0), row.get(1), row.get(2)))
                    .collect()
            }
        }
    }
}

struct Guard(Child);

impl Drop for Guard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

const SECRETS: [(&str, &str); 4] = [
    ("CORVID_CSRF_SECRET", serve_support::CSRF_SECRET),
    ("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id"),
    ("CORVID_PUBLIC_URL", "http://127.0.0.1"),
    ("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret"),
];

fn corvid(dir: &Path, store: &Store, args: &[&str]) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command.args(args).current_dir(dir).env_remove("CORVID_RUNTIME_STATICLIB_OVERRIDE");
    store.apply(&mut command);
    let out = command.output().unwrap();
    assert!(out.status.success(), "corvid {args:?}:\n{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
}

/// A project of the board on `store`, migrated, with its session store
/// under `state`.
fn project(store: &Store) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), board(store.settings())).unwrap();
    match store {
        Store::Sqlite => {
            corvid(dir.path(), store, &["migrate", "plan", "main.cor"]);
            corvid(dir.path(), store, &["migrate", "up", "--database", "board.sqlite"]);
        }
        Store::Postgres { .. } => {
            corvid(dir.path(), store, &["migrate", "plan", "main.cor", "--scratch", "CORVID_TEST_POSTGRES_SCRATCH_URL"]);
            corvid(dir.path(), store, &["migrate", "up", "--program", "main.cor"]);
        }
    }
    std::fs::create_dir_all(dir.path().join("state")).unwrap();
    dir
}

fn start_served(dir: &Path, store: &Store) -> (Guard, u16) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).current_dir(dir).env("CORVID_SERVE_DATA_DIR", dir.join("state")).envs(SECRETS).stderr(Stdio::inherit());
    store.apply(&mut command);
    let (child, port) = serve_support::serve_on_its_own_port(&mut command);
    (Guard(child), port)
}

fn start_built(dir: &Path, store: &Store) -> (Guard, u16) {
    let mut command = serve_support::built_server(dir);
    command.env("CORVID_SERVE_DATA_DIR", dir.join("state")).envs(SECRETS).stderr(Stdio::inherit());
    store.apply(&mut command);
    let (child, port) = serve_support::serve_on_its_own_port(&mut command);
    (Guard(child), port)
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

type Step = (String, u16, Value, Vec<(i64, String, String)>);

/// The requests each server is sent, in order: each step's status, its
/// answer without ids and times, and the cards stored after it.
fn a_morning_at_the_board(dir: &Path, store: &Store, port: u16) -> Vec<Step> {
    let ana = serve_support::seed_actor(&dir.join("state"), "ana", "editor");
    let mut seen: Vec<Step> = Vec::new();
    let mut send = |step: &str, method: &str, path: &str, body: Value| -> Value {
        let body = if body.is_null() { String::new() } else { body.to_string() };
        let (status, _, answer) = serve_support::request(port, method, path, &body, &ana).unwrap_or_else(|| panic!("{step}: no answer"));
        seen.push((step.to_string(), status, without_ids_and_times(answer.clone()), store.cards(dir)));
        answer
    };
    let undo_newest =|send: &mut dyn FnMut(&str, &str, &str, Value) -> Value, step: &str| {
        let feed = send(&format!("the feed before: {step}"), "GET", "/__activity", Value::Null);
        let entry = feed["activity"][0]["id"].as_str().unwrap_or_else(|| panic!("{step}: no entry in {feed}")).to_string();
        send(step, "POST", &format!("/__activity/{entry}/undo"), Value::Null);
    };

    for title in ["Design", "Write", "Ship"] {
        send(&format!("add {title}"), "POST", "/actions/add_card", json!({"title": title}));
    }
    send("remove card 2", "POST", "/actions/remove_card", json!({"id": 2}));
    undo_newest(&mut send, "undo removing card 2");
    send("remove card 3, the newest", "POST", "/actions/remove_card", json!({"id": 3}));
    undo_newest(&mut send, "undo removing card 3");
    send("add Test", "POST", "/actions/add_card", json!({"title": "Test"}));
    undo_newest(&mut send, "undo adding Test");
    send("add Review", "POST", "/actions/add_card", json!({"title": "Review"}));
    seen
}

fn cards(list: &[(i64, &str)]) -> Vec<(i64, String, String)> {
    list.iter().map(|(id, title)| (*id, title.to_string(), "To do".to_string())).collect()
}

/// Run the morning on `corvid serve` and on a built server, each on its own
/// store from `store_for`, check what `corvid serve` did, and check the
/// built server did the same.
fn both_servers_undo_alike(label: &str, store_for: impl Fn(&str) -> Store) {
    let served_store = store_for("served");
    let built_store = store_for("built");
    let served_dir = project(&served_store);
    let built_dir = project(&built_store);
    let served = {
        let (_served, port) = start_served(served_dir.path(), &served_store);
        a_morning_at_the_board(served_dir.path(), &served_store, port)
    };
    let built = {
        let (_built, port) = start_built(built_dir.path(), &built_store);
        a_morning_at_the_board(built_dir.path(), &built_store, port)
    };

    let step = |name: &str| served.iter().find(|(step, ..)| step == name).unwrap_or_else(|| panic!("no step {name}"));
    let answered = |name: &str| (step(name).1, step(name).2.clone());
    let stored = |name: &str| step(name).3.clone();
    assert_eq!(answered("add Ship"), (200, json!(3)), "{label}: {served:#?}");
    assert_eq!(stored("remove card 2"), cards(&[(1, "Design"), (3, "Ship")]), "{label}");

    assert_eq!(step("undo removing card 2").1, 200, "{label}: {served:#?}");
    assert_eq!(stored("undo removing card 2"), cards(&[(1, "Design"), (2, "Write"), (3, "Ship")]), "{label}: the middle card is back with its own number");
    assert_eq!(step("undo removing card 3").1, 200, "{label}: {served:#?}");
    assert_eq!(stored("undo removing card 3"), cards(&[(1, "Design"), (2, "Write"), (3, "Ship")]), "{label}: the newest card is back with its own number");

    // Neither restored number is given again.
    assert_eq!(answered("add Test"), (200, json!(4)), "{label}: {served:#?}");
    assert_eq!(step("undo adding Test").1, 200, "{label}: {served:#?}");
    assert_eq!(stored("undo adding Test"), cards(&[(1, "Design"), (2, "Write"), (3, "Ship")]), "{label}: undoing an add removes the row");
    // Nor is the number of the row whose add was undone.
    assert_eq!(answered("add Review"), (200, json!(5)), "{label}: {served:#?}");
    assert_eq!(stored("add Review"), cards(&[(1, "Design"), (2, "Write"), (3, "Ship"), (5, "Review")]), "{label}");

    assert_eq!(built.len(), served.len(), "{label}");
    for (served, built) in served.iter().zip(&built) {
        assert_eq!(built, served, "{label}, {}: corvid serve answered {served:?}, the built server {built:?}", served.0);
    }
}

#[test]
fn undoing_a_delete_on_a_numbered_sqlite_table_keeps_its_number() {
    both_servers_undo_alike("SQLite", |_| Store::Sqlite);
}

#[test]
fn undoing_a_delete_on_a_numbered_postgres_table_keeps_its_number() {
    let (Ok(base), Ok(_)) = (std::env::var("CORVID_TEST_POSTGRES_URL"), std::env::var("CORVID_TEST_POSTGRES_SCRATCH_URL")) else {
        eprintln!("skipping: set CORVID_TEST_POSTGRES_URL and CORVID_TEST_POSTGRES_SCRATCH_URL to undo a delete on a numbered PostgreSQL table");
        return;
    };
    let mut admin = postgres::Client::connect(&base, postgres::NoTls).expect("connect to the test database");
    let schemas: Vec<String> = ["served", "built"].iter().map(|server| format!("corvid_undo_numbered_{server}_{}", std::process::id())).collect();
    for schema in &schemas {
        admin.batch_execute(&format!("DROP SCHEMA IF EXISTS {schema} CASCADE; CREATE SCHEMA {schema}")).unwrap();
    }
    let separator = if base.contains('?') { '&' } else { '?' };
    both_servers_undo_alike("PostgreSQL", |server| {
        let schema = format!("corvid_undo_numbered_{server}_{}", std::process::id());
        Store::Postgres { url: format!("{base}{separator}options=-csearch_path%3D{schema}"), schema }
    });
    for schema in &schemas {
        admin.batch_execute(&format!("DROP SCHEMA {schema} CASCADE")).unwrap();
    }
}
