//! The board made by `corvid new board` plans a goal into cards
//! (`docs/proposals/the-board-plans-a-goal-into-cards.md`; launch plan,
//! spotlight 3).
//!
//! A model's answer arrives as typed data, a list of cards, and becomes
//! rows on the page. This test makes the project as a visitor does, with
//! no provider key, and holds that the goal the starter offers is planned
//! from its recorded answer into four cards on the board; that a goal
//! nobody recorded says so and adds nothing; and that a viewer cannot
//! plan.

mod serve_support;

use std::path::Path;
use std::process::{Command, Stdio};

const BROWSER: &str = "text/html,application/xhtml+xml";

fn corvid(dir: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command.current_dir(dir);
    for key in ["CORVID_OAUTH_GOOGLE_CLIENT_ID", "CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "CORVID_PUBLIC_URL"] {
        command.env_remove(key);
    }
    command
}

fn ran(dir: &Path, args: &[&str]) {
    let output = corvid(dir).args(args).output().unwrap();
    assert!(
        output.status.success(),
        "corvid {}:\n{}{}",
        args.join(" "),
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

/// The cookies and the CSRF token of `name`, signed in on the local page
/// with `role`.
fn signed_in(port: u16, name: &str, role: &str) -> (String, String) {
    let form = format!("name={name}&role={role}");
    let (status, headers, body) =
        serve_support::request_as(port, "POST", "/auth/dev", "application/x-www-form-urlencoded", &form, &[]).expect("the sign-in page answers");
    assert_eq!(status, 302, "{body}");
    let cookie = |wanted: &str| {
        headers
            .iter()
            .filter(|(name, _)| name == "set-cookie")
            .find_map(|(_, value)| value.split(';').next()?.strip_prefix(&format!("{wanted}=")).map(str::to_string))
            .unwrap_or_else(|| panic!("a `{wanted}` cookie in {headers:?}"))
    };
    let (session, csrf) = (cookie("corvid_session"), cookie("corvid_csrf"));
    (format!("corvid_session={session}; corvid_csrf={csrf}"), csrf)
}

fn browser(cookie: &str) -> Vec<(String, String)> {
    vec![
        ("Cookie".to_string(), cookie.to_string()),
        ("Accept".to_string(), BROWSER.to_string()),
        ("Referer".to_string(), "http://localhost/".to_string()),
    ]
}

fn board(port: u16, cookie: &str) -> String {
    let (status, _, page) = serve_support::request(port, "GET", "/", "", &browser(cookie)).expect("the board answers");
    let page = page.as_str().map(str::to_string).unwrap_or_else(|| page.to_string());
    assert_eq!(status, 200, "{page}");
    page
}

fn plan(port: u16, cookie: &str, csrf: &str, goal: &str) -> (u16, Vec<(String, String)>, String) {
    let body = format!("goal={goal}&corvid_csrf={csrf}");
    let (status, headers, page) =
        serve_support::request_as(port, "POST", "/actions/plan_goal", "application/x-www-form-urlencoded", &body, &browser(cookie)).expect("the action answers");
    (status, headers, page.as_str().map(str::to_string).unwrap_or_else(|| page.to_string()))
}

const PLANNED: [&str; 4] = ["Choose a name and a sender address", "Write the first issue", "Build the sign-up page", "Invite the first fifty readers"];

#[test]
fn the_offered_goal_becomes_four_cards_with_no_key() {
    let home = tempfile::tempdir().unwrap();
    ran(home.path(), &["new", "board"]);
    let project = home.path().join("board");
    ran(&project, &["migrate", "up"]);
    ran(&project, &["run", "src/main.cor", "--target", "interp"]);

    let mut command = corvid(&project);
    for key in ["ANTHROPIC_API_KEY", "OPENAI_API_KEY", "OPENAI_COMPAT_API_KEY", "GEMINI_API_KEY", "CORVID_ANSWERS", "CORVID_MODEL"] {
        command.env_remove(key);
    }
    command.args(["serve", "--dev-sign-in", "--listen", "127.0.0.1:0"]).stderr(Stdio::null());
    let (mut child, port) = serve_support::serve_on_its_own_port(&mut command);

    let (editor, editor_csrf) = signed_in(port, "ada", "editor");
    let (viewer, viewer_csrf) = signed_in(port, "vic", "viewer");
    let before = board(port, &editor);
    let planned = plan(port, &editor, &editor_csrf, "Launch+the+newsletter");
    let after = board(port, &editor);
    let unrecorded = plan(port, &editor, &editor_csrf, "Climb+a+mountain");
    let by_viewer = plan(port, &viewer, &viewer_csrf, "Launch+the+newsletter");
    let at_the_end = board(port, &editor);
    let _ = child.kill();
    let _ = child.wait();

    // An editor's page has the composer; planning has no form of its own
    // (the model turns a message into this action), and is posted to below
    // as a program would.
    assert!(before.contains("action=\"/actions/ask\"") && !before.contains("/actions/plan_goal"), "{before}");
    // The model's answer, a typed list, is four rows on the board.
    assert_eq!(planned.0, 303, "{}", planned.2);
    for title in PLANNED {
        assert!(!before.contains(title) && after.contains(title), "`{title}` in:\n{after}");
    }
    // A goal nobody recorded says so, and a viewer may not plan; neither adds a card.
    assert!(unrecorded.2.contains("could not plan that goal"), "{unrecorded:?}");
    assert_eq!(by_viewer.0, 403, "{}", by_viewer.2);
    assert_eq!(at_the_end.matches("<section").count(), after.matches("<section").count(), "{at_the_end}");
}
