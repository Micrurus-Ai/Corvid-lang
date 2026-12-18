//! A built server's tables: a route reads and writes rows as under
//! `corvid serve`, a route whose table fails is answered as there, and the
//! server refuses to start while a table the
//! program declares is not in its database, in `corvid serve`'s words with
//! its own name. Each test runs the real `corvid` and the server it builds.

mod serve_support;

use std::io::{BufRead, BufReader};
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
    let child = Command::new(server_binary(dir))
        .env("CORVID_PORT", "0")
        .env("CORVID_CSRF_SECRET", serve_support::CSRF_SECRET)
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
    (child, addr)
}

/// Start the built server where it must refuse, and return what it said.
fn refused_built_start(dir: &Path) -> String {
    let mut child = Command::new(server_binary(dir))
        .env("CORVID_PORT", "0")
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
    assert!(stopped, "the built server started, and was still running after 20 seconds: {said}");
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
