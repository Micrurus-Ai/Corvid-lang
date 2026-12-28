//! The board made by `corvid new board` can add a card
//! (`docs/launch/breadth-test.md`, finding 16).
//!
//! The starter used to hold only the two cards its seed run wrote, with
//! their numbers in the source. This test makes the project as a visitor
//! does, signs in on the local page, and holds that an editor's form adds
//! a card the table numbers, that the card is on the board afterwards,
//! that an empty title is refused, and that a viewer is neither shown the
//! form nor allowed to post it.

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

fn add(port: u16, cookie: &str, csrf: &str, title: &str) -> (u16, Vec<(String, String)>, String) {
    let body = format!("title={title}&label=Chore&points=2&corvid_csrf={csrf}");
    let (status, headers, page) =
        serve_support::request_as(port, "POST", "/actions/add_card", "application/x-www-form-urlencoded", &body, &browser(cookie)).expect("the action answers");
    (status, headers, page.as_str().map(str::to_string).unwrap_or_else(|| page.to_string()))
}

#[test]
fn an_editor_adds_a_card_and_a_viewer_cannot() {
    let home = tempfile::tempdir().unwrap();
    ran(home.path(), &["new", "board"]);
    let project = home.path().join("board");
    ran(&project, &["migrate", "up"]);
    ran(&project, &["run", "src/main.cor", "--target", "interp"]);

    let mut command = corvid(&project);
    command.args(["serve", "--dev-sign-in", "--listen", "127.0.0.1:0"]).stderr(Stdio::null());
    let (mut child, port) = serve_support::serve_on_its_own_port(&mut command);

    let (editor, editor_csrf) = signed_in(port, "ada", "editor");
    let (viewer, viewer_csrf) = signed_in(port, "vic", "viewer");
    let before = board(port, &editor);
    let added = add(port, &editor, &editor_csrf, "Write+the+notes");
    let empty = add(port, &editor, &editor_csrf, "");
    // Three spaces are a title by length; the board's rule is that a
    // title is not blank.
    let blank = add(port, &editor, &editor_csrf, "+++");
    let by_viewer = add(port, &viewer, &viewer_csrf, "Sneak+one+in");
    let after = board(port, &editor);
    let seen_by_viewer = board(port, &viewer);
    // A new card is nobody's; taking it makes it the taker's.
    let take = |cookie: &str, csrf: &str| {
        let body = format!("card=3&corvid_csrf={csrf}");
        serve_support::request_as(port, "POST", "/actions/take_card", "application/x-www-form-urlencoded", &body, &browser(cookie)).expect("the action answers").0
    };
    let taken_by_viewer = take(&viewer, &viewer_csrf);
    let taken = take(&editor, &editor_csrf);
    let after_taking = board(port, &editor);
    let _ = child.kill();
    let _ = child.wait();

    // The page has one composer and no form of its own for adding a card
    // (the model turns a message into this action); a program, or a form an
    // author adds, still posts to the action, as below. The viewer has neither.
    assert!(before.contains("action=\"/actions/ask\"") && !before.contains("/actions/add_card"), "{before}");
    assert!(!seen_by_viewer.contains("/actions/ask"), "{seen_by_viewer}");
    assert!(!seen_by_viewer.contains("/actions/add_card"), "{seen_by_viewer}");
    // The form adds a card and returns to the board.
    assert_eq!(added.0, 303, "{}", added.2);
    assert!(added.1.iter().any(|(name, value)| name == "location" && value == "/#corvid-done"), "{:?}", added.1);
    assert!(!before.contains("Write the notes") && after.contains("Write the notes"), "{after}");
    // The table numbered it: the seed run made cards 1 and 2.
    assert!(after.contains("id=\"3\""), "{after}");
    // An empty title and a viewer's post are refused, and add nothing.
    assert_eq!(empty.0, 400, "{}", empty.2);
    assert_eq!(blank.0, 400, "{}", blank.2);
    assert!(blank.2.contains("that is not blank"), "the refusal says what a title is: {}", blank.2);
    assert_eq!(after.matches("<small>#").count(), before.matches("<small>#").count() + 1, "one card was added, not a blank one: {after}");
    assert_eq!(by_viewer.0, 403, "{}", by_viewer.2);
    assert!(!after.contains("Sneak one in") && seen_by_viewer.contains("Write the notes"), "{seen_by_viewer}");

    // The card is drawn as a planning card: its label, number and estimate.
    let new_card = |page: &str| page[page.find("id=\"3\"").expect("card 3")..].split("</section>").next().unwrap().to_string();
    let card = new_card(&after);
    assert!(card.contains("<span data-corvid-tag=\"grey\">Chore</span>") && card.contains("<small>#3</small>") && card.contains("<small>2 points</small>"), "{card}");
    // It has no owner, so it shows no badge and offers to be taken; the
    // seeded cards have owners and do not.
    assert!(!card.contains("data-corvid-avatar") && card.contains("/actions/take_card"), "{card}");
    assert!(after.contains("<abbr data-corvid-avatar title=\"Ada Reyes\">AR</abbr>"), "{after}");
    assert_eq!(after.matches("/actions/take_card").count(), 1, "only the unowned card offers it: {after}");
    // A viewer cannot take it; an editor can, and it is then theirs.
    assert_eq!((taken_by_viewer, taken), (403, 303));
    let card = new_card(&after_taking);
    assert!(card.contains("<abbr data-corvid-avatar title=\"ada\">A</abbr>") && !card.contains("/actions/take_card"), "{card}");
}
