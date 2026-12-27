//! A route and an approval endpoint refuse a caller the same way.
//!
//! Both begin with `route_policy::verify_session`: the session, then the
//! CSRF token of a request that changes something. They used to be two
//! copies, and a rule added to one would not have reached the other. Each
//! bad request here is sent to a route and to `/__approvals/<id>/deny`,
//! and the two answers are compared with each other, so changing the
//! shared step changes both or fails this test.
//!
//! What only an approval checks (the reviewer's tenant, role and
//! permission, and that they are not the requester) is held here too, with
//! the answers it gives today.
//!
//! This runs under `corvid serve`. A built server refuses a program with
//! `@approval` at build for now; when it serves approvals, this runs
//! against both.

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
        auditor: "approvals.decide"

traces: none

server helpdesk:
    @approval(role: "manager", risk: "refund", data: "ticket", expires_ms: 900000, max_cost_usd: $0.0, irreversible: true)
    route POST "/refund" body CloseRequest -> json String requires authenticated:
        return close_as_refunded(body.id, body.reason)

    route POST "/reviewed" -> json String requires permission("approvals.decide"):
        return "seen"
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

fn post(app: &Served, who: &Person, address: &str) -> (u16, Value) {
    let (status, _, body) = serve_support::request(app.port, "POST", address, "", who).expect("the server answers");
    (status, body)
}

/// The same person without the header that repeats the CSRF token.
fn without_csrf_header(who: &Person) -> Person {
    who.iter().filter(|(name, _)| name != "X-CSRF-Token").cloned().collect()
}

/// The same person repeating a token that is not their session's.
fn with_wrong_csrf(who: &Person) -> Person {
    let mut other = without_csrf_header(who);
    other.push(("X-CSRF-Token".to_string(), "not-the-token".to_string()));
    other
}

