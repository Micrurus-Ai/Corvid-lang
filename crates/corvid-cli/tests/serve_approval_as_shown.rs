//! An approval covers what the reviewer was shown, and nothing else.
//!
//! Approving re-runs the held request from its start. The re-run used to
//! answer yes to every `approve` it reached: the same one with other
//! arguments, because the data had changed since the request was held,
//! and any further `approve` nobody had been shown. It now answers yes
//! to the one call that was shown, once. Each test starts a real server
//! over a real database.

mod serve_support;

use serde_json::{json, Value};
use std::process::{Child, Command, Stdio};

const DESK: &str = r#"database desk:
    engine: sqlite
    location: "desk.sqlite"

table Ticket:
    key id: Int
    amount: Int
    status: String

type Ask:
    id: Int

type Change:
    id: Int
    amount: Int

agent open_ticket(id: Int, amount: Int) -> String:
    return match Ticket.insert(Ticket(id, amount, "open")):
        Ok(saved) -> "opened"
        Err(_) -> "exists"

agent set_amount(id: Int, amount: Int) -> String:
    return match Ticket.get(id):
        None -> "no such ticket"
        Some(ticket) -> stored(Ticket.save(Ticket { amount: amount, ..ticket }))

agent close(id: Int) -> String:
    return match Ticket.get(id):
        None -> "no such ticket"
        Some(ticket) -> stored(Ticket.save(Ticket { status: "closed", ..ticket }))

agent stored(written: Result<Ticket, Conflict<Ticket>>) -> String:
    return match written:
        Ok(saved) -> saved.status + " " + saved.amount.to_string()
        Err(_) -> "could not save"

agent show(id: Int) -> String:
    return match Ticket.get(id):
        None -> "no such ticket"
        Some(ticket) -> ticket.status + " " + ticket.amount.to_string()

agent refund(id: Int) -> String:
    return match Ticket.get(id):
        None -> "no such ticket"
        Some(ticket) -> pay(ticket)

agent pay(ticket: Ticket) -> String:
    if ticket.status != "open":
        return "already " + ticket.status
    approve Refund(ticket.id, ticket.amount)
    return stored(Ticket.save(Ticket { status: "refunded", ..ticket }))

agent two_steps(id: Int) -> String:
    approve First(id)
    approve Second(id)
    return "both steps ran"

agent checked_refund(id: Int) -> String:
    return match Ticket.get(id):
        None -> "no such ticket"
        Some(ticket) -> check_then_pay(ticket)

agent check_then_pay(ticket: Ticket) -> String:
    approve Check(ticket.id, ticket.amount)
    approve Refund(ticket.id, ticket.amount)
    return stored(Ticket.save(Ticket { status: "refunded", ..ticket }))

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
    route POST "/open" body Change -> json String:
        return open_ticket(body.id, body.amount)

    route POST "/amount" body Change -> json String:
        return set_amount(body.id, body.amount)

    route POST "/close" body Ask -> json String:
        return close(body.id)

    route POST "/show" body Ask -> json String:
        return show(body.id)

    @approval(role: "manager", risk: "refund", data: "ticket", expires_ms: 900000, max_cost_usd: $0.0, irreversible: true)
    route POST "/refund" body Ask -> json String requires authenticated:
        return refund(body.id)

    @approval(role: "manager", risk: "refund", data: "ticket", expires_ms: 900000, max_cost_usd: $0.0, irreversible: true)
    route POST "/checked-refund" body Ask -> json String requires authenticated:
        return checked_refund(body.id)

    @approval(role: "manager", risk: "refund", data: "ticket", expires_ms: 900000, max_cost_usd: $0.0, irreversible: true)
    route POST "/two" body Ask -> json String requires authenticated:
        return two_steps(body.id)
"#;

struct Desk {
    child: Child,
    port: u16,
    helper: Vec<(String, String)>,
    manager: Vec<(String, String)>,
    _dir: tempfile::TempDir,
}

