//! The reading club example, used as its README says: a member signs in
//! with the development sign-in, nominates a book from the page's form,
//! and an assistant nominates another through `/mcp`.
//!
//! The same morning is walked twice: under `corvid serve`, and on the
//! server `corvid build --target server` makes, built and started with
//! the commands the building chapter shows (`docs/book/16-building.md`,
//! "Building and starting a server"). The chapter's commands are read
//! from the chapter and run as written, so the page cannot show a command
//! that does not work.

mod serve_support;

use serde_json::json;
use serve_support::{request, request_as};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

struct Club(Child);
impl Drop for Club {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// `command` with every `CORVID_` setting and provider key of the test's
/// own environment taken out, so each server has only what it is given.
fn with_nothing_set(mut command: Command, dir: &Path) -> Command {
    command.current_dir(dir);
    for (name, _) in std::env::vars_os() {
        if name.to_string_lossy().starts_with("CORVID_") || name.to_string_lossy().ends_with("_API_KEY") {
            command.env_remove(name);
        }
    }
    command
}

fn corvid(dir: &Path) -> Command {
    with_nothing_set(Command::new(env!("CARGO_BIN_EXE_corvid")), dir)
}

/// The example, copied to a directory of its own with its database made.
fn the_club() -> tempfile::TempDir {
    let source = repository().join("examples/reading_club");
    let dir = tempfile::tempdir().unwrap();
    for file in ["corvid.toml", "src/main.cor", "answers/discuss.jsonl"] {
        let dest = dir.path().join(file);
        std::fs::create_dir_all(dest.parent().unwrap()).unwrap();
        std::fs::copy(source.join(file), dest).unwrap_or_else(|e| panic!("{file}: {e}"));
    }
    for step in ["plan", "up"] {
        assert!(corvid(dir.path()).args(["migrate", step]).status().unwrap().success());
    }
    dir
}

/// A member's morning at the club, against the server on `port`: nobody
/// is let in before sign-in, the page draws the form `form_for` makes,
/// the form nominates Dracula, and an assistant nominates Emma.
fn a_member_and_an_assistant_nominate(port: u16) {
    let form = "application/x-www-form-urlencoded";
    let call = json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"nominate","arguments":{"book":"Emma"}}}).to_string();
    assert_eq!(request(port, "POST", "/mcp", &call, &[]).unwrap().0, 401);
    let (status, headers, _) = request_as(port, "POST", "/auth/dev", form, "name=Ana&role=member", &[]).unwrap();
    assert_eq!(status, 302);
    let cookies: Vec<_> = headers.iter().filter(|(k, _)| k == "set-cookie").map(|(_, v)| v.split(';').next().unwrap()).collect();
    let csrf = cookies.iter().find_map(|s| s.strip_prefix("corvid_csrf=")).unwrap();
    let session = vec![("Cookie".into(), cookies.join("; "))];
    let browser = serve_support::with(&session, ("Accept", "text/html"));
    let page = || {
        let (status, _, page) = request(port, "GET", "/", "", &browser).unwrap();
        assert_eq!(status, 200);
        page.as_str().unwrap().to_owned()
    };
    assert!(page().contains("action=\"/actions/nominate\""));
    let post = serve_support::with(&browser, ("Referer", "http://localhost/"));
    let body = format!("book=Dracula&corvid_csrf={csrf}");
    assert_eq!(request_as(port, "POST", "/actions/nominate", form, &body, &post).unwrap().0, 303);
    let first = page();
    assert!(first.contains("letters") && !first.contains("matchmaking"));
    let assistant = serve_support::with(&session, ("X-CSRF-Token", csrf));
    let list = json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}).to_string();
    let (_, _, tools) = request(port, "POST", "/mcp", &list, &assistant).unwrap();
    assert_eq!(tools["result"]["tools"][0]["name"], "nominate");
    let (status, _, reply) = request(port, "POST", "/mcp", &call, &assistant).unwrap();
    assert_eq!(status, 200);
    assert_eq!(reply["result"]["structuredContent"]["status"], "done");
    let both = page();
    assert!(both.contains("letters") && both.contains("matchmaking"));
}

