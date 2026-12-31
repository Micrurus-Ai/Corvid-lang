//! Who may approve each step of one request, as the program declares it
//! (`docs/proposals/an-approval-step-runs-once-and-names-who-may-approve.md`).
//!
//! `reviewers: different` on `@approval`: nobody approves two steps of one
//! request, though anyone who may decide can deny one. `approve X(...) by
//! "finance"`: that step is for the reviewers of the role it names. Each
//! test runs the same program on the real `corvid serve` and on the built
//! server, each over a real database, and holds both to the same answers.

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

agent finance_when_large(id: Int) -> String:
    if Payment.where(paid -> paid.id == id + 1000).count() > 0:
        approve Release(id) by "finance"
    else:
        approve Release(id)
    return match Payment.insert(Payment(id, "paid")):
        Ok(saved) -> "paid " + saved.id.to_string()
        Err(_) -> "already paid"

traces: none

server books_api:
    route POST "/mark-large" body Ask -> json String requires authenticated:
        return match Payment.insert(Payment(body.id + 1000, "large")):
            Ok(_) -> "marked"
            Err(_) -> "already marked"

    route GET "/paid" -> json List<Int>:
        return Payment.all().map(paid -> paid.id)

    @approval(role: "manager", risk: "payment", data: "supplier", expires_ms: 900000, max_cost_usd: $0.0, irreversible: true, reviewers: may_repeat)
    route POST "/finance-when-large" body Ask -> json String requires authenticated:
        return finance_when_large(body.id)

    @approval(role: "manager", risk: "payment", data: "supplier", expires_ms: 900000, max_cost_usd: $0.0, irreversible: true, reviewers: different)
    route POST "/two-signatures" body Ask -> json String requires authenticated:
        return two_signatures(body.id)

    @approval(role: "manager", risk: "payment", data: "supplier", expires_ms: 900000, max_cost_usd: $0.0, irreversible: true, reviewers: may_repeat)
    route POST "/manager-then-finance" body Ask -> json String requires authenticated:
        return manager_then_finance(body.id)
"#;

/// Which server a test runs the program on.
#[derive(Clone, Copy, Debug)]
enum On {
    Serve,
    Built,
}

const BOTH: [On; 2] = [On::Serve, On::Built];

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

fn books(on: On) -> Books {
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
    let mut command = match on {
        On::Serve => {
            let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
            command.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).current_dir(dir.path());
            command
        }
        On::Built => serve_support::built_server(dir.path()),
    };
    command
        .env("CORVID_SERVE_DATA_DIR", &data)
        .env("CORVID_CSRF_SECRET", serve_support::CSRF_SECRET)
        .env("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id")
        .env("CORVID_PUBLIC_URL", "http://127.0.0.1")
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
    for on in BOTH {
        let books = books(on);
        let first = books.ask("/two-signatures", 1);
        let (status, waits) = books.decide(&first, "approve", &books.mo);
        assert_eq!(status, 202, "{on:?}: {waits}");
        let second = next_step(&waits);

        let (status, refused) = books.decide(&second, "approve", &books.mo);
        assert_eq!((status, &refused["error"]), (403, &json!("reviewer_decided_earlier_step")), "{on:?}: {refused}");
        assert_eq!(refused["detail"], "You approved an earlier step of this request (SignOff). It needs a different person.", "{on:?}: {refused}");

        let (status, done) = books.decide(&second, "approve", &books.ann);
        assert_eq!((status, &done["result"]), (200, &json!("paid 1")), "{on:?}: {done}");
    }
}

/// A denial runs nothing, so under `reviewers: different` the reviewer of
/// an earlier step may still deny a later one.
#[test]
fn the_reviewer_of_an_earlier_step_may_deny_a_later_one() {
    for on in BOTH {
        let books = books(on);
        let first = books.ask("/two-signatures", 2);
        let (_, waits) = books.decide(&first, "approve", &books.mo);
        let second = next_step(&waits);
        let (status, denied) = books.decide(&second, "deny", &books.mo);
        assert_eq!((status, &denied["status"]), (200, &json!("denied")), "{on:?}: {denied}");
    }
}

/// `approve FinanceSignOff(id) by "finance"`: that step waits for a
/// finance reviewer. A manager, who approved the first step, may not
/// approve it, because they do not hold the role; finance may.
#[test]
fn a_step_named_by_a_role_waits_for_that_roles_reviewers() {
    for on in BOTH {
        let books = books(on);
        let first = books.ask("/manager-then-finance", 3);
        let (status, refused_first) = books.decide(&first, "approve", &books.fay);
        assert_eq!(status, 403, "finance does not decide the manager's step: {refused_first} ({on:?})");
        let (status, waits) = books.decide(&first, "approve", &books.mo);
        assert_eq!(status, 202, "{on:?}: {waits}");
        let second = next_step(&waits);

        let (status, refused) = books.decide(&second, "approve", &books.ann);
        assert_eq!(status, 403, "a manager does not decide the finance step: {refused}");
        let (status, done) = books.decide(&second, "approve", &books.fay);
        assert_eq!((status, &done["result"]), (200, &json!("paid 3")), "{on:?}: {done}");
    }
}

/// The facts change while a request waits for a manager, and the same
/// `approve` now asks finance. The manager's approval does not stand for
/// finance's: nothing runs, and the answer says whose approval it needs.
/// It once released the payment, because only the call was compared.
#[test]
fn a_managers_approval_does_not_stand_where_finance_is_now_asked() {
    for on in BOTH {
        let books = books(on);
        let small = books.ask("/finance-when-large", 1);
        let (status, done) = books.decide(&small, "approve", &books.mo);
        assert_eq!((status, &done["result"]), (200, &json!("paid 1")), "{on:?}: the manager decides what is still theirs: {done}");

        let waiting = books.ask("/finance-when-large", 2);
        let (status, marked) = books.send("POST", "/mark-large", &json!({"id": 2}).to_string(), &books.clerk);
        assert_eq!((status, &marked), (200, &json!("marked")), "{on:?}");
        let (status, refused) = books.decide(&waiting, "approve", &books.mo);
        assert_eq!((status, &refused["error"]), (409, &json!("approval_changed")), "{on:?}: {refused}");
        assert_eq!(
            refused["detail"],
            "`Release(2)` now needs the approval of `finance`, and it was put before `manager`, so nothing ran. Deny this approval and ask the person to send the request again.",
            "{on:?}: {refused}"
        );
        let (_, paid) = books.send("GET", "/paid", "", &books.clerk);
        assert_eq!(paid, json!([1, 1002]), "{on:?}: payment 2 was not made");
    }
}
