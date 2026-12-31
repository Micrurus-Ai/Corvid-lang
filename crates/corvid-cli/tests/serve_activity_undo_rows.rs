//! Undo works for any declared action, not one app's (agent activity AA-2):
//! an expense tracker written as a developer would write it. Undoing an
//! insert removes the row; undoing a delete brings the row back.

mod serve_support;

use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::process::{Child, Command};
use std::time::Duration;

const CSRF_SECRET: &str = "corvid-test-csrf-secret-0123456789";

const LEDGER: &str = r#"identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        editor: "expenses.edit"

database ledger:
    engine: sqlite
    location: "ledger.sqlite"

table Expense:
    key id: Int
    note: String
    amount_cents: Int

action add_expense(id: Int, note: String, amount_cents: Int) -> Result<Expense, Conflict<Expense>> requires permission("expenses.edit"):
    return Expense.insert(Expense(id, note, amount_cents))

action remove_expense(id: Int) -> Result<Expense, Conflict<Expense>> requires permission("expenses.edit"):
    return match Expense.get(id):
        Some(row) -> Expense.delete(row)
        None -> Err(Deleted)
"#;

struct Served {
    child: Child,
    port: u16,
}

impl Drop for Served {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn corvid(dir: &Path, args: &[&str]) {
    let output = Command::new(env!("CARGO_BIN_EXE_corvid")).args(args).current_dir(dir).output().unwrap();
    assert!(output.status.success(), "corvid {args:?}: {}", String::from_utf8_lossy(&output.stderr));
}

fn request(port: u16, method: &str, path: &str, body: &str, headers: &[(String, String)]) -> Option<(u16, Value)> {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(20))).ok()?;
    let mut head = format!(
        "{method} {path} HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n",
        body.len()
    );
    for (name, value) in headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    write!(stream, "{head}\r\n{body}").ok()?;
    let mut raw = String::new();
    stream.read_to_string(&mut raw).ok()?;
    let status = raw.lines().next()?.split_whitespace().nth(1)?.parse().ok()?;
    let reply = raw.split("\r\n\r\n").nth(1).unwrap_or("");
    Some((status, serde_json::from_str(reply).unwrap_or(Value::String(reply.to_string()))))
}

fn seed_editor(data: &Path, actor: &str) -> Vec<(String, String)> {
    use corvid_runtime::{mint_csrf_token, AuthActor, SessionAuthRuntime, SessionCreate};
    let auth = SessionAuthRuntime::open(data.join("auth.sqlite")).unwrap();
    auth.upsert_actor(AuthActor {
        id: actor.into(),
        tenant_id: "public".into(),
        display_name: actor.into(),
        actor_kind: "user".into(),
        auth_method: "oauth".into(),
        assurance_level: "aal1".into(),
        role_fingerprint: String::new(),
        permission_fingerprint: String::new(),
        created_ms: 0,
        updated_ms: 0,
    })
    .unwrap();
    auth.grant_actor_role(actor, "editor", 1).unwrap();
    let token = format!("token-{actor}");
    let binding = format!("csrf-{actor}");
    auth.create_session(SessionCreate {
        id: format!("session-{actor}"),
        actor_id: actor.into(),
        tenant_id: "public".into(),
        raw_token: token.clone(),
        issued_ms: 1,
        expires_ms: 9_000_000_000_000,
        csrf_binding_id: binding.clone(),
    })
    .unwrap();
    let csrf = mint_csrf_token(&binding, CSRF_SECRET.as_bytes()).unwrap();
    vec![
        ("Cookie".to_string(), format!("corvid_session={token}; corvid_csrf={csrf}")),
        ("X-CSRF-Token".to_string(), csrf),
    ]
}

fn notes(root: &Path) -> Vec<String> {
    let db = rusqlite::Connection::open(root.join("ledger.sqlite")).unwrap();
    let mut statement = db.prepare("SELECT note FROM Expense ORDER BY id").unwrap();
    statement.query_map([], |row| row.get(0)).unwrap().map(Result::unwrap).collect()
}

