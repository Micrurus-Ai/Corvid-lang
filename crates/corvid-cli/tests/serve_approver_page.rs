//! The page for the person who approves (`docs/proposals/approver-page.md`):
//! a browser asking for `/__approvals` gets a page listing what waits,
//! with Approve and Deny, and deciding from it needs no token copied by
//! hand. Before, the endpoints spoke only JSON and took the CSRF token
//! only from a header. Each test starts a real server.

mod serve_support;

use serde_json::json;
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

/// A person: the headers a program sends for them, and what their
/// browser sends, which is the cookie alone.
struct Person {
    program: Vec<(String, String)>,
    browser: Vec<(String, String)>,
    token: String,
}

fn person(data: &std::path::Path, name: &str, role: &str) -> Person {
    let program = serve_support::seed_actor(data, name, role);
    let cookie = program.iter().find(|(header, _)| header == "Cookie").expect("a cookie").clone();
    let token = program.iter().find(|(header, _)| header == "X-CSRF-Token").expect("a token").1.clone();
    let browser = vec![cookie, ("Accept".to_string(), "text/html,application/xhtml+xml".to_string())];
    Person { program, browser, token }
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

fn ask(app: &Served, who: &Person, id: i64, reason: &str) -> String {
    let (status, _, receipt) =
        serve_support::request(app.port, "POST", "/refund", &json!({"id": id, "reason": reason}).to_string(), &who.program).expect("the server answers");
    assert_eq!(status, 202, "{receipt}");
    receipt["approval_id"].as_str().expect("an approval id").to_string()
}

fn page(app: &Served, who: &Person) -> (u16, String) {
    let (status, _, body) = serve_support::request(app.port, "GET", "/__approvals", "", &who.browser).expect("the server answers");
    (status, body.as_str().map(str::to_string).unwrap_or_else(|| body.to_string()))
}

/// Post one of the page's forms as a browser does: the cookie, and the
/// token in the form's own field.
fn submit(app: &Served, who: &Person, id: &str, verb: &str, token: &str) -> (u16, String) {
    let (status, _, body) = serve_support::request_as(
        app.port,
        "POST",
        &format!("/__approvals/{id}/{verb}"),
        "application/x-www-form-urlencoded",
        &format!("corvid_csrf={token}"),
        &who.browser,
    )
    .expect("the server answers");
    (status, body.as_str().map(str::to_string).unwrap_or_else(|| body.to_string()))
}

#[test]
fn a_manager_approves_and_denies_from_the_page() {
    let (app, data) = serve();
    let hana = person(&data, "hana", "helper");
    let mo = person(&data, "mo", "manager");
    let first = ask(&app, &hana, 7, "charged twice");
    let second = ask(&app, &hana, 9, "never arrived");

    // The page shows both, with what is asked and by whom, and forms
    // that already carry the token.
    let (status, html) = page(&app, &mo);
    assert_eq!(status, 200, "{html}");
    assert!(html.contains("CloseAsRefunded(7, &quot;charged twice&quot;)") && html.contains("CloseAsRefunded(9, &quot;never arrived&quot;)"), "{html}");
    assert!(html.contains("asked by hana") && html.contains("expires in 1") && html.contains("cannot be undone"), "{html}");
    assert!(html.contains(&format!("action=\"/__approvals/{first}/approve\"")), "{html}");
    assert!(html.contains(&format!("name=\"corvid_csrf\" value=\"{}\"", mo.token)), "{html}");

    // Approve the first from its form: the held request runs.
    let (status, said) = submit(&app, &mo, &first, "approve", &mo.token);
    assert_eq!(status, 200, "{said}");
    assert!(said.contains("<h1>Approved</h1>") && said.contains("Ticket 7 refunded") && said.contains("href=\"/__approvals\""), "{said}");

    // Deny the second.
    let (status, said) = submit(&app, &mo, &second, "deny", &mo.token);
    assert_eq!(status, 200, "{said}");
    assert!(said.contains("<h1>Denied</h1>"), "{said}");

    let (_, html) = page(&app, &mo);
    assert!(html.contains("Nothing is waiting for approval."), "{html}");

    // A program is still answered in JSON.
    let (status, _, listed) = serve_support::request(app.port, "GET", "/__approvals", "", &mo.program).expect("the server answers");
    assert_eq!((status, &listed["approvals"]), (200, &json!([])), "{listed}");
}

#[test]
fn the_page_refuses_who_the_endpoints_refuse() {
    let (app, data) = serve();
    let hana = person(&data, "hana", "helper");
    let mo = person(&data, "mo", "manager");
    let lee = person(&data, "lee", "manager");
    let asked_by_mo = ask(&app, &mo, 3, "duplicate order");

    // A form without the token is refused, and nothing is decided.
    let (status, said) = submit(&app, &lee, &asked_by_mo, "approve", "");
    assert_eq!(status, 403, "{said}");
    assert!(said.contains("This was not decided"), "{said}");

    // The person who asked sees it without buttons, and is refused if
    // they post anyway.
    let (status, html) = page(&app, &mo);
    assert_eq!(status, 200, "{html}");
    assert!(html.contains("You asked for this; someone else must decide.") && !html.contains("<form"), "{html}");
    let (status, said) = submit(&app, &mo, &asked_by_mo, "approve", &mo.token);
    assert!(status == 403 && said.contains("This was not decided"), "{status} {said}");

    // Someone who may not decide approvals gets no list.
    let (status, html) = page(&app, &hana);
    assert_eq!(status, 403, "{html}");
    assert!(!html.contains("CloseAsRefunded"), "{html}");

    // Nor does a browser that is not signed in: it is sent to sign in,
    // and comes back to the approvals once signed in.
    let signed_out = [("Accept".to_string(), "text/html".to_string())];
    let (status, headers, body) = serve_support::request(app.port, "GET", "/__approvals", "", &signed_out).expect("the server answers");
    assert_eq!(status, 303, "{body}");
    assert!(headers.iter().any(|(name, value)| name == "location" && value.starts_with("/auth/") && value.ends_with("/login?next=%2F__approvals")), "{headers:?}");
    assert!(!body.to_string().contains("CloseAsRefunded"), "{body}");
    // A program asking the same gets the plain refusal.
    let (status, _, body) = serve_support::request(app.port, "GET", "/__approvals", "", &[]).expect("the server answers");
    assert_eq!(status, 401, "{body}");

    // Another manager can still decide it.
    let (status, said) = submit(&app, &lee, &asked_by_mo, "approve", &lee.token);
    assert!(status == 200 && said.contains("Ticket 3 refunded"), "{status} {said}");
}

/// The page names who asked by the name they signed in with, not their id
/// (readiness 175: a tester saw `dev:ana` where a name would read better).
#[test]
fn the_page_names_who_asked_by_their_name() {
    let (app, data) = serve();
    let hana = person(&data, "hana", "helper");
    let mo = person(&data, "mo", "manager");
    // Hana signed in with her name, as a provider or the development
    // sign-in page gives it.
    let auth = corvid_runtime::SessionAuthRuntime::open(data.join("auth.sqlite")).unwrap();
    let mut named = auth.get_actor("hana").unwrap().expect("hana is signed in");
    named.display_name = "Hana Sato".into();
    auth.upsert_actor(named).unwrap();
    ask(&app, &hana, 7, "charged twice");
    let (status, html) = page(&app, &mo);
    assert_eq!(status, 200, "{html}");
    assert!(html.contains("asked by Hana Sato"), "{html}");
    assert!(!html.contains("asked by hana"), "{html}");
}
