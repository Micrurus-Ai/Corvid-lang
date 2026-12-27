//! The person who asked for something that needs approval can read the
//! state of their own request, and nothing else.
//!
//! The `202` a requester gets says to poll `/__approvals/<id>`. That
//! address needed the reviewer's permission, so the requester got `403
//! insufficient authority` there before and after the decision (market
//! readiness item 125, from the second AI tester). Design:
//! `docs/proposals/the-requester-can-read-their-own-approval.md`.

mod serve_support;

use serde_json::{json, Value};
use std::process::{Child, Command, Stdio};

const DESK: &str = r#"type CloseRequest:
    id: Int
    reason: String

agent close_as_refunded(id: Int, reason: String) -> String:
    approve CloseAsRefunded(id, reason)
    return "Ticket " + id.to_string() + " refunded"

identity staff:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        helper: "tickets.use"
        manager: "approvals.decide"

traces: none

server helpdesk:
    @approval(role: "manager", risk: "refund", data: "ticket", expires_ms: 900000, max_cost_usd: $0.0, irreversible: true)
    route POST "/refund" body CloseRequest -> json String requires authenticated:
        return close_as_refunded(body.id, body.reason)
"#;

struct Served {
    child: Child,
    port: u16,
    _dir: tempfile::TempDir,
}

impl Drop for Served {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn serve() -> (Served, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), DESK).unwrap();
    let data = dir.path().join("state");
    std::fs::create_dir_all(&data).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command
        .args(["serve", "main.cor", "--listen", "127.0.0.1:0"])
        .env("CORVID_SERVE_DATA_DIR", &data)
        .env("CORVID_CSRF_SECRET", serve_support::CSRF_SECRET)
        .env("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id")
        .env("CORVID_PUBLIC_URL", "http://127.0.0.1")
        .env("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret")
        .current_dir(dir.path())
        .stderr(Stdio::piped());
    let (child, port) = serve_support::serve_on_its_own_port(&mut command);
    (Served { child, port, _dir: dir }, data)
}

type Person = Vec<(String, String)>;

fn read(app: &Served, who: &Person, address: &str) -> (u16, Value) {
    let (status, _, body) = serve_support::request(app.port, "GET", address, "", who).expect("the server answers");
    (status, body)
}

fn fields(body: &Value) -> Vec<String> {
    let mut names: Vec<String> = body.as_object().unwrap_or_else(|| panic!("an object, not {body}")).keys().cloned().collect();
    names.sort();
    names
}