#[test]
fn undo_removes_an_inserted_row_and_restores_a_deleted_one() {
    for built in [false, true] {
        an_insert_and_a_delete_are_undone(LEDGER, built);
    }
}

/// The rows as an action answers them, under their JSON names, found by a
/// query over the named column.
const LISTED: &str = r#"
action taxis() -> List<Expense> requires permission("expenses.edit"):
    return Expense.where(e -> e.note == "Taxi").order_by(e -> e.note)
"#;

/// The names a record's fields have in JSON are not its columns' names. A
/// change was logged under the first and read back by the second, so a
/// delete could not be undone under `corvid serve`: `500 undo_failed`. A
/// built server could not write or read such a table at all.
#[test]
fn undo_restores_a_row_whose_fields_have_json_names() {
    let ledger = LEDGER.replace("\r\n", "\n");
    let named = ledger.replace("    note: String\n    amount", "    @json(key: \"text\")\n    note: String\n    amount");
    assert_ne!(ledger, named);
    let named = named + LISTED;
    for built in [false, true] {
        an_insert_and_a_delete_are_undone(&named, built);
    }
}

fn an_insert_and_a_delete_are_undone(program: &str, built: bool) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(root.join("src/main.cor"), program).unwrap();
    corvid(root, &["migrate", "plan", "src/main.cor"]);
    corvid(root, &["migrate", "up", "--database", "ledger.sqlite"]);
    let data = root.join("sessions");
    std::fs::create_dir_all(&data).unwrap();
    let ana = seed_editor(&data, "ana");

    let mut command = if built {
        serve_support::built_server_of(root, "src/main.cor")
    } else {
        let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
        command.args(["serve", "src/main.cor", "--listen", "127.0.0.1:0"]);
        command
    };
    let (child, port) = serve_support::serve_on_its_own_port(
        command
            .env("CORVID_SERVE_DATA_DIR", &data)
            .env("CORVID_CSRF_SECRET", CSRF_SECRET)
            .env("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id")
            .env("CORVID_PUBLIC_URL", "http://127.0.0.1")
            .env("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret")
            .current_dir(root),
    );
    let served = Served { child, port };
    let call = |method: &str, path: &str, body: Value| request(served.port, method, path, &body.to_string(), &ana).expect("the request completes");
    let latest = || call("GET", "/__activity", json!(null)).1["activity"][0].clone();

    // An insert, undone: the row is gone.
    let (status, added) = call("POST", "/actions/add_expense", json!({"id": 1, "note": "Lunch", "amount_cents": 1200}));
    assert_eq!(status, 200, "{added}");
    assert_eq!(notes(root), ["Lunch"]);
    let entry = latest();
    assert_eq!(entry["undo"], json!({"available": true}), "an insert into a table is reversible: {entry}");
    let (status, undone) = call("POST", &format!("/__activity/{}/undo", entry["id"].as_str().unwrap()), json!({}));
    assert_eq!(status, 200, "{undone}");
    assert!(notes(root).is_empty(), "undoing the insert removes the row");

    // A delete, undone: the row is back.
    call("POST", "/actions/add_expense", json!({"id": 2, "note": "Taxi", "amount_cents": 3400}));
    let (status, removed) = call("POST", "/actions/remove_expense", json!({"id": 2}));
    assert_eq!(status, 200, "{removed}");
    assert!(notes(root).is_empty());
    let entry = latest();
    assert_eq!(entry["action"], "remove_expense");
    let (status, undone) = call("POST", &format!("/__activity/{}/undo", entry["id"].as_str().unwrap()), json!({}));
    assert_eq!(status, 200, "{undone}");
    assert_eq!(notes(root), ["Taxi"], "undoing the delete brings the row back");
    if program.contains(LISTED) {
        let (status, listed) = call("POST", "/actions/taxis", json!({}));
        assert_eq!((status, &listed[0]["text"], listed[0].get("note")), (200, &json!("Taxi"), None), "built: {built}: {listed}");
    }
}
