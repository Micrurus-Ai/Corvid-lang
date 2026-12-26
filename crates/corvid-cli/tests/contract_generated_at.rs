//! A contract's `generated_at` says when the contract was made from the
//! source (docs/proposals/what-a-contracts-generated-at-means.md): a real
//! time, the same in every answer a server gives, and `SOURCE_DATE_EPOCH`
//! when that is set. It used to read "unknown" on every served contract.

mod serve_support;

use std::path::Path;
use std::process::{Child, Command, Stdio};
use time::format_description::well_known::Rfc3339;
use time::OffsetDateTime;

const PROGRAM: &str = r#"traces: none

server greetings:
    route GET "/hello" -> json String:
        return "hello"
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

fn serve_command(dir: &Path, source_date_epoch: Option<&str>) -> Command {
    std::fs::write(dir.join("main.cor"), PROGRAM).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).current_dir(dir).stderr(Stdio::piped());
    match source_date_epoch {
        Some(value) => command.env("SOURCE_DATE_EPOCH", value),
        None => command.env_remove("SOURCE_DATE_EPOCH"),
    };
    command
}

fn serve(dir: &Path, source_date_epoch: Option<&str>) -> Served {
    let (child, port) = serve_support::serve_on_its_own_port(&mut serve_command(dir, source_date_epoch));
    Served { child, port }
}

fn served_generated_at(port: u16) -> String {
    let (status, _, contract) = serve_support::request(port, "GET", "/.well-known/corvid", "", &[]).expect("GET the contract");
    assert_eq!(status, 200, "{contract}");
    contract["generated_at"].as_str().unwrap_or_else(|| panic!("generated_at is text: {contract}")).to_string()
}

fn parsed(text: &str) -> OffsetDateTime {
    OffsetDateTime::parse(text, &Rfc3339).unwrap_or_else(|error| panic!("`{text}` is not an RFC 3339 time: {error}"))
}

#[test]
fn a_served_contract_says_when_it_was_made_and_says_it_the_same_way_each_time() {
    let dir = tempfile::tempdir().unwrap();
    let before = OffsetDateTime::now_utc().replace_nanosecond(0).unwrap();
    let app = serve(dir.path(), None);
    let after = OffsetDateTime::now_utc();

    let first = served_generated_at(app.port);
    let made = parsed(&first);
    assert!(first.ends_with('Z'), "the time is in UTC: {first}");
    assert!(before <= made && made <= after, "the contract was made as the server started: {first}, between {before} and {after}");

    std::thread::sleep(std::time::Duration::from_millis(1100));
    assert_eq!(served_generated_at(app.port), first, "every answer carries the time the contract was made, not the time of the request");
}

#[test]
fn a_served_contract_takes_its_time_from_source_date_epoch() {
    let dir = tempfile::tempdir().unwrap();
    let app = serve(dir.path(), Some("1700000000"));
    assert_eq!(served_generated_at(app.port), "2023-11-14T22:13:20Z");
}

#[test]
fn a_server_with_a_source_date_epoch_that_is_not_seconds_does_not_start() {
    let dir = tempfile::tempdir().unwrap();
    let mut child = serve_command(dir.path(), Some("last tuesday")).stdout(Stdio::null()).spawn().unwrap();
    // A server that wrongly starts never exits: give it a limit, then fail.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if std::time::Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("the server started with a SOURCE_DATE_EPOCH that is not seconds");
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    };
    let mut stderr = String::new();
    std::io::Read::read_to_string(&mut child.stderr.take().unwrap(), &mut stderr).unwrap();
    assert!(!status.success(), "the server refused to start: {stderr}");
    assert!(stderr.contains("SOURCE_DATE_EPOCH is `last tuesday`, which is not a whole number of seconds"), "{stderr}");
}

#[test]
fn a_written_contract_is_the_same_bytes_each_run_under_source_date_epoch() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), PROGRAM).unwrap();
    let write = |name: &str| {
        let out = Command::new(env!("CARGO_BIN_EXE_corvid"))
            .args(["contract", "app", "main.cor", "--out", name])
            .current_dir(dir.path())
            .env("SOURCE_DATE_EPOCH", "1700000000")
            .output()
            .unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        std::fs::read_to_string(dir.path().join(name)).unwrap()
    };
    let first = write("first.json");
    std::thread::sleep(std::time::Duration::from_millis(1100));
    assert_eq!(write("second.json"), first);
    let contract: serde_json::Value = serde_json::from_str(&first).unwrap();
    assert_eq!(contract["generated_at"], "2023-11-14T22:13:20Z");
}
