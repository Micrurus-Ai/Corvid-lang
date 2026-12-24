//! Who may approve each step of one request, as the program declares it
//! (`docs/proposals/an-approval-step-runs-once-and-names-who-may-approve.md`).
//!
//! `reviewers: different` on `@approval`: nobody approves two steps of one
//! request, though anyone who may decide can deny one. `approve X(...) by
//! "finance"`: that step is for the reviewers of the role it names. Each
//! test starts the real `corvid serve` over a real database. A built
//! server refuses both rules by name until its half is built
//! (`a_built_server_refuses_the_step_rules_by_name`).

mod serve_support;

use serde_json::{json, Value};
use std::path::Path;
use std::process::{Child, Command, Stdio};

const PAYMENTS: &str = r#"database books:
    engine: sqlite
    location: "books.sqlite"

table Payment:
    key id: Int
    note: String

identity staff:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        clerk: "payments.ask"
        manager: "approvals.decide"
        finance: "approvals.decide"

type Ask:
    id: Int

agent two_signatures(id: Int) -> String:
    approve SignOff(id)
    approve CountersignOff(id)
    return match Payment.insert(Payment(id, "paid")):
        Ok(saved) -> "paid " + saved.id.to_string()
        Err(_) -> "already paid"

agent manager_then_finance(id: Int) -> String:
    approve ManagerSignOff(id)
    approve FinanceSignOff(id) by "finance"
    return match Payment.insert(Payment(id, "paid")):
        Ok(saved) -> "paid " + saved.id.to_string()
        Err(_) -> "already paid"

traces: none

server books_api:
    @approval(role: "manager", risk: "payment", data: "supplier", expires_ms: 900000, max_cost_usd: $0.0, irreversible: true, reviewers: different)
    route POST "/two-signatures" body Ask -> json String requires authenticated:
        return two_signatures(body.id)

    @approval(role: "manager", risk: "payment", data: "supplier", expires_ms: 900000, max_cost_usd: $0.0, irreversible: true, reviewers: may_repeat)
    route POST "/manager-then-finance" body Ask -> json String requires authenticated:
        return manager_then_finance(body.id)
"#;

struct Guard(Child);

impl Drop for Guard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

struct Books {
    _server: Guard,
    port: u16,
    clerk: Vec<(String, String)>,
    mo: Vec<(String, String)>,
    ann: Vec<(String, String)>,
    fay: Vec<(String, String)>,
    _dir: tempfile::TempDir,
}

fn corvid(dir: &Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_corvid")).args(args).current_dir(dir).output().unwrap()
}

