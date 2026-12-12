//! An assistant is given the screen as typed state, not screenshots
//! (`docs/proposals/the-board-tells-an-assistant-what-is-selected.md`;
//! launch plan, spotlight 5; market readiness, item 107).
//!
//! The board made by `corvid new board` has a selected card, and a read
//! action, `read_board`, that the page is built from and an assistant may
//! call. This test makes the project as a visitor does and holds that the
//! assistant receives the cards and the selected card as typed values;
//! that the next read follows the person's selection; that one person's
//! selection is not another's; that data the screen record does not name
//! never reaches the assistant; and that the assistant can read the
//! selection but is not offered a way to change it.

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

/// A call in the person's own session, as an assistant in their browser
/// makes it: the session cookie and the CSRF token.
fn assistant(port: u16, cookie: &str, csrf: &str, body: serde_json::Value) -> (u16, serde_json::Value) {
    let headers = vec![("Cookie".to_string(), cookie.to_string()), ("X-CSRF-Token".to_string(), csrf.to_string())];
    let (status, _, reply) = serve_support::request(port, "POST", "/mcp", &body.to_string(), &headers).expect("the assistant endpoint answers");
    (status, reply)
}

fn read_board(port: u16, cookie: &str, csrf: &str) -> serde_json::Value {
    let call = serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": "read_board", "arguments": {}}});
    let (status, reply) = assistant(port, cookie, csrf, call);
    assert_eq!(status, 200, "{reply}");
    let content = &reply["result"]["structuredContent"];
    assert_eq!(content["status"], "done", "a read the source allows runs at once: {reply}");
    content["result"].clone()
}

fn select(port: u16, cookie: &str, csrf: &str, card: i64) -> u16 {
    let headers = vec![("Cookie".to_string(), cookie.to_string()), ("X-CSRF-Token".to_string(), csrf.to_string())];
    let body = serde_json::json!({ "card": card }).to_string();
    serve_support::request(port, "POST", "/actions/select_card", &body, &headers).expect("the action answers").0
}

#[test]
fn an_assistant_reads_the_cards_and_the_selected_card_as_typed_values() {
    let home = tempfile::tempdir().unwrap();
    ran(home.path(), &["new", "board"]);
    let project = home.path().join("board");
    ran(&project, &["migrate", "up"]);
    ran(&project, &["run", "src/main.cor", "--target", "interp"]);

    let mut command = corvid(&project);
    command.args(["serve", "--dev-sign-in", "--listen", "127.0.0.1:0"]).stderr(Stdio::null());
    let (mut child, port) = serve_support::serve_on_its_own_port(&mut command);

    let (ada, ada_csrf) = signed_in(port, "ada", "editor");
    let (vic, vic_csrf) = signed_in(port, "vic", "viewer");

    let list = serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"});
    let (_, offered) = assistant(port, &ada, &ada_csrf, list);
    let nothing_selected = read_board(port, &ada, &ada_csrf);
    let selected_two = select(port, &ada, &ada_csrf, 2);
    let after_two = read_board(port, &ada, &ada_csrf);
    let selected_one = select(port, &ada, &ada_csrf, 1);
    let after_one = read_board(port, &ada, &ada_csrf);
    let for_vic = read_board(port, &vic, &vic_csrf);
    let page = board(port, &ada);
    let (signed_out, _) = assistant(port, "", "", serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}));
    let _ = child.kill();
    let _ = child.wait();

    // The screen is typed data: each card with its fields, and a selection.
    let cards = nothing_selected["cards"].as_array().unwrap_or_else(|| panic!("a list of cards in {nothing_selected}"));
    assert_eq!(cards.len(), 2, "{nothing_selected}");
    assert_eq!(cards[0]["title"], "Plan the release", "{nothing_selected}");
    assert!(cards[0]["id"].is_i64() && cards[0]["position"].is_i64() && cards[0]["revision"].is_i64(), "{nothing_selected}");
    assert!(nothing_selected["selected"].is_null(), "{nothing_selected}");

    // The next read follows what the person selected.
    assert_eq!((selected_two, selected_one), (200, 200));
    assert_eq!(after_two["selected"]["id"], 2, "{after_two}");
    assert_eq!(after_two["selected"]["title"], "Review the changes", "{after_two}");
    assert_eq!(after_one["selected"]["id"], 1, "{after_one}");

    // One person's selection is not another's.
    assert!(for_vic["selected"].is_null(), "{for_vic}");
    assert_eq!(for_vic["cards"].as_array().map(Vec::len), Some(2), "{for_vic}");

    // What the screen record does not name never reaches the assistant:
    // the table that keeps the selection, and who each row belongs to.
    for reply in [&after_one, &for_vic] {
        let text = reply.to_string();
        assert!(!text.contains("dev:ada") && !text.contains("person"), "{text}");
    }

    // The assistant may read the selection; it is not offered a way to change it.
    let names: Vec<&str> = offered["result"]["tools"].as_array().unwrap().iter().filter_map(|tool| tool["name"].as_str()).collect();
    assert!(names.contains(&"read_board") && !names.contains(&"select_card"), "{names:?}");

    // The page is built from the same read: the selected card says so.
    assert_eq!(page.matches(">Selected<").count(), 1, "{page}");
    assert_eq!(page.matches(">Select<").count(), 1, "the other card can be selected: {page}");

    // Nobody signed in reads nothing.
    assert_eq!(signed_out, 401);
}
