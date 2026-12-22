//! The README's lead example runs as the README says, and answers what
//! the README shows.
//!
//! The first thing a visitor reads is a program, the two requests made
//! to it with their replies, and the three commands that run it. This
//! test takes all of them from `README.md` itself: it saves the first
//! `corvid` block as `main.cor`, runs the commands under "Run the example
//! above" in order, sends each `curl` request the README shows, and
//! compares the reply with the line the README prints under it. A change
//! to the language, the commands or the README that makes the front page
//! untrue fails here.
//!
//! One thing differs from what a visitor does:
//! - the server is told `--listen 127.0.0.1:0`, so tests run in parallel;
//!   the README's `localhost:8080` is held to the command's default by
//!   [`the_requests_go_to_the_address_serve_listens_on_by_default`];
//! - nothing else. The README says the example needs no API key and
//!   gives two files to save beside the program; the test saves those
//!   two files as the README prints them and sets no key and no model.
//!   A stand-in model answered here until 2026-12-16, and hid that a
//!   visitor with no key got `500` from the first request.

mod serve_support;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const PROVIDER_KEYS: &[&str] = &["ANTHROPIC_API_KEY", "OPENAI_API_KEY", "OPENAI_COMPAT_API_KEY", "GEMINI_API_KEY"];

fn readme() -> String {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().and_then(Path::parent).expect("the repository").to_path_buf();
    std::fs::read_to_string(root.join("README.md")).expect("README.md").replace("\r\n", "\n")
}

/// The body of the first fenced block tagged `tag` at or after `from`.
fn block_after<'a>(text: &'a str, from: &str, tag: &str) -> &'a str {
    let start = text.find(from).unwrap_or_else(|| panic!("the README has no `{from}`"));
    let open = format!("```{tag}\n");
    let body = start + text[start..].find(&open).unwrap_or_else(|| panic!("no `{tag}` block after `{from}`")) + open.len();
    let end = body + text[body..].find("\n```").expect("the block closes");
    &text[body..end]
}

/// One request the README shows: where it is sent, its body, and the
/// reply printed under it.
struct Shown {
    address: String,
    path: String,
    body: String,
    reply: serde_json::Value,
}

/// The `$ curl -X POST HOST/PATH ... -d 'BODY'` lines of the README's
/// first console block, each with the line under it.
fn shown_requests(readme: &str) -> Vec<Shown> {
    let console = block_after(readme, "", "console");
    let lines: Vec<&str> = console.lines().collect();
    let mut shown = Vec::new();
    for (at, line) in lines.iter().enumerate() {
        let Some(curl) = line.strip_prefix("$ curl -X POST ") else { continue };
        let (target, rest) = curl.split_once(' ').expect("an address, then the rest");
        let (address, path) = target.split_once('/').expect("host/path");
        let body = rest.split_once("-d '").expect("a body").1.strip_suffix('\'').expect("the body closes the line");
        let reply = lines.get(at + 1).expect("a reply under the request");
        shown.push(Shown {
            address: address.to_string(),
            path: format!("/{path}"),
            body: body.to_string(),
            reply: serde_json::from_str(reply).unwrap_or_else(|e| panic!("the README's reply `{reply}` is not JSON: {e}")),
        });
    }
    shown
}

/// The commands under "Run the example above", comments removed.
fn run_commands(readme: &str) -> Vec<Vec<String>> {
    block_after(readme, "## Run the example above", "console")
        .lines()
        .map(|line| line.split('#').next().unwrap_or("").split_whitespace().map(str::to_string).collect::<Vec<_>>())
        .filter(|words| !words.is_empty())
        .collect()
}

fn corvid(dir: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command.current_dir(dir);
    for key in PROVIDER_KEYS.iter().chain(["CORVID_ANSWERS", "CORVID_MODEL"].iter()) {
        command.env_remove(key);
    }
    command
}

/// A folder holding the README's program and the two files it says to
/// save beside it, with every command before `corvid serve` run in it;
/// and that last command.
fn prepared(readme: &str, program: &str) -> (tempfile::TempDir, Vec<String>) {
    let commands = run_commands(readme);
    let (serve, before) = commands.split_last().expect("the README gives commands");
    assert_eq!(serve[..2], ["corvid", "serve"], "the last command starts the server: {serve:?}");

    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), program).unwrap();
    // The two files the README says to save beside it, as it prints them.
    for (name, tag) in [("corvid.toml", "toml"), ("answers/triage.jsonl", "json")] {
        assert!(readme.contains(&format!("`{name}`:")), "the README names the file `{name}`");
        let path = dir.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, format!("{}\n", block_after(readme, "## Run the example above", tag))).unwrap();
    }
    for command in before {
        assert_eq!(command[0], "corvid", "{command:?}");
        let ran = corvid(dir.path()).args(&command[1..]).output().unwrap();
        assert!(
            ran.status.success(),
            "`{}` failed:\n{}{}",
            command.join(" "),
            String::from_utf8_lossy(&ran.stdout),
            String::from_utf8_lossy(&ran.stderr)
        );
    }
    (dir, serve.clone())
}