#[test]
fn a_route_and_an_approval_endpoint_refuse_the_same_requests_the_same_way() {
    let (app, data) = serve();
    let far_off = 9_000_000_000_000;
    let hana = serve_support::seed_actor(&data, "hana", "helper");
    let mo = serve_support::seed_actor(&data, "mo", "manager");
    let late = serve_support::seed_session(&data, "late", "public", Some("manager"), 2);
    let gone = serve_support::seed_actor(&data, "gone", "manager");
    serve_support::revoke_sessions(&data, "gone");
    let elsewhere = serve_support::seed_session(&data, "elsewhere", "other", Some("manager"), far_off);
    let auditor = serve_support::seed_actor(&data, "auditor", "auditor");

    let (status, _, receipt) =
        serve_support::request(app.port, "POST", "/refund", &json!({"id": 7, "reason": "charged twice"}).to_string(), &hana).expect("the server answers");
    assert_eq!(status, 202, "{receipt}");
    let deny = format!("{}/deny", receipt["poll"].as_str().expect("an address to poll"));

    // The session and the CSRF token: one step, so one answer for both.
    let unauthenticated = json!({ "error": "authentication required" });
    let csrf = json!({ "error": "csrf validation failed", "detail": corvid_runtime::route_policy::CSRF_HOW_TO_SEND });
    let shared: [(&str, Person, u16, &Value); 5] = [
        ("no session", Vec::new(), 401, &unauthenticated),
        ("an expired session", late, 401, &unauthenticated),
        ("a revoked session", gone, 401, &unauthenticated),
        ("no CSRF header", without_csrf_header(&mo), 403, &csrf),
        ("a wrong CSRF token", with_wrong_csrf(&mo), 403, &csrf),
    ];
    for (case, who, status, body) in &shared {
        let route = post(&app, who, "/reviewed");
        let approval = post(&app, who, &deny);
        assert_eq!(route, approval, "{case}: a route and an approval endpoint answer alike");
        assert_eq!(route, (*status, (*body).clone()), "{case}");
    }

    // What only an approval checks. A route has no tenant of its own, and
    // names no role here, so it lets these callers in.
    let only_an_approval: [(&str, &Person, &str); 2] = [
        ("the permission without the approval's role", &auditor, "reviewer lacks the approval's required role"),
        ("the person who asked, who may decide no approval", &hana, "reviewer lacks the approvals.decide permission"),
    ];
    for (case, who, message) in only_an_approval {
        let (status, body) = post(&app, who, &deny);
        assert_eq!((status, &body), (403, &json!({ "error": message })), "{case}");
    }
    // A session from another tenant is answered as for an id that does not
    // exist, so the approval is never confirmed to it.
    let missing = "/__approvals/apr-does-not-exist/deny".to_string();
    let (status, body) = post(&app, &elsewhere, &deny);
    let (missing_status, missing_body) = post(&app, &elsewhere, &missing);
    assert_eq!(status, 404, "{body}");
    assert_eq!((status, body["error"].clone()), (missing_status, missing_body["error"].clone()), "an existing approval of another tenant reads as a missing one");
    // Lacking the permission is 403 at both, each in its own words today.
    let (status, body) = post(&app, &hana, "/reviewed");
    assert_eq!((status, body), (403, json!({ "error": "insufficient authority" })));

    // None of that decided anything: the reviewer still can.
    let (status, body) = post(&app, &mo, &deny);
    assert_eq!((status, body["status"].as_str()), (200, Some("denied")), "{body}");
    // Once decided, a caller who is not known learns nothing about it: not
    // that it exists, nor how it ended. Nor about an id that does not exist.
    let (status, body) = post(&app, &Vec::new(), &deny);
    assert_eq!((status, &body), (401, &unauthenticated), "a decided approval is not told to an unknown caller");
    let (status, body) = post(&app, &Vec::new(), &missing);
    assert_eq!((status, &body), (401, &unauthenticated), "nor is a missing one");
    // The reviewer is told it was decided.
    let (status, body) = post(&app, &mo, &deny);
    assert_eq!((status, body["error"].as_str()), (409, Some("approval_already_decided")), "{body}");
}

/// A decision is made only once it is recorded. When the access record
/// cannot be written, the reviewer's decision is refused, the approval stays
/// pending, and the reviewer can decide again once the record is back.
#[test]
fn a_decision_that_cannot_be_recorded_is_not_made() {
    let (app, data) = serve();
    let hana = serve_support::seed_actor(&data, "hana", "helper");
    let mo = serve_support::seed_actor(&data, "mo", "manager");
    let (status, _, receipt) =
        serve_support::request(app.port, "POST", "/refund", &json!({"id": 7, "reason": "charged twice"}).to_string(), &hana).expect("the server answers");
    assert_eq!(status, 202, "{receipt}");
    let poll = receipt["poll"].as_str().expect("an address to poll").to_string();
    let deny = format!("{poll}/deny");

    // Writing an allowed decision to the access record fails, as a full disk
    // would make it; signing in and refusals are still recorded.
    let auth = rusqlite::Connection::open(data.join("auth.sqlite")).unwrap();
    auth.execute_batch(
        "create trigger the_record_is_full before insert on auth_audit_events
         when new.event_kind = 'route.authz' and new.status = 'allowed'
         begin select raise(abort, 'database or disk is full'); end;",
    )
    .unwrap();

    let (status, body) = post(&app, &mo, &deny);
    assert_eq!(status, 500, "{body}");
    assert_eq!(body["error"], "approval_decision_not_recorded", "{body}");
    assert!(!body.to_string().contains("disk is full"), "the cause stays in the server's log: {body}");

    // Nothing was decided: with the record back, the reviewer decides.
    auth.execute_batch("drop trigger the_record_is_full").unwrap();
    let (status, body) = post(&app, &mo, &deny);
    assert_eq!((status, body["status"].as_str()), (200, Some("denied")), "{body}");
}
