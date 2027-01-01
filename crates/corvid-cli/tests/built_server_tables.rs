//! A built server's tables: a route reads and writes rows as under
//! `corvid serve`, a route whose table fails is answered as there, and the
//! server refuses to start while a table the
//! program declares is not in its database, in `corvid serve`'s words with
//! its own name. Each test runs the real `corvid` and the server it builds.

mod serve_support;

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const DESK: &str = r#"database desk:
    engine: sqlite
    location: "desk.sqlite"

table Ticket:
    key id: Int numbered
    subject: String

table Note:
    key id: String
    text: String

type NewTicket:
    subject: String

traces: none

server desk_api:
    route POST "/tickets" body NewTicket -> json String:
        kept = Ticket.add(body.subject)
        return "ticket " + kept.id.to_string() + ": " + kept.subject

    route GET "/tickets/{id: Int}" -> json String:
        return match Ticket.get(path.id):
            Some(ticket) -> ticket.subject
            None -> "no ticket " + path.id.to_string()
"#;

struct Guard(Child);

impl Drop for Guard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn corvid(dir: &Path, args: &[&str]) -> (bool, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_corvid"))
        .args(args)
        .current_dir(dir)
        .env_remove("CORVID_RUNTIME_STATICLIB_OVERRIDE")
        .output()
        .unwrap();
    (out.status.success(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

fn project(source: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), source).unwrap();
    dir
}

fn migrate(dir: &Path) {
    let (planned, said) = corvid(dir, &["migrate", "plan", "main.cor"]);
    assert!(planned, "{said}");
    let (applied, said) = corvid(dir, &["migrate", "up", "--database", "desk.sqlite"]);
    assert!(applied, "{said}");
}

fn build(dir: &Path) {
    let (built, said) = corvid(dir, &["build", "main.cor", "--target=server"]);
    assert!(built, "server build failed:\n{said}");
}

fn server_binary(dir: &Path) -> PathBuf {
    dir.join("target").join("server").join(if cfg!(windows) { "main_server.exe" } else { "main_server" })
}

/// Start the built server, and return it with the address it listens on.
fn start_built(dir: &Path) -> (Guard, String) {
    let mut command = Command::new(server_binary(dir));
    command.env("CORVID_PORT", "0")
        .env("CORVID_CSRF_SECRET", serve_support::CSRF_SECRET)
        .current_dir(dir)
        .stderr(Stdio::inherit());
    let (child, port) = serve_support::serve_on_its_own_port(&mut command);
    (Guard(child), format!("127.0.0.1:{port}"))
}

/// Start the built server where it must refuse, and return what it said.
fn refused_built_start(dir: &Path) -> String {
    let mut command = Command::new(server_binary(dir));
    command.env("CORVID_PORT", "0");
    refused_start(command, dir)
}

/// `corvid serve` on `dir` where it must refuse, and what it said.
fn refused_served_start(dir: &Path) -> String {
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]);
    refused_start(command, dir)
}

