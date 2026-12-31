//! A reviewer who approves a request to a route that answers a page is
//! shown that page, not its markup.
//!
//! The approvals page printed what an approved request returned inside a
//! paragraph. For a route that answers `html` that is a whole document,
//! so the reviewer read `<!doctype html><html>...` as text (market
//! readiness item 129, from the second AI tester). The page now shows it
//! in a frame that can run nothing, and the endpoint's JSON says the
//! result is a page.

mod serve_support;

use serde_json::json;
use std::process::{Child, Command, Stdio};

const DESK: &str = r#"import "std:ui" as ui

type CloseRequest:
    id: Int

agent closed(id: Int) -> String:
    approve CloseTicket(id)
    return ui.page("Closed", [ui.text("Ticket " + id.to_string() + " is closed")])

agent closed_in_words(id: Int) -> String:
    approve CloseTicket(id)
    return "Ticket " + id.to_string() + " is closed"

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
    @approval(role: "manager", risk: "close", data: "ticket", expires_ms: 900000, max_cost_usd: $0.0, irreversible: true)
    route POST "/close" body CloseRequest -> html requires authenticated:
        return closed(body.id)

    @approval(role: "manager", risk: "close", data: "ticket", expires_ms: 900000, max_cost_usd: $0.0, irreversible: true)
    route POST "/close-in-words" body CloseRequest -> json String requires authenticated:
        return closed_in_words(body.id)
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

#[test]
fn a_page_answer_is_framed_for_a_browser_and_named_for_a_program() {
    let (app, data) = serve();
    let hana = serve_support::seed_actor(&data, "hana", "helper");
    let mo = serve_support::seed_actor(&data, "mo", "manager");
    let cookie = mo.iter().find(|(header, _)| header == "Cookie").expect("a cookie").clone();
    let token = mo.iter().find(|(header, _)| header == "X-CSRF-Token").expect("a token").1.clone();
    let browser = vec![cookie, ("Accept".to_string(), "text/html,application/xhtml+xml".to_string())];

    let ask = |path: &str, id: i64| {
        let (status, _, receipt) = serve_support::request(app.port, "POST", path, &json!({ "id": id }).to_string(), &hana).expect("the server answers");
        assert_eq!(status, 202, "{receipt}");
        receipt["approval_id"].as_str().expect("an approval id").to_string()
    };
    let (by_browser, by_program, in_words) = (ask("/close", 7), ask("/close", 8), ask("/close-in-words", 9));

    // A reviewer in a browser: the page the request answered, in a frame
    // that can run nothing, and never its markup as text.
    let (status, _, shown) = serve_support::request_as(
        app.port,
        "POST",
        &format!("/__approvals/{by_browser}/approve"),
        "application/x-www-form-urlencoded",
        &format!("corvid_csrf={token}"),
        &browser,
    )
    .expect("the server answers");
    let shown = shown.as_str().map(str::to_string).unwrap_or_else(|| shown.to_string());
    assert_eq!(status, 200, "{shown}");
    assert!(shown.contains("<h1>Approved</h1>") && shown.contains("It answered with this page:"), "{shown}");
    assert!(shown.contains("<iframe sandbox title=\"What the request answered\" srcdoc=\""), "{shown}");
    assert!(shown.contains("Ticket 7 is closed"), "{shown}");
    assert!(!shown.contains("<p>&lt;!doctype") && !shown.contains("<p>&lt;html"), "the markup is not printed as a paragraph: {shown}");

    // A program: the document, and the word that it is one.
    let (status, _, answer) = serve_support::request(app.port, "POST", &format!("/__approvals/{by_program}/approve"), "", &mo).expect("the server answers");
    assert_eq!(status, 200, "{answer}");
    assert_eq!(answer["result_kind"], "page", "{answer}");
    assert!(answer["result"].as_str().is_some_and(|document| document.contains("Ticket 8 is closed")), "{answer}");

    // A route that answers words is as before: no kind, and no frame.
    let (status, _, answer) = serve_support::request(app.port, "POST", &format!("/__approvals/{in_words}/approve"), "", &mo).expect("the server answers");
    assert_eq!(status, 200, "{answer}");
    assert!(answer.get("result_kind").is_none() && answer["result"] == "Ticket 9 is closed", "{answer}");
}