#[test]
fn the_page_and_an_assistant_nominate_books_without_a_provider() {
    let dir = the_club();
    let (child, port) = serve_support::serve_on_its_own_port(corvid(dir.path()).args(["serve", "--dev-sign-in", "--listen", "127.0.0.1:0"]).stderr(Stdio::null()));
    let _club = Club(child);
    a_member_and_an_assistant_nominate(port);
}

/// The lines of the building chapter's commands: the `sh` block that
/// follows the comment naming this test.
fn the_chapters_commands() -> Vec<String> {
    let chapter = std::fs::read_to_string(repository().join("docs/book/16-building.md")).unwrap().replace("\r\n", "\n");
    let after = chapter.split_once("<!-- run as written by crates/corvid-cli/tests/reading_club.rs -->").expect("the building chapter marks the commands this test runs").1;
    let block = after.split_once("```sh\n").expect("an `sh` block follows the mark").1;
    let block = block.split_once("\n```").expect("the block closes").0;
    block.lines().map(str::trim).filter(|line| !line.is_empty()).map(str::to_string).collect()
}

/// The chapter's line that starts the server, as a command in `dir`: its
/// leading `NAME=value` words are settings, the next is the server, and
/// the rest are its arguments. The port is the one setting changed, to
/// one the operating system picks, since the chapter's `8080` may be
/// taken on the machine that runs this.
fn the_start_line(line: &str, dir: &Path) -> Command {
    let mut words = line.split_whitespace().peekable();
    let mut settings = Vec::new();
    while let Some((name, value)) = words.peek().and_then(|word| word.split_once('=')) {
        settings.push((name.to_string(), value.to_string()));
        words.next();
    }
    let server = words.next().expect("the line names the server");
    let server = server.strip_prefix("./").expect("the server is started from the project's directory");
    let server = dir.join(if cfg!(windows) { format!("{server}.exe") } else { server.to_string() });
    assert!(server.is_file(), "the build wrote no `{}`", server.display());
    let mut command = with_nothing_set(Command::new(server), dir);
    assert!(settings.iter().any(|(name, _)| name == "CORVID_PORT"), "the chapter's line chooses the port: {line}");
    for (name, value) in settings {
        command.env(&name, if name == "CORVID_PORT" { "0".to_string() } else { value });
    }
    command.args(words);
    command
}

#[test]
fn the_club_built_and_started_as_the_building_chapter_says_serves_the_same_morning() {
    let dir = the_club();
    let commands = the_chapters_commands();
    let [build, start] = commands.as_slice() else { panic!("the chapter shows a build and a start: {commands:?}") };
    // The example's own README shows the same two lines, so it is held too.
    let readme = std::fs::read_to_string(repository().join("examples/reading_club/README.md")).unwrap().replace("\r\n", "\n");
    assert!(readme.contains(&format!("```sh\n{build}\n{start}\n```")), "the reading club's README shows the chapter's two commands");

    let mut words = build.split_whitespace();
    assert_eq!(words.next(), Some("corvid"), "{build}");
    let built = corvid(dir.path()).args(words).output().unwrap();
    let said = format!("{}{}", String::from_utf8_lossy(&built.stdout), String::from_utf8_lossy(&built.stderr));
    assert!(built.status.success(), "`{build}`:\n{said}");
    // The build says what it placed beside the server: the copy of the
    // project's recorded answers the server answers from.
    assert!(said.contains("placed answers"), "{said}");
    assert!(dir.path().join("target/bin/answers/discuss.jsonl").is_file(), "the recorded answers are copied beside the route runner");

    let (child, port) = serve_support::serve_on_its_own_port(the_start_line(start, dir.path()).stderr(Stdio::null()));
    let _club = Club(child);
    assert_eq!(request(port, "GET", "/readyz", "", &[]).unwrap().0, 200, "a server that has printed its address is ready");
    a_member_and_an_assistant_nominate(port);
}