fn books() -> Books {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), PAYMENTS).unwrap();
    for args in [&["migrate", "plan", "main.cor"][..], &["migrate", "up", "--database", "books.sqlite"]] {
        let out = corvid(dir.path(), args);
        assert!(out.status.success(), "corvid {args:?}: {}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    }
    let data = dir.path().join("state");
    std::fs::create_dir_all(&data).unwrap();
    let clerk = serve_support::seed_actor(&data, "cal", "clerk");
    let mo = serve_support::seed_actor(&data, "mo", "manager");
    let ann = serve_support::seed_actor(&data, "ann", "manager");
    let fay = serve_support::seed_actor(&data, "fay", "finance");
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command
        .args(["serve", "main.cor", "--listen", "127.0.0.1:0"])
        .current_dir(dir.path())
        .env("CORVID_SERVE_DATA_DIR", &data)
        .env("CORVID_CSRF_SECRET", serve_support::CSRF_SECRET)
        .env("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id")
        .env("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret")
        .stderr(Stdio::null());
    let (child, port) = serve_support::serve_on_its_own_port(&mut command);
    Books { _server: Guard(child), port, clerk, mo, ann, fay, _dir: dir }
}

impl Books {
    fn send(&self, method: &str, path: &str, body: &str, who: &[(String, String)]) -> (u16, Value) {
        let (status, _, answer) = serve_support::request(self.port, method, path, body, who).expect("the server answers");
        (status, answer)
    }

    fn ask(&self, path: &str, id: i64) -> String {
        let (status, asked) = self.send("POST", path, &json!({"id": id}).to_string(), &self.clerk);
        assert_eq!(status, 202, "{asked}");
        asked["approval_id"].as_str().unwrap_or_else(|| panic!("an approval id in {asked}")).to_string()
    }

    fn decide(&self, id: &str, verb: &str, who: &[(String, String)]) -> (u16, Value) {
        self.send("POST", &format!("/__approvals/{id}/{verb}"), "", who)
    }
}

fn next_step(answer: &Value) -> String {
    answer["next_approval"]["id"].as_str().unwrap_or_else(|| panic!("a next step in {answer}")).to_string()
}

/// `reviewers: different`: the reviewer who approved the first step may
/// not approve the second, and is told why; a second person may. Nothing
/// runs on the refusal.
#[test]
fn under_reviewers_different_one_person_cannot_approve_two_steps() {
    let books = books();
    let first = books.ask("/two-signatures", 1);
    let (status, waits) = books.decide(&first, "approve", &books.mo);
    assert_eq!(status, 202, "{waits}");
    let second = next_step(&waits);

    let (status, refused) = books.decide(&second, "approve", &books.mo);
    assert_eq!((status, &refused["error"]), (403, &json!("reviewer_decided_earlier_step")), "{refused}");
    assert_eq!(refused["detail"], "You approved an earlier step of this request (SignOff). It needs a different person.", "{refused}");

    let (status, done) = books.decide(&second, "approve", &books.ann);
    assert_eq!((status, &done["result"]), (200, &json!("paid 1")), "{done}");
}

/// A denial runs nothing, so under `reviewers: different` the reviewer of
/// an earlier step may still deny a later one.
#[test]
fn the_reviewer_of_an_earlier_step_may_deny_a_later_one() {
    let books = books();
    let first = books.ask("/two-signatures", 2);
    let (_, waits) = books.decide(&first, "approve", &books.mo);
    let second = next_step(&waits);
    let (status, denied) = books.decide(&second, "deny", &books.mo);
    assert_eq!((status, &denied["status"]), (200, &json!("denied")), "{denied}");
}

/// `approve FinanceSignOff(id) by "finance"`: that step waits for a
/// finance reviewer. A manager, who approved the first step, may not
/// approve it, because they do not hold the role; finance may.
#[test]
fn a_step_named_by_a_role_waits_for_that_roles_reviewers() {
    let books = books();
    let first = books.ask("/manager-then-finance", 3);
    let (status, refused_first) = books.decide(&first, "approve", &books.fay);
    assert_eq!(status, 403, "finance does not decide the manager's step: {refused_first}");
    let (status, waits) = books.decide(&first, "approve", &books.mo);
    assert_eq!(status, 202, "{waits}");
    let second = next_step(&waits);

    let (status, refused) = books.decide(&second, "approve", &books.ann);
    assert_eq!(status, 403, "a manager does not decide the finance step: {refused}");
    let (status, done) = books.decide(&second, "approve", &books.fay);
    assert_eq!((status, &done["result"]), (200, &json!("paid 3")), "{done}");
}

/// A built server does not enforce either rule yet, so it refuses to
/// build such a program by name, never letting one person approve every
/// step or a step go to the wrong role.
#[test]
fn a_built_server_refuses_the_step_rules_by_name() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), PAYMENTS).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_corvid")).args(["build", "main.cor", "--target=server"]).current_dir(dir.path()).env_remove("CORVID_RUNTIME_STATICLIB_OVERRIDE").output().unwrap();
    let said = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(!out.status.success(), "{said}");
    assert!(said.contains("`reviewers: different`") || said.contains("names its role with `by`"), "{said}");
    assert!(said.contains("built code does not carry yet"), "{said}");
}
