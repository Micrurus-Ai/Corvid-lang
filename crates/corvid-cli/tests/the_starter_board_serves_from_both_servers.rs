//! The board `corvid new board` makes builds as a native server, and the
//! built server answers a morning's work on the board as `corvid serve`
//! does: the board as an editor and a viewer see it, a card added, a card
//! taken, a card moved, and what each refuses. Then an afternoon through
//! the board's JSON actions, as an assistant or another program calls them:
//! the cards and the board read, a card refused for its points, a move from
//! a stale revision answered with the conflict, a card selected, a goal
//! planned from the recorded answers and one nobody recorded, and the board
//! asked what to do next.
//!
//! The project is made once, migrated and seeded, then copied, so each
//! server has its own database and session store holding the same rows
//! and the same two people. The same requests go to both, in order.

mod serve_support;

use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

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

const SERVER_ENV: [(&str, &str); 4] = [
    ("CORVID_CSRF_SECRET", serve_support::CSRF_SECRET),
    ("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id"),
    ("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret"),
    ("CORVID_PUBLIC_URL", "http://127.0.0.1"),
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
    let mut command = Command::new(server_binary(project));
    command.envs(SERVER_ENV)
        .env("CORVID_SERVE_DATA_DIR", data)
        // `corvid serve` answers from `answers/` as the project's
        // `corvid.toml` says, and so does the built server, from the copy
        // `corvid build` placed beside it: nobody tells it where they are.
        .env_remove(corvid_runtime::llm::providers::RECORDED_ANSWERS_DIR_ENV)
        .env_remove("CORVID_ANSWERS")
        .env("CORVID_PORT", "0")
        .current_dir(project)
        .stderr(Stdio::inherit());
    let (child, port) = serve_support::serve_on_its_own_port(&mut command);
    (Guard(child), port)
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

/// Every key naming a moment is taken out: the two servers run at
/// different times.
fn without_times(value: &mut Value) {
    match value {
        Value::Object(map) => {
            map.retain(|key, _| !key.ends_with("_ms") && !key.ends_with("_at"));
            map.values_mut().for_each(without_times);
        }
        Value::Array(items) => items.iter_mut().for_each(without_times),
        _ => {}
    }
}

/// An afternoon through the board's JSON actions, after the morning: what
/// each server answers.
fn an_afternoon_through_its_actions(port: u16, ada: &[(String, String)], vic: &[(String, String)]) -> Vec<(&'static str, u16, Value)> {
    let mut steps = Vec::new();
    let mut call = |step: &'static str, action: &str, input: Value, person: &[(String, String)]| {
        let (status, _, mut answer) =
            serve_support::request(port, "POST", &format!("/actions/{action}"), &input.to_string(), person).expect("the board answers");
        without_times(&mut answer);
        steps.push((step, status, answer));
    };
    call("the cards", "list_cards", json!({}), ada);
    call("the board", "read_board", json!({}), ada);
    call("a card refused for its points", "add_card", json!({ "title": "Too big", "label": "Fix", "points": 40 }), ada);
    call("a card moved", "move_card", json!({ "card": 1, "to": "Done", "position": 0, "revision": 1 }), ada);
    call("a move from a stale revision", "move_card", json!({ "card": 1, "to": "Planned", "position": 0, "revision": 1 }), ada);
    call("a move of a card that is not there", "move_card", json!({ "card": 99, "to": "Done", "position": 0, "revision": 1 }), ada);
    call("a card selected", "select_card", json!({ "card": 2 }), ada);
    call("the board with a selection", "read_board", json!({}), ada);
    call("a goal planned from the recorded answers", "plan_goal", json!({ "goal": "Launch the newsletter" }), ada);
    call("a goal nobody recorded", "plan_goal", json!({ "goal": "Paint the office" }), ada);
    call("the board asked", "ask", json!({ "message": "What should I do next?" }), ada);
    call("the cards after it all", "list_cards", json!({}), ada);
    call("Vic reads the cards", "list_cards", json!({}), vic);
    call("Vic plans a goal", "plan_goal", json!({ "goal": "Launch the newsletter" }), vic);
    call("nobody signed in", "list_cards", json!({}), &[]);
    steps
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

    let (served, served_afternoon) = {
        let (_server, port) = start_served(&served_project, &served_data);
        (a_morning_on_the_board(port, &ada, &vic), an_afternoon_through_its_actions(port, &ada, &vic))
    };
    let (built, built_afternoon) = {
        let (_server, port) = start_built(&built_project, &built_data);
        (a_morning_on_the_board(port, &ada, &vic), an_afternoon_through_its_actions(port, &ada, &vic))
    };

    for ((what, served), (_, built)) in served.iter().zip(&built) {
        // Compared whole: both servers attach the page script that puts the
        // session's token in each form (`corvid_runtime::page_forms`).
        assert_eq!(built, served, "{what}: the built server answered differently from `corvid serve`");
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

    for ((what, status, served), (_, built_status, built)) in served_afternoon.iter().zip(&built_afternoon) {
        assert_eq!((built_status, built), (status, served), "{what}: the built server answered differently from `corvid serve`");
    }
    assert_eq!(served_afternoon.len(), built_afternoon.len());
    let status = |what: &str| served_afternoon.iter().find(|(said, _, _)| *said == what).unwrap().1;
    assert_eq!(status("the cards"), 200);
    assert_eq!(status("a card refused for its points"), 400);
    assert_eq!(status("a card moved"), 200);
    assert_eq!(status("a move from a stale revision"), 409);
    assert_eq!(status("a goal planned from the recorded answers"), 200);
    assert_eq!(status("Vic plans a goal"), 403);
    assert_eq!(status("nobody signed in"), 401);
    let planned = &served_afternoon.iter().find(|(said, _, _)| *said == "a goal planned from the recorded answers").unwrap().2;
    assert_eq!(planned["ok"][0]["title"], "Choose a name and a sender address", "the plan is the recorded one: {planned}");
}