impl Drop for Desk {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn desk() -> Desk {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), DESK).unwrap();
    for args in [&["migrate", "plan", "main.cor"][..], &["migrate", "up", "--database", "desk.sqlite"][..]] {
        let out = Command::new(env!("CARGO_BIN_EXE_corvid")).args(args).current_dir(dir.path()).output().unwrap();
        assert!(out.status.success(), "corvid {args:?}: {}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    }
    let data = dir.path().join("state");
    std::fs::create_dir_all(&data).unwrap();
    let helper = serve_support::seed_actor(&data, "hana", "helper");
    let manager = serve_support::seed_actor(&data, "mo", "manager");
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
    Desk { child, port, helper, manager, _dir: dir }
}

impl Desk {
    fn post(&self, path: &str, body: Value, who: &[(String, String)]) -> (u16, Value) {
        let (status, _, answer) = serve_support::request(self.port, "POST", path, &body.to_string(), who).expect("the server answers");
        (status, answer)
    }

    /// A route anyone may call.
    fn call(&self, path: &str, body: Value) -> Value {
        let (status, answer) = self.post(path, body, &[]);
        assert_eq!(status, 200, "{path}: {answer}");
        answer
    }

    /// Ask for something that needs approval; the approval's id.
    fn ask(&self, path: &str, id: i64) -> String {
        let (status, receipt) = self.post(path, json!({"id": id}), &self.helper);
        assert_eq!(status, 202, "{receipt}");
        receipt["approval_id"].as_str().expect("an approval id").to_string()
    }

    fn decide(&self, approval: &str, verb: &str) -> (u16, Value) {
        self.post(&format!("/__approvals/{approval}/{verb}"), json!({}), &self.manager)
    }

    fn shown(&self, approval: &str) -> Value {
        let (status, _, one) = serve_support::request(self.port, "GET", &format!("/__approvals/{approval}"), "", &self.manager).expect("the server answers");
        assert_eq!(status, 200, "{one}");
        one
    }
}

#[test]
fn an_approval_does_not_cover_arguments_that_changed() {
    let desk = desk();
    desk.call("/open", json!({"id": 1, "amount": 10}));
    let approval = desk.ask("/refund", 1);
    assert_eq!(desk.shown(&approval)["arguments"], json!([1, 10]));

    // The amount changes after the reviewer was shown 10.
    desk.call("/amount", json!({"id": 1, "amount": 500}));

    let (status, refused) = desk.decide(&approval, "approve");
    assert_eq!(status, 409, "{refused}");
    assert_eq!(refused["error"], "approval_changed", "{refused}");
    let detail = refused["detail"].as_str().unwrap_or_default();
    assert!(detail.contains("approved as `Refund(1, 10)`") && detail.contains("now asks for `Refund(1, 500)`"), "{detail}");
    // Nothing was refunded, and the approval was not recorded as given.
    assert_eq!(desk.call("/show", json!({"id": 1})), json!("open 500"));
    let after = desk.shown(&approval);
    assert_eq!(after["status"], "pending", "{after}");
    assert!(after["last_handler_error"].as_str().is_some_and(|said| said.contains("Refund(1, 500)")), "{after}");

    // It can be denied, and a request sent again is approved as shown.
    let (status, denied) = desk.decide(&approval, "deny");
    assert_eq!(status, 200, "{denied}");
    let again = desk.ask("/refund", 1);
    assert_eq!(desk.shown(&again)["arguments"], json!([1, 500]));
    let (status, done) = desk.decide(&again, "approve");
    assert_eq!((status, &done["status"], &done["result"]), (200, &json!("approved"), &json!("refunded 500")), "{done}");
    assert_eq!(desk.call("/show", json!({"id": 1})), json!("refunded 500"));
}

/// An approval covers its own step: a second `approve` is not run unseen,
/// it waits as the request's next step, shown to a reviewer.
#[test]
fn an_approval_does_not_cover_a_second_approve() {
    let desk = desk();
    let approval = desk.ask("/two", 4);
    assert_eq!((desk.shown(&approval)["action"].clone(), desk.shown(&approval)["arguments"].clone()), (json!("First"), json!([4])));

    let (status, waits) = desk.decide(&approval, "approve");
    assert_eq!(status, 202, "{waits}");
    assert!(waits.get("result").is_none(), "the second step has not run: {waits}");
    assert_eq!((&waits["next_approval"]["action"], &waits["next_approval"]["arguments"]), (&json!("Second"), &json!([4])), "{waits}");
    assert_eq!(desk.shown(&approval)["status"], "approved");
    let second = waits["next_approval"]["id"].as_str().expect("the next step's id").to_string();
    assert_eq!(desk.shown(&second)["status"], "pending");
    let (status, done) = desk.decide(&second, "approve");
    assert_eq!((status, &done["result"]), (200, &json!("both steps ran")), "{done}");
}

/// When a later step is approved, an earlier step the request now reaches
/// with other values is refused by name, and nothing after it runs.
#[test]
fn a_later_step_does_not_cover_an_earlier_step_that_changed() {
    let desk = desk();
    desk.call("/open", json!({"id": 6, "amount": 20}));
    let first = desk.ask("/checked-refund", 6);
    let (status, waits) = desk.decide(&first, "approve");
    assert_eq!(status, 202, "{waits}");
    let second = waits["next_approval"]["id"].as_str().expect("the next step's id").to_string();

    // The amount changes after both steps were shown with 20.
    desk.call("/amount", json!({"id": 6, "amount": 500}));
    let (status, refused) = desk.decide(&second, "approve");
    assert_eq!((status, refused["error"].as_str()), (409, Some("approval_changed")), "{refused}");
    let detail = refused["detail"].as_str().unwrap_or_default();
    assert!(detail.contains("approved as `Check(6, 20)`") && detail.contains("now asks for `Check(6, 500)`"), "{detail}");
    assert_eq!(desk.call("/show", json!({"id": 6})), json!("open 500"));
    assert_eq!(desk.shown(&second)["status"], "pending");
}

#[test]
fn a_request_that_no_longer_needs_approval_is_closed_and_not_run_twice() {
    let desk = desk();
    desk.call("/open", json!({"id": 2, "amount": 30}));
    let approval = desk.ask("/refund", 2);

    // The ticket is closed before anyone decides, so the refund is no
    // longer asked for.
    desk.call("/close", json!({"id": 2}));

    let (status, done) = desk.decide(&approval, "approve");
    assert_eq!(status, 200, "{done}");
    assert_eq!((&done["status"], &done["result"]), (&json!("not_needed"), &json!("already closed")), "{done}");
    assert!(done["detail"].as_str().is_some_and(|said| said.contains("without asking for `Refund(2, 30)`")), "{done}");
    assert_eq!(desk.call("/show", json!({"id": 2})), json!("closed 30"));

    // Its record is closed as not needed, and it ran: the reviewer and
    // the person who asked are both told so, and the person's page does
    // not say it did not run, which would have them send it again.
    let closed = desk.shown(&approval);
    assert_eq!((&closed["status"], &closed["ran"]), (&json!("not_needed"), &json!("yes")), "{closed}");
    let (status, _, own) = serve_support::request(desk.port, "GET", &format!("/__approvals/{approval}"), "", &desk.helper).expect("the server answers");
    assert_eq!((status, &own["status"], &own["ran"]), (200, &json!("not_needed"), &json!("yes")), "{own}");
    let as_a_page = serve_support::with(&desk.helper, ("Accept", "text/html"));
    let (status, _, page) = serve_support::request(desk.port, "GET", &format!("/__approvals/{approval}"), "", &as_a_page).expect("the server answers");
    assert_eq!(status, 200, "{page}");
    let page = page.as_str().unwrap_or_else(|| panic!("a page, not {page}")).to_string();
    assert!(page.contains("<h1>Done</h1>") && !page.contains("did not run"), "{page}");

    // It is decided: it cannot be approved, and so run, a second time.
    let (status, again) = desk.decide(&approval, "approve");
    assert_eq!((status, again["error"].as_str(), again["status"].as_str()), (409, Some("approval_already_decided"), Some("not_needed")), "{again}");
}
