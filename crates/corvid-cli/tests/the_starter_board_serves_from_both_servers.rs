//! The board `corvid new board` makes builds as a native server, and the
//! built server answers a morning's work on the board as `corvid serve`
//! does: the board as an editor and a viewer see it, a card added, a card
//! taken, a card moved, and what each refuses.
//!
//! The project is made once, migrated and seeded, then copied, so each
//! server has its own database and session store holding the same rows
//! and the same two people. The same requests go to both, in order.

mod serve_support;

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const BROWSER: &str = "text/html,application/xhtml+xml";
const FORM: &str = "application/x-www-form-urlencoded";

struct Guard(Child);

impl Drop for Guard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn corvid(dir: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command.current_dir(dir).env_remove("CORVID_RUNTIME_STATICLIB_OVERRIDE");
    for key in ["CORVID_OAUTH_GOOGLE_CLIENT_ID", "CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "CORVID_PUBLIC_URL"] {
        command.env_remove(key);
    }
    command
}

fn ran(dir: &Path, args: &[&str]) -> String {
    let output = corvid(dir).args(args).output().unwrap();
    let said = format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    assert!(output.status.success(), "corvid {}:\n{said}", args.join(" "));
    said
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), &target).unwrap();
        }
    }
}

/// Ada, an editor, and Vic, a viewer, signed in to the board's tenant.
fn people(data: &Path) -> (Vec<(String, String)>, Vec<(String, String)>) {
    std::fs::create_dir_all(data).unwrap();
    let ada = serve_support::seed_session(data, "ada", "project", Some("editor"), 9_000_000_000_000);
    let vic = serve_support::seed_session(data, "vic", "project", Some("viewer"), 9_000_000_000_000);
    (ada, vic)
}

const SERVER_ENV: [(&str, &str); 3] = [
    ("CORVID_CSRF_SECRET", serve_support::CSRF_SECRET),
    ("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id"),
    ("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret"),
];

fn start_served(project: &Path, data: &Path) -> (Guard, u16) {
    let mut command = corvid(project);
    command
        .args(["serve", "src/main.cor", "--listen", "127.0.0.1:0"])
        .envs(SERVER_ENV)
        .env("CORVID_SERVE_DATA_DIR", data)
        .stderr(Stdio::null());
    let (child, port) = serve_support::serve_on_its_own_port(&mut command);
    (Guard(child), port)
}

fn server_binary(project: &Path) -> PathBuf {
    project.join("target").join("server").join(if cfg!(windows) { "main_server.exe" } else { "main_server" })
}

fn start_built(project: &Path, data: &Path) -> (Guard, u16) {
    let child = Command::new(server_binary(project))
        .envs(SERVER_ENV)
        .env("CORVID_SERVE_DATA_DIR", data)
        .env("CORVID_PORT", "0")
        .current_dir(project)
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
    let addr = line.trim().strip_prefix("listening: http://").unwrap_or_else(|| panic!("unexpected server stdout line: {line:?}"));
    let port = addr.rsplit(':').next().and_then(|port| port.parse().ok()).expect("a port");
    (child, port)
}

/// What one request was answered: its status, where it sends the browser,
/// and its body as text.
#[derive(Debug, PartialEq)]
struct Answer {
    status: u16,
    location: Option<String>,
    body: String,
}

fn ask(port: u16, method: &str, path: &str, body: &str, person: &[(String, String)]) -> Answer {
    let mut headers = person.to_vec();
    headers.push(("Accept".to_string(), BROWSER.to_string()));
    headers.push(("Referer".to_string(), "http://localhost/".to_string()));
    let (status, answered, value) = serve_support::request_as(port, method, path, FORM, body, &headers).expect("the board answers");
    let location = answered.iter().find(|(name, _)| name == "location").map(|(_, value)| value.clone());
    let body = value.as_str().map(str::to_string).unwrap_or_else(|| value.to_string());
    Answer { status, location, body }
}

/// The token a person's form carries, from their headers.
fn csrf(person: &[(String, String)]) -> String {
    person.iter().find(|(name, _)| name == "X-CSRF-Token").map(|(_, value)| value.clone()).expect("a token")
}

