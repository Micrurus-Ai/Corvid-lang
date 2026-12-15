//! A person asks the board's assistant, and it acts through the same
//! action as the button (`docs/proposals/ask-the-board.md`; launch plan,
//! spotlight 4 and the demo's second beat).
//!
//! The board made by `corvid new board` has one composer. The
//! application gives a model the message and the selected card as typed
//! data, and the model answers with a typed step: plan a goal into cards,
//! add a card, move the selected card, or say something. Each step is
//! carried out by the action a button or a program would call
//! (`plan_goal`, `add_card`, `move_card`). This test makes the project
//! with no provider key and holds, from the starter's recorded answers:
//! a goal becomes cards; a card is added; the selected card is moved and
//! the reply is shown on the page; a message nobody recorded says so and
//! changes nothing; a move with nothing selected says to select a card;
//! and a viewer cannot ask.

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

fn ask(port: u16, cookie: &str, csrf: &str, request: &str) -> (u16, String) {
    let body = format!("message={request}&corvid_csrf={csrf}");
    let (status, _, page) =
        serve_support::request_as(port, "POST", "/actions/ask", "application/x-www-form-urlencoded", &body, &browser(cookie)).expect("the action answers");
    (status, page.as_str().map(str::to_string).unwrap_or_else(|| page.to_string()))
}

fn select(port: u16, cookie: &str, csrf: &str, card: i64) -> u16 {
    let headers = vec![("Cookie".to_string(), cookie.to_string()), ("X-CSRF-Token".to_string(), csrf.to_string())];
    let body = serde_json::json!({ "card": card }).to_string();
    serve_support::request(port, "POST", "/actions/select_card", &body, &headers).expect("the action answers").0
}

#[test]
fn the_assistant_moves_the_selected_card_through_the_buttons_action() {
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

    let (ada, ada_csrf) = signed_in(port, "ada", "editor");
    let (eve, eve_csrf) = signed_in(port, "eve", "editor");
    let (vic, vic_csrf) = signed_in(port, "vic", "viewer");

    let before = board(port, &ada);
    let planned = ask(port, &eve, &eve_csrf, "Launch+the+newsletter");
    let added = ask(port, &eve, &eve_csrf, "Add+a+card+to+book+the+venue");
    let eves_board = board(port, &eve);
    let nothing_selected = ask(port, &eve, &eve_csrf, "Move+this+one+to+Done");
    let eves_page = board(port, &eve);
    assert_eq!(select(port, &ada, &ada_csrf, 2), 200);
    let asked = ask(port, &ada, &ada_csrf, "Move+this+one+to+Done");
    let after = board(port, &ada);
    let again = ask(port, &ada, &ada_csrf, "Move+this+one+to+Done");
    let after_again = board(port, &ada);
    let by_viewer = ask(port, &vic, &vic_csrf, "Move+this+one+to+Done");
    let _ = child.kill();
    let _ = child.wait();

    // An editor's page has the composer, empty, and no other form to add work with.
    assert!(before.contains("action=\"/actions/ask\"") && before.contains("name=\"message\""), "{before}");
    assert!(!before.contains("/actions/plan_goal") && !before.contains("/actions/add_card"), "{before}");

    // A goal becomes cards and a card is added, each through its own action.
    assert_eq!((planned.0, added.0), (303, 303), "{planned:?} {added:?}");
    for title in ["Choose a name and a sender address", "Write the first issue", "Build the sign-up page", "Invite the first fifty readers", "Book the venue"] {
        assert!(!before.contains(title) && eves_board.contains(title), "`{title}` in:\n{eves_board}");
    }
    // The reply leads with what was done, and the particulars are under it.
    assert!(eves_board.contains("<div data-corvid-outcome><strong>Added 1 card</strong><span>Book the venue</span></div>"), "{eves_board}");
    assert!(before.contains("In progress, position 1"), "the card starts in progress: {before}");

    // With nothing selected and no card named, there is nothing to move.
    assert_eq!(nothing_selected.0, 303, "{nothing_selected:?}");
    assert!(eves_page.contains("<strong>Say which cards to move, or select one first.</strong>"), "{eves_page}");

    // The model's typed step moves the selected card, and the page says so.
    assert_eq!(asked.0, 303, "{asked:?}");
    assert!(after.contains("<strong>Moved 1 card</strong><span>Done: Review the changes</span>"), "{after}");
    assert!(!after.contains("Assistant:"), "the reply's place says who is speaking: {after}");
    assert!(after.contains("Done, position 1") && !after.contains("In progress, position 1"), "{after}");

    // The card is now another card as data, so nobody recorded an answer
    // for it: the reply says so and nothing moves.
    assert_eq!(again.0, 303, "{again:?}");
    assert!(after_again.contains("<strong>The assistant could not answer that."), "{after_again}");
    assert!(after_again.contains("Done, position 1"), "{after_again}");

    // Asking is an editor's.
    assert_eq!(by_viewer.0, 403, "{by_viewer:?}");
}