/// Run `command` in `dir`, which must stop with a failure within 20
/// seconds, and return what it said.
fn refused_start(mut command: Command, dir: &Path) -> String {
    let mut child = command
        .env("CORVID_CSRF_SECRET", serve_support::CSRF_SECRET)
        .current_dir(dir)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("start the built server");
    let waited = Instant::now();
    let stopped = loop {
        if child.try_wait().unwrap().is_some() {
            break true;
        }
        if waited.elapsed() > Duration::from_secs(20) {
            let _ = child.kill();
            break false;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let out = child.wait_with_output().unwrap();
    let said = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(stopped, "the server started, and was still running after 20 seconds: {said}");
    assert!(!out.status.success(), "{said}");
    said
}

/// `corvid serve` on `dir`, and its address.
fn start_served(dir: &Path) -> (Guard, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command
        .args(["serve", "main.cor", "--listen", "127.0.0.1:0"])
        .current_dir(dir)
        .env("CORVID_CSRF_SECRET", serve_support::CSRF_SECRET)
        .stderr(Stdio::piped());
    let (child, port) = serve_support::serve_on_its_own_port(&mut command);
    (Guard(child), format!("127.0.0.1:{port}"))
}

/// A request's status and JSON body.
fn send(addr: &str, method: &str, path: &str, body: &str) -> (u16, serde_json::Value) {
    let port: u16 = addr.rsplit(':').next().and_then(|port| port.parse().ok()).expect("an address with a port");
    let headers = [("content-type".to_string(), "application/json".to_string())];
    let (status, _, value) = serve_support::request(port, method, path, body, &headers).expect("the server answers");
    (status, value)
}

/// The requests both servers are sent, in order, and what each answers.
fn a_morning_at_the_desk(addr: &str) -> Vec<(u16, serde_json::Value)> {
    vec![
        send(addr, "GET", "/tickets/1", ""),
        send(addr, "POST", "/tickets", r#"{"subject":"Printer jams"}"#),
        send(addr, "POST", "/tickets", r#"{"subject":"Badge reader"}"#),
        send(addr, "GET", "/tickets/2", ""),
        send(addr, "GET", "/tickets/1", ""),
    ]
}

/// A refusal without the program `corvid serve` names in its commands. A
/// built server has no source to name, and says the rest in the same words.
fn without_the_program(said: &str) -> String {
    said.replace(" --program main.cor`", "`").replace(" main.cor`", "`")
}

#[test]
fn a_built_server_reads_and_writes_rows_as_corvid_serve_does() {
    // Each server has its own project and its own database, made by the
    // same migration, so neither sees the other's rows.
    let served_dir = project(DESK);
    migrate(served_dir.path());
    let built_dir = project(DESK);
    migrate(built_dir.path());
    build(built_dir.path());

    let (_served, served_addr) = start_served(served_dir.path());
    let (_built, built_addr) = start_built(built_dir.path());
    let served = a_morning_at_the_desk(&served_addr);
    let built = a_morning_at_the_desk(&built_addr);
    assert_eq!(
        served,
        vec![
            (200, serde_json::json!("no ticket 1")),
            (200, serde_json::json!("ticket 1: Printer jams")),
            (200, serde_json::json!("ticket 2: Badge reader")),
            (200, serde_json::json!("Badge reader")),
            (200, serde_json::json!("Printer jams")),
        ],
        "corvid serve's answers"
    );
    assert_eq!(built, served, "the built server answers as corvid serve does");
}

/// A durable job's writes leave a record in their table's own database
/// (`corvid_runtime::tables::JOB_RECORD_TABLE`), a table Corvid keeps and
/// no program declares. A database that holds it, with a record in it, is
/// one both servers start on and answer from as before, and planning a
/// migration against the source writes nothing for it.
#[test]
fn a_job_s_record_table_in_the_database_is_corvid_s_own() {
    let with_records = |dir: &Path| {
        let connection = rusqlite::Connection::open(dir.join("desk.sqlite")).unwrap();
        connection.execute_batch(&corvid_runtime::tables::create_job_record_table_sql()).unwrap();
        connection
            .execute(
                &format!("INSERT INTO \"{}\" (\"job\", \"label\", \"outcome\") VALUES ('job-1', '0/table:Ticket.add', '{{}}')", corvid_runtime::tables::JOB_RECORD_TABLE),
                [],
            )
            .unwrap();
    };
    let served_dir = project(DESK);
    migrate(served_dir.path());
    with_records(served_dir.path());
    let built_dir = project(DESK);
    migrate(built_dir.path());
    with_records(built_dir.path());
    build(built_dir.path());

    let (_served, served_addr) = start_served(served_dir.path());
    let (_built, built_addr) = start_built(built_dir.path());
    let served = a_morning_at_the_desk(&served_addr);
    assert_eq!(served[1], (200, serde_json::json!("ticket 1: Printer jams")), "corvid serve answers as before: {served:?}");
    assert_eq!(a_morning_at_the_desk(&built_addr), served, "the built server answers as corvid serve does");

    // A new plan has nothing to write: the record table is not the source's.
    let migrations = |dir: &Path| std::fs::read_dir(dir.join("migrations")).map(|entries| entries.count()).unwrap_or(0);
    let before = migrations(built_dir.path());
    let (planned, said) = corvid(built_dir.path(), &["migrate", "plan", "main.cor"]);
    assert!(planned, "{said}");
    assert_eq!(migrations(built_dir.path()), before, "no migration is planned for Corvid's own table: {said}");
}

/// The three refusals `corvid serve` starts with (`serve_missing_tables.rs`),
/// from a built server, with its own name: no migration applied; a table
/// declared after the database was migrated; a column added in the source
/// and not migrated. After each migration it names, it starts and answers.
#[test]
fn a_built_server_refuses_to_start_until_its_tables_are_migrated() {
    let dir = project(DESK);
    build(dir.path());
    let said = refused_built_start(dir.path());
    assert!(said.contains("`main_server` did not start: 2 tables do not exist in their databases yet"), "{said}");
    assert!(said.contains("table `Ticket` of database `desk`") && said.contains("table `Note` of database `desk`"), "{said}");
    assert!(said.contains("run `corvid migrate plan`, review the migration it writes, then `corvid migrate up`"), "{said}");
    assert!(!said.contains("listening:"), "{said}");

    migrate(dir.path());
    {
        let (_built, addr) = start_built(dir.path());
        assert_eq!(send(&addr, "GET", "/tickets/1", ""), (200, serde_json::json!("no ticket 1")));
    }

    // The program gains a table after its database was migrated: that
    // table is named alone.
    std::fs::write(dir.path().join("main.cor"), format!("{DESK}\ntable Reply:\n    key id: String\n    text: String\n")).unwrap();
    build(dir.path());
    let said = refused_built_start(dir.path());
    assert!(said.contains("`main_server` did not start: table `Reply` of database `desk` does not exist yet; run `corvid migrate plan`"), "{said}");
    assert!(!said.contains("`Ticket`") && !said.contains("`Note`"), "{said}");
    migrate(dir.path());

    // A column added in the source and not migrated is named with its table.
    let grown = std::fs::read_to_string(dir.path().join("main.cor"))
        .unwrap()
        .replacen("    subject: String\n", "    subject: String\n    note: Option<String>\n", 1)
        .replace("Ticket.add(body.subject)", "Ticket.add(body.subject, None)");
    std::fs::write(dir.path().join("main.cor"), grown).unwrap();
    build(dir.path());
    let said = refused_built_start(dir.path());
    assert!(
        said.contains("`main_server` did not start: table `Ticket` of database `desk` has no column `note` yet; run `corvid migrate plan`, review the migration it writes, then `corvid migrate up`"),
        "{said}"
    );
    migrate(dir.path());
    let (_built, addr) = start_built(dir.path());
    assert_eq!(send(&addr, "GET", "/tickets/1", ""), (200, serde_json::json!("no ticket 1")));
}

/// A table that goes away while both servers run: a route that reads it
/// fails, and each server answers that request as `corvid serve` does,
/// then answers the next.
#[test]
fn a_route_whose_table_fails_is_answered_as_corvid_serve_answers_it() {
    let served_dir = project(DESK);
    migrate(served_dir.path());
    let built_dir = project(DESK);
    migrate(built_dir.path());
    build(built_dir.path());

    let (_served, served_addr) = start_served(served_dir.path());
    let (_built, built_addr) = start_built(built_dir.path());
    let mut answers = Vec::new();
    for (dir, addr) in [(served_dir.path(), &served_addr), (built_dir.path(), &built_addr)] {
        rusqlite::Connection::open(dir.join("desk.sqlite")).unwrap().execute("DROP TABLE \"Ticket\"", []).unwrap();
        answers.push(vec![send(addr, "GET", "/tickets/1", ""), send(addr, "POST", "/tickets", r#"{"subject":"Printer jams"}"#)]);
    }
    let (served, built) = (&answers[0], &answers[1]);
    // The public failure text: the database's words stay in the log.
    let failed = (500, serde_json::json!({"error": "handler_failed", "detail": "the request handler failed; the server log has the details"}));
    assert_eq!(served, &vec![failed.clone(), failed], "corvid serve's answers");
    assert_eq!(built, served, "the built server answers as corvid serve does");
}

/// Every table is in the database as far as its columns go, but the
/// source made a column optional and no migration holds the change. The
/// tables-are-there check passes, so this is the migrations' check: both
/// servers refuse with the same sentence, each with its own name, and both
/// start once the migration is planned and applied. The built server reads
/// the migrations at start, so the migration written after its build
/// counts, without building again.
#[test]
fn both_servers_refuse_a_change_no_migration_holds_in_the_same_words() {
    let dir = project(DESK);
    migrate(dir.path());
    let changed = DESK.replace("    text: String\n", "    text: Option<String>\n");
    assert_ne!(changed, DESK);
    std::fs::write(dir.path().join("main.cor"), &changed).unwrap();
    build(dir.path());

    let served = refused_served_start(dir.path());
    let built = refused_built_start(dir.path());
    let sentence = |said: &str, program: &str| -> String {
        let prefix = format!("`{program}` did not start: ");
        let at = said.find(&prefix).unwrap_or_else(|| panic!("`{program}` did not refuse with its name: {said}"));
        without_the_program(said[at + prefix.len()..].lines().next().unwrap())
    };
    let served_sentence = sentence(&served, "corvid serve");
    assert!(served_sentence.starts_with("the program declares changes no migration holds yet: database `desk`: table `Note`"), "{served}");
    assert!(served_sentence.contains("run `corvid migrate plan`"), "{served}");
    assert_eq!(sentence(&built, "main_server"), served_sentence, "the built server says what corvid serve says:\n{built}");
    assert!(!built.contains("listening"), "{built}");

    migrate(dir.path());
    {
        let (_served, addr) = start_served(dir.path());
        assert_eq!(send(&addr, "GET", "/tickets/1", ""), (200, serde_json::json!("no ticket 1")));
    }
    let (_built, addr) = start_built(dir.path());
    assert_eq!(send(&addr, "GET", "/tickets/1", ""), (200, serde_json::json!("no ticket 1")));
}

/// A database changed by hand after its migrations ran: the table and its
/// columns are there, and the migration files still hold every
/// declaration, so the first two questions pass. The stored table is not
/// as declared, and both servers refuse with the same sentence, each with
/// its own name. Put back as the migration made it, both start.
#[test]
fn both_servers_refuse_a_database_changed_by_hand_in_the_same_words() {
    let dir = project(DESK);
    migrate(dir.path());
    build(dir.path());
    let database = || rusqlite::Connection::open(dir.path().join("desk.sqlite")).unwrap();
    let made = database()
        .query_row("SELECT sql FROM sqlite_master WHERE type = 'table' AND name = 'Note'", [], |row| row.get::<_, String>(0))
        .unwrap();
    database()
        .execute_batch("DROP TABLE \"Note\"; CREATE TABLE \"Note\" (\"id\" TEXT PRIMARY KEY NOT NULL, \"text\" INTEGER NOT NULL, \"revision\" INTEGER NOT NULL);")
        .unwrap();

    let served = refused_served_start(dir.path());
    let built = refused_built_start(dir.path());
    let sentence = |said: &str, program: &str| -> String {
        let prefix = format!("`{program}` did not start: ");
        let at = said.find(&prefix).unwrap_or_else(|| panic!("`{program}` did not refuse with its name: {said}"));
        without_the_program(said[at + prefix.len()..].lines().next().unwrap())
    };
    let served_sentence = sentence(&served, "corvid serve");
    assert!(served_sentence.starts_with("database `desk` is not stored as declared: "), "{served}");
    assert!(
        served_sentence.contains("table `Note`: column `text` is stored as `Int`; the program declares `String`"),
        "says what is stored against what is declared: {served}"
    );
    assert!(served_sentence.ends_with("the database was changed outside its migrations: put it back as they made it, or, if the change should stay, declare it and run `corvid migrate plan`"), "{served}");
    assert_eq!(sentence(&built, "main_server"), served_sentence, "the built server says what corvid serve says:\n{built}");

    database().execute_batch(&format!("DROP TABLE \"Note\"; {made};")).unwrap();
    {
        let (_served, addr) = start_served(dir.path());
        assert_eq!(send(&addr, "GET", "/tickets/1", ""), (200, serde_json::json!("no ticket 1")));
    }
    let (_built, addr) = start_built(dir.path());
    assert_eq!(send(&addr, "GET", "/tickets/1", ""), (200, serde_json::json!("no ticket 1")));
}

/// A desk on PostgreSQL, which keeps notes by name.
const POSTGRES_DESK: &str = r#"database desk:
    engine: postgres
    location: env("CORVID_TEST_DESK_URL")
    tls: disabled
    connections: 2

table Note:
    key id: String
    text: String

traces: none

server desk_api:
    route GET "/notes/{id}" -> json String:
        return match Note.get(path.id):
            Some(note) -> note.text
            None -> "no note " + path.id
"#;

/// The same refusal on PostgreSQL, when `CORVID_TEST_POSTGRES_URL` and
/// `CORVID_TEST_POSTGRES_SCRATCH_URL` are set: the desk's tables are
/// planned on the scratch database and applied to a schema of their own,
/// a column is changed by hand, and both servers refuse in the same words,
/// read from the live catalog; put back, both start.
#[test]
fn both_servers_refuse_a_postgres_database_changed_by_hand_in_the_same_words() {
    let (Ok(base), Ok(_)) = (std::env::var("CORVID_TEST_POSTGRES_URL"), std::env::var("CORVID_TEST_POSTGRES_SCRATCH_URL")) else {
        eprintln!("skipping: set CORVID_TEST_POSTGRES_URL and CORVID_TEST_POSTGRES_SCRATCH_URL to run the start check on PostgreSQL");
        return;
    };
    let schema = format!("corvid_built_desk_{}", std::process::id());
    let mut admin = postgres::Client::connect(&base, postgres::NoTls).expect("connect to the test database");
    admin.batch_execute(&format!("DROP SCHEMA IF EXISTS {schema} CASCADE; CREATE SCHEMA {schema}")).unwrap();
    let separator = if base.contains('?') { '&' } else { '?' };
    // Every process this test starts inherits the desk's location; the
    // other tests here name none.
    std::env::set_var("CORVID_TEST_DESK_URL", format!("{base}{separator}options=-csearch_path%3D{schema}"));
    let dir = project(POSTGRES_DESK);
    let (planned, said) = corvid(dir.path(), &["migrate", "plan", "main.cor", "--scratch", "CORVID_TEST_POSTGRES_SCRATCH_URL"]);
    assert!(planned, "{said}");
    let (applied, said) = corvid(dir.path(), &["migrate", "up", "--program", "main.cor"]);
    assert!(applied, "{said}");
    build(dir.path());
    admin.batch_execute(&format!("ALTER TABLE {schema}.\"Note\" ALTER COLUMN \"text\" DROP NOT NULL")).unwrap();

    let served = refused_served_start(dir.path());
    let built = refused_built_start(dir.path());
    let sentence = |said: &str, program: &str| -> String {
        let prefix = format!("`{program}` did not start: ");
        let at = said.find(&prefix).unwrap_or_else(|| panic!("`{program}` did not refuse with its name: {said}"));
        without_the_program(said[at + prefix.len()..].lines().next().unwrap())
    };
    let served_sentence = sentence(&served, "corvid serve");
    assert!(served_sentence.starts_with("database `desk` is not stored as declared: "), "{served}");
    assert!(
        served_sentence.contains("table `Note`: column `text` is stored as an optional `String`; the program declares `String`"),
        "says what is stored against what is declared: {served}"
    );
    assert_eq!(sentence(&built, "main_server"), served_sentence, "the built server says what corvid serve says:\n{built}");

    admin.batch_execute(&format!("ALTER TABLE {schema}.\"Note\" ALTER COLUMN \"text\" SET NOT NULL")).unwrap();
    {
        let (_served, addr) = start_served(dir.path());
        assert_eq!(send(&addr, "GET", "/notes/a", ""), (200, serde_json::json!("no note a")));
    }
    {
        let (_built, addr) = start_built(dir.path());
        assert_eq!(send(&addr, "GET", "/notes/a", ""), (200, serde_json::json!("no note a")));
    }

    // The database is as its migrations made it, and the program changed:
    // a query was added that needs an index. The refusal once said that
    // the database had been changed, and named the compiler's own handler.
    std::fs::write(
        dir.path().join("main.cor"),
        format!("{POSTGRES_DESK}
    route GET \"/about/{{text}}\" -> json Int:
        return Note.where(note -> note.text == path.text).count()
"),
    )
    .unwrap();
    let served = refused_served_start(dir.path());
    let said = sentence(&served, "corvid serve");
    assert!(said.contains("table `Note` has no index on (text), which the queries in `GET /about/{text}` need; if the program changed since its last migration, run `corvid migrate plan`"), "{served}");
    admin.batch_execute(&format!("DROP SCHEMA {schema} CASCADE")).unwrap();
}