#[test]
fn the_requester_reads_the_state_of_their_own_request_and_nothing_else() {
    let (app, data) = serve();
    let hana = serve_support::seed_actor(&data, "hana", "helper");
    let bo = serve_support::seed_actor(&data, "bo", "helper");
    let mo = serve_support::seed_actor(&data, "mo", "manager");

    let ask = |id: i64, reason: &str| {
        let (status, _, receipt) =
            serve_support::request(app.port, "POST", "/refund", &json!({"id": id, "reason": reason}).to_string(), &hana).expect("the server answers");
        assert_eq!(status, 202, "{receipt}");
        // The address the requester is told to poll.
        receipt["poll"].as_str().expect("an address to poll").to_string()
    };
    let (first, second) = (ask(7, "charged twice"), ask(9, "never arrived"));

    // The requester: the state of what they asked for, and no more.
    let (status, mine) = read(&app, &hana, &first);
    assert_eq!(status, 200, "{mine}");
    assert_eq!(fields(&mine), ["action", "created_ms", "id", "ran", "status", "updated_ms"], "{mine}");
    assert_eq!((mine["action"].as_str(), mine["status"].as_str()), (Some("CloseAsRefunded"), Some("pending")), "{mine}");
    assert!(!mine.to_string().contains("charged twice"), "the arguments are the reviewer's to see: {mine}");

    // The reviewer: everything, as before.
    let (status, whole) = read(&app, &mo, &first);
    assert_eq!(status, 200, "{whole}");
    assert!(whole.get("arguments").is_some() && whole["requester_actor_id"] == "hana", "{whole}");

    // Another signed-in person, and nobody: refused as before.
    let (status, other) = read(&app, &bo, &first);
    assert_eq!((status, other["error"].as_str()), (403, Some("insufficient authority")), "{other}");
    let (status, nobody) = read(&app, &Vec::new(), &first);
    assert_eq!(status, 401, "{nobody}");
    // The list stays the reviewer's.
    let (status, list) = read(&app, &hana, "/__approvals");
    assert_eq!(status, 403, "{list}");
    // An id that does not exist is refused the same way as one that is not theirs.
    let (status, unknown) = read(&app, &hana, "/__approvals/no-such-approval");
    assert_eq!(status, 403, "{unknown}");

    // After each decision the requester reads the outcome.
    for (address, verb, outcome) in [(&first, "approve", "approved"), (&second, "deny", "denied")] {
        let (status, _, said) = serve_support::request(app.port, "POST", &format!("{address}/{verb}"), "", &mo).expect("the server answers");
        assert_eq!(status, 200, "{verb}: {said}");
        let (status, mine) = read(&app, &hana, address);
        assert_eq!((status, mine["status"].as_str()), (200, Some(outcome)), "{mine}");
        // An approved request ran, and its requester reads what it returned
        // (`the_requester_reads_what_their_request_returned.rs`); a denied
        // one returned nothing.
        if outcome == "approved" {
            assert_eq!(fields(&mine), ["action", "created_ms", "id", "ran", "result", "status", "updated_ms"], "{mine}");
            assert_eq!(mine["result"], "Ticket 7 refunded", "{mine}");
            assert_eq!(mine["ran"], "yes", "{mine}");
        } else {
            assert_eq!(fields(&mine), ["action", "created_ms", "id", "ran", "status", "updated_ms"], "{mine}");
            assert_eq!(mine["ran"], "no", "a request a reviewer refused did not run: {mine}");
        }
        let (status, other) = read(&app, &bo, address);
        assert_eq!(status, 403, "{other}");
    }
}

/// "See where it stands" opened the approval's JSON in the person's
/// browser. A browser is shown where the request stands in words, and
/// what it returned once it ran; a program keeps the JSON.
#[test]
fn a_person_reads_where_their_request_stands_as_a_page() {
    let (app, data) = serve();
    let hana = serve_support::seed_actor(&data, "hana", "helper");
    let mo = serve_support::seed_actor(&data, "mo", "manager");
    let (status, _, receipt) =
        serve_support::request(app.port, "POST", "/refund", &json!({"id": 7, "reason": "charged twice"}).to_string(), &hana).expect("the server answers");
    assert_eq!(status, 202, "{receipt}");
    let address = receipt["poll"].as_str().expect("an address to poll").to_string();

    let in_a_browser = |who: &Person| -> (u16, String) {
        let mut headers = who.clone();
        headers.push(("Accept".to_string(), "text/html,application/xhtml+xml".to_string()));
        let (status, _, body) = serve_support::request(app.port, "GET", &address, "", &headers).expect("the server answers");
        (status, body.as_str().unwrap_or_else(|| panic!("a page, not {body}")).to_string())
    };
    let (status, page) = in_a_browser(&hana);
    assert_eq!(status, 200, "{page}");
    assert!(page.contains("<h1>Waiting for approval</h1>"), "{page}");
    assert!(page.contains("Close as refunded is waiting for someone to approve it."), "{page}");
    assert!(!page.contains("charged twice") && !page.contains("Open approvals"), "the requester is shown no more than before: {page}");
    // A reviewer reading it in a browser is offered the approvals page.
    let (_, page) = in_a_browser(&mo);
    assert!(page.contains("<a href=\"/__approvals\">Open approvals</a>"), "{page}");
    // A program still reads the JSON.
    let (status, json) = read(&app, &hana, &address);
    assert_eq!((status, json["status"].as_str()), (200, Some("pending")), "{json}");

    let (status, _, said) = serve_support::request(app.port, "POST", &format!("{address}/approve"), "", &mo).expect("the server answers");
    assert_eq!(status, 200, "{said}");
    let (_, page) = in_a_browser(&hana);
    assert!(page.contains("<h1>Approved</h1>") && page.contains("It returned: Ticket 7 refunded"), "{page}");
}