/// A morning on the board, in order: what each server answers.
fn a_morning_on_the_board(port: u16, ada: &[(String, String)], vic: &[(String, String)]) -> Vec<(&'static str, Answer)> {
    let (ada_token, vic_token) = (csrf(ada), csrf(vic));
    vec![
        ("the board, as Ada", ask(port, "GET", "/", "", ada)),
        ("the board, as Vic", ask(port, "GET", "/", "", vic)),
        ("Ada adds a card", ask(port, "POST", "/actions/add_card", &format!("title=Write+the+notes&label=Chore&points=2&corvid_csrf={ada_token}"), ada)),
        ("Ada adds a blank title", ask(port, "POST", "/actions/add_card", &format!("title=+++&label=Chore&points=2&corvid_csrf={ada_token}"), ada)),
        ("Vic adds a card", ask(port, "POST", "/actions/add_card", &format!("title=Sneak+one+in&label=Chore&points=2&corvid_csrf={vic_token}"), vic)),
        ("Vic takes the new card", ask(port, "POST", "/actions/take_card", &format!("card=3&corvid_csrf={vic_token}"), vic)),
        ("Ada takes the new card", ask(port, "POST", "/actions/take_card", &format!("card=3&corvid_csrf={ada_token}"), ada)),
        ("Ada moves it to Done", ask(port, "POST", "/actions/move_card", &format!("card=3&to=Done&position=0&revision=2&corvid_csrf={ada_token}"), ada)),
        ("the board afterwards, as Ada", ask(port, "GET", "/", "", ada)),
    ]
}

#[test]
fn the_starter_board_builds_and_serves_a_morning_as_corvid_serve_does() {
    let home = tempfile::tempdir().unwrap();
    ran(home.path(), &["new", "board"]);
    let made = home.path().join("board");
    ran(&made, &["migrate", "up"]);
    ran(&made, &["run", "src/main.cor", "--target", "interp"]);

    let (served_project, built_project) = (home.path().join("served"), home.path().join("built"));
    copy_dir(&made, &served_project);
    copy_dir(&made, &built_project);
    ran(&built_project, &["build", "src/main.cor", "--target=server"]);

    let (served_data, built_data) = (home.path().join("served-state"), home.path().join("built-state"));
    let (ada, vic) = people(&served_data);
    let (built_ada, built_vic) = people(&built_data);
    assert_eq!((&ada, &vic), (&built_ada, &built_vic), "the same people sign in to both");

    let served = {
        let (_server, port) = start_served(&served_project, &served_data);
        a_morning_on_the_board(port, &ada, &vic)
    };
    let built = {
        let (_server, port) = start_built(&built_project, &built_data);
        a_morning_on_the_board(port, &ada, &vic)
    };

    for ((what, served), (_, built)) in served.iter().zip(&built) {
        // The one difference, held by name: `corvid serve` attaches the page
        // script that puts the session's token in each form, and a built
        // server attaches no page script yet (the backend roadmap's "A built
        // server's page gets no scripts"). When it does, this fails, and the
        // pages are compared whole.
        let mut served = Answer { status: served.status, location: served.location.clone(), body: served.body.clone() };
        if let Some(start) = served.body.find("<script type=\"module\" data-corvid-ui") {
            assert!(!built.body.contains("data-corvid-ui"), "{what}: the built server now attaches the page script; compare the pages whole");
            let end = start + served.body[start..].find("</script>").expect("the script ends") + "</script>".len();
            served.body.replace_range(start..end, "");
        }
        assert_eq!(built, &served, "{what}: the built server answered differently from `corvid serve`");
    }
    // What the morning holds, so a change both servers make alike is still seen.
    let answer = |what: &str| &served.iter().find(|(said, _)| *said == what).unwrap().1;
    assert_eq!(answer("Ada adds a card").status, 303);
    assert_eq!(answer("Ada adds a blank title").status, 400);
    assert_eq!(answer("Vic adds a card").status, 403);
    assert_eq!(answer("Vic takes the new card").status, 403);
    assert_eq!(answer("Ada takes the new card").status, 303);
    assert_eq!(answer("Ada moves it to Done").status, 303);
    let after = &answer("the board afterwards, as Ada").body;
    let done = &after[after.find("id=\"column-Done\"").expect("the Done column")..];
    assert!(done.contains("Write the notes"), "the card Ada added and moved is in Done: {after}");
}