#[test]
fn the_lead_example_runs_as_the_readme_says_and_answers_what_it_shows() {
    let readme = readme();
    let program = block_after(&readme, "", "corvid");
    let shown = shown_requests(&readme);
    assert_eq!(shown.len(), 2, "the README shows a request that succeeds and one that is refused");
    let (dir, serve) = prepared(&readme, program);

    let mut command = corvid(dir.path());
    command.args(&serve[1..]).args(["--listen", "127.0.0.1:0"]).stderr(Stdio::piped());
    let (mut child, port) = serve_support::serve_on_its_own_port(&mut command);
    let replies: Vec<_> = shown.iter().map(|request| serve_support::request(port, "POST", &request.path, &request.body, &[])).collect();
    // A ticket opened after one is deleted gets a number of its own. The
    // example once numbered a ticket by counting the rows, so after a
    // delete the count named a ticket that still existed and the next one
    // could not be saved (a tester's finding, 2026-12-17).
    let open = || serve_support::request(port, "POST", &shown[0].path, &shown[0].body, &[]).expect("the request completes");
    let second = open();
    assert_eq!(second.0, 200, "{second:?}");
    let database = rusqlite::Connection::open(dir.path().join("desk.sqlite")).expect("the example's database");
    let table: String = database
        .query_row("SELECT name FROM sqlite_master WHERE type = 'table' AND lower(name) LIKE '%ticket%'", [], |row| row.get(0))
        .expect("the tickets table");
    database.execute(&format!("DELETE FROM \"{table}\" WHERE id = 1"), []).expect("ticket 1 is deleted");
    let after_delete = open();
    let _ = child.kill();
    let _ = child.wait();
    assert_eq!(after_delete.0, 200, "{after_delete:?}");
    assert!(after_delete.2.as_str().is_some_and(|said| said.starts_with("Ticket 3 ")), "a new number, not one in use: {after_delete:?}");

    let (status, _, said) = replies[0].clone().expect("the first request completes");
    assert_eq!((status, &said), (200, &shown[0].reply), "the request the README shows succeeding");
    let (status, _, said) = replies[1].clone().expect("the second request completes");
    assert_eq!(status, 400, "the request the README shows refused: {said}");
    assert_eq!(said, shown[1].reply, "the refusal, field for field");
}

#[test]
fn the_requests_go_to_the_address_serve_listens_on_by_default() {
    let readme = readme();
    let help = corvid(Path::new(".")).args(["serve", "--help"]).output().unwrap();
    let help = String::from_utf8_lossy(&help.stdout).to_string();
    for request in shown_requests(&readme) {
        let port = request.address.strip_prefix("localhost:").expect("the README sends to localhost");
        assert!(help.contains(&format!("[default: 127.0.0.1:{port}]")), "the README sends to port {port}; serve's default is in:\n{help}");
    }
}

/// The README's help desk builds as a native server, and the built
/// server answers the README's requests, and a ticket opened after them,
/// as `corvid serve` does. Each server has its own folder, set up by the
/// README's own commands. The built server is started as a built program
/// that answers from recordings is: with `CORVID_RECORDED_ANSWERS_DIR`.
#[test]
fn the_lead_example_builds_as_a_server_that_answers_as_serve_does() {
    let readme = readme();
    let program = block_after(&readme, "", "corvid");
    let shown = shown_requests(&readme);
    let answers = |port: u16| -> Vec<_> {
        let mut replies: Vec<_> = shown.iter().map(|request| serve_support::request(port, "POST", &request.path, &request.body, &[])).collect();
        replies.push(serve_support::request(port, "POST", &shown[0].path, &shown[0].body, &[]));
        replies.into_iter().map(|reply| reply.map(|(status, _, said)| (status, said))).collect()
    };

    let (served_dir, serve) = prepared(&readme, program);
    let mut command = corvid(served_dir.path());
    command.args(&serve[1..]).args(["--listen", "127.0.0.1:0"]).stderr(Stdio::piped());
    let (mut child, port) = serve_support::serve_on_its_own_port(&mut command);
    let served = answers(port);
    let _ = child.kill();
    let _ = child.wait();

    let (built_dir, _) = prepared(&readme, program);
    let mut command = serve_support::built_server(built_dir.path());
    for key in PROVIDER_KEYS.iter().chain(["CORVID_ANSWERS", "CORVID_MODEL"].iter()) {
        command.env_remove(key);
    }
    // A built server does not read `corvid.toml`; it is told where the
    // recorded answers are, as `docs/reference/recorded-answers.md` says.
    command.env("CORVID_RECORDED_ANSWERS_DIR", "answers");
    let (mut child, port) = serve_support::serve_on_its_own_port(command.stderr(Stdio::piped()));
    let built = answers(port);
    let _ = child.kill();
    let _ = child.wait();

    assert_eq!(built, served, "the built server and `corvid serve` answered the README's requests differently");
    assert_eq!(built[0], Some((200, shown[0].reply.clone())), "the request the README shows succeeding");
}
