//! A request held for approval does what comes before each `approve` once,
//! however many approvals it waits for, across a restart, on every server
//! (`docs/proposals/an-approval-step-runs-once-and-names-who-may-approve.md`).
//!
//! Each approval runs the held request again from its start. Before the
//! last approved step, every table read and write, tool call and model
//! call is served from the request's record, written as each call
//! finished; after it, the work runs. So a row written before an
//! `approve` is written once. A request whose work before an approved step
//! would now differ is refused with `409 work_before_approval_changed`,
//! and nothing runs.
//!
//! Each test starts the real `corvid` and the server it builds, over a
//! real database. `corvid serve` runs the request in the interpreter, and
//! the built server in native code; each test runs the same steps on both.

mod serve_support;

use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

const LEDGER: &str = r#"database desk:
    engine: sqlite
    location: "desk.sqlite"

table Ledger:
    key id: Int numbered
    note: String

identity staff:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        helper: "payouts.ask"
        manager: "approvals.decide"

type Ask:
    id: Int

agent pay_out(id: Int) -> String:
    seen = Ledger.all().count()
    asked = Ledger.add("asked for " + id.to_string() + " after " + seen.to_string())
    approve CheckAccount(id)
    atomic:
        checked = Ledger.add("checked " + id.to_string())
    approve SendMoney(id)
    paid = Ledger.add("paid " + id.to_string())
    return "paid " + id.to_string()

traces: none

server desk_api:
    @approval(role: "manager", risk: "payout", data: "account", expires_ms: 900000, max_cost_usd: $0.0, irreversible: true)
    route POST "/payouts" body Ask -> json String requires authenticated:
        return pay_out(body.id)

    route GET "/ledger" -> json Int:
        return Ledger.all().count()
"#;

struct Guard(Child);

impl Drop for Guard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// A project of `program` with its database made, and a helper who asks
/// and a manager who decides. Servers are started on it, and started
/// again, by [`Desk::start`].
struct Desk {
    dir: tempfile::TempDir,
    data: PathBuf,
    helper: Vec<(String, String)>,
    manager: Vec<(String, String)>,
    built: bool,
    server: Option<(Guard, u16)>,
}

fn corvid(dir: &Path, args: &[&str]) {
    let out = Command::new(env!("CARGO_BIN_EXE_corvid")).args(args).current_dir(dir).output().unwrap();
    assert!(out.status.success(), "corvid {args:?}: {}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
}

fn desk(built: bool) -> Desk {
    desk_of(built, LEDGER)
}

/// A desk running `program` in place of the ledger.
fn desk_of(built: bool, program: &str) -> Desk {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), program).unwrap();
    corvid(dir.path(), &["migrate", "plan", "main.cor"]);
    corvid(dir.path(), &["migrate", "up", "--database", "desk.sqlite"]);
    let data = dir.path().join("state");
    std::fs::create_dir_all(&data).unwrap();
    let helper = serve_support::seed_actor(&data, "hana", "helper");
    let manager = serve_support::seed_actor(&data, "mo", "manager");
    let mut desk = Desk { dir, data, helper, manager, built, server: None };
    desk.start();
    desk
}

/// The servers the tests run on: `corvid serve`, then a built server.
fn servers() -> Vec<bool> {
    vec![false, true]
}

impl Desk {
    /// Start the server, stopping the one running first: a restart, on the
    /// same data directory, of the program as `main.cor` now reads.
    fn start(&mut self) {
        self.server = None;
        let mut command = if self.built {
            serve_support::built_server(self.dir.path())
        } else {
            let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
            command.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).current_dir(self.dir.path());
            command
        };
        command
            .env("CORVID_SERVE_DATA_DIR", &self.data)
            .env("CORVID_CSRF_SECRET", serve_support::CSRF_SECRET)
            .env("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id")
            .env("CORVID_PUBLIC_URL", "http://127.0.0.1")
            .env("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret")
            .stderr(Stdio::null());
        let (child, port) = serve_support::serve_on_its_own_port(&mut command);
        self.server = Some((Guard(child), port));
    }

    fn send(&self, method: &str, path: &str, body: &str, who: &[(String, String)]) -> (u16, Value) {
        let port = self.server.as_ref().expect("a server runs").1;
        let (status, _, answer) = serve_support::request(port, method, path, body, who).expect("the server answers");
        (status, answer)
    }

    fn ask(&self) -> String {
        let (status, asked) = self.send("POST", "/payouts", r#"{"id":1}"#, &self.helper);
        assert_eq!(status, 202, "{asked}");
        asked["approval_id"].as_str().unwrap_or_else(|| panic!("an approval id in {asked}")).to_string()
    }

    fn approve(&self, id: &str) -> (u16, Value) {
        self.send("POST", &format!("/__approvals/{id}/approve"), "", &self.manager)
    }

    fn rows(&self) -> Value {
        self.send("GET", "/ledger", "", &[]).1
    }

    /// How many requests' records the store holds.
    fn records(&self) -> i64 {
        let store = rusqlite::Connection::open(self.data.join("held_requests.sqlite")).unwrap();
        store.query_row("select count(distinct record_key) from held_calls", [], |row| row.get(0)).unwrap()
    }
}

/// A request with two approvals writes its row before the first `approve`
/// once, the row between the steps once, and the row after the last once:
/// three rows. Before, each approval ran the request from its start and
/// wrote the earlier rows again, six in all, and its second run read its
/// own first row and asked with other values.
#[test]
fn what_comes_before_each_approval_is_done_once() {
    for built in servers() {
        let desk = desk(built);
        let first = desk.ask();
        assert_eq!(desk.rows(), json!(1), "asking writes the row before the first approval");
        let (status, approved) = desk.approve(&first);
        assert_eq!(status, 202, "{approved}");
        assert_eq!(desk.rows(), json!(2), "approving the first step writes only the row between the steps: {approved}");
        let second = approved["next_approval"]["id"].as_str().unwrap_or_else(|| panic!("a next step in {approved}")).to_string();
        let (status, done) = desk.approve(&second);
        assert_eq!((status, &done["result"]), (200, &json!("paid 1")), "{done}");
        assert_eq!(desk.rows(), json!(3), "each row is written once");
        assert_eq!(desk.records(), 0, "the record goes with the last step");
    }
}

/// A server that restarts between the steps reads the record from the data
/// directory, and still does nothing twice.
#[test]
fn a_restart_between_the_steps_does_nothing_twice() {
    for built in servers() {
        let mut desk = desk(built);
        let first = desk.ask();
        let (_, approved) = desk.approve(&first);
        let second = approved["next_approval"]["id"].as_str().unwrap_or_else(|| panic!("a next step in {approved}")).to_string();
        desk.start();
        let (status, done) = desk.approve(&second);
        assert_eq!((status, &done["result"]), (200, &json!("paid 1")), "{done}");
        assert_eq!(desk.rows(), json!(3));
    }
}

/// The same request asked again while it waits joins the approval of the
/// first, and keeps no record of its own: only the first request's record
/// is linked, and approving runs from it.
#[test]
fn a_request_that_joins_a_waiting_approval_keeps_no_record_of_its_own() {
    for built in servers() {
        let desk = desk(built);
        let first = desk.ask();
        assert_eq!(desk.ask(), first, "the same request asked again joins the approval that waits");
        assert_eq!(desk.records(), 1, "the record of the request that joined is dropped");
    }
}

/// The same request asked again while it waits does nothing before it joins
/// the approval that waits: the row before the `approve` is written once,
/// and approving both steps writes one row each. Before, the second asking
/// ran the request from its start, wrote the row again, and only then found
/// the approval waiting and joined it (readiness item 349).
#[test]
fn a_request_asked_again_while_it_waits_does_nothing_before_it_joins() {
    for built in servers() {
        let desk = desk(built);
        let first = desk.ask();
        assert_eq!(desk.rows(), json!(1));
        assert_eq!(desk.ask(), first, "the same request asked again joins the approval that waits");
        assert_eq!(desk.rows(), json!(1), "asking again writes nothing before it joins");
        assert_eq!(desk.records(), 1, "only the first request's record is kept");
        let (status, approved) = desk.approve(&first);
        assert_eq!(status, 202, "{approved}");
        let second = approved["next_approval"]["id"].as_str().unwrap_or_else(|| panic!("a next step in {approved}")).to_string();
        // Asked again while the second step waits, it joins that step.
        assert_eq!(desk.ask(), second, "a request asked again joins the step that waits");
        assert_eq!(desk.rows(), json!(2), "asking again between the steps writes nothing");
        let (status, done) = desk.approve(&second);
        assert_eq!((status, &done["result"]), (200, &json!("paid 1")), "{done}");
        assert_eq!(desk.rows(), json!(3), "one run: each row is written once");
    }
}

/// A program changed while a request waits, so that what the request does
/// before its approved step would now be done differently, is refused:
/// nothing runs, and the approval stays pending to be denied.
#[test]
fn work_before_an_approved_step_that_would_now_differ_is_refused() {
    for built in servers() {
        let mut desk = desk(built);
        let first = desk.ask();
        std::fs::write(desk.dir.path().join("main.cor"), LEDGER.replace("\"asked for \"", "\"wanted \"")).unwrap();
        desk.start();
        let (status, refused) = desk.approve(&first);
        assert_eq!((status, &refused["error"], &refused["approval_status"]), (409, &json!("work_before_approval_changed"), &json!("pending")), "{refused}");
        assert!(refused["detail"].as_str().is_some_and(|detail| detail.contains("before `CheckAccount`") && detail.contains("`Ledger.add`")), "{refused}");
        assert_eq!(desk.rows(), json!(1), "nothing ran");
    }
}

/// An account read before an `approve` and again after it, with a row
/// written from each reading.
const ACCOUNTS: &str = r#"
table Account:
    key id: Int
    holder: String
"#;

/// The ledger, paying whoever holds the account when it pays.
fn account_ledger() -> String {
    let accounts = ACCOUNTS.replace("\r\n", "\n");
    let program = LEDGER.replace("\r\n", "\n");
    let agent = program.find("agent pay_out").expect("the agent");
    let traces = program.find("traces: none").expect("the end of the agent");
    let paying = r#"agent pay_out(id: Int) -> String:
    before = holder_of(id)
    approve CheckAccount(id)
    atomic:
        checked = Ledger.add("checked " + before)
    approve SendMoney(id)
    paid_to = holder_of(id)
    paid = Ledger.add("paid " + paid_to)
    return "checked " + before + ", paid " + paid_to

agent holder_of(id: Int) -> String:
    return match Account.get(id):
        Some(account) -> account.holder
        None -> "nobody"

"#;
    format!("{}{}\n\n{}{}", &program[..agent], accounts.trim(), paying, &program[traces..])
}

/// A row read again after an `approve` is the row as it is then, not as it
/// was when the request was asked. A holder renamed while the request waited
/// was read fresh before the `approve`, and the old name was then read again
/// after it, so what was written was the name no longer there. Where the request
/// writes the table between its steps, the second approval's run goes on from
/// what the first one's read, and not from what was read when it was asked,
/// which refused the second step as work that changed.
#[test]
fn a_row_read_after_an_approval_is_the_row_as_it_is() {
    let reads = account_ledger();
    let checked = "        checked = Ledger.add(\"checked \" + before)\n";
    let writes = reads.replace(checked, &format!("{checked}        kept = Account.insert(Account(id + 100, before))\n"));
    assert_ne!(reads, writes);
    for (built, program) in servers().into_iter().flat_map(|built| [(built, &reads), (built, &writes)]) {
        let desk = desk_of(built, program);
        let database = rusqlite::Connection::open(desk.dir.path().join("desk.sqlite")).unwrap();
        database.execute("insert into \"Account\" (\"id\", \"holder\", \"revision\") values (1, 'Ama', 1)", []).unwrap();
        let first = desk.ask();
        database.execute("update \"Account\" set \"holder\" = 'Bea', \"revision\" = 2", []).unwrap();
        let (status, approved) = desk.approve(&first);
        assert_eq!(status, 202, "{approved}");
        let second = approved["next_approval"]["id"].as_str().unwrap_or_else(|| panic!("a next step in {approved}")).to_string();
        let (status, done) = desk.approve(&second);
        assert_eq!((status, &done["result"]), (200, &json!("checked Bea, paid Bea")), "built: {built}, {program}: {done}");
        assert_eq!(desk.rows(), json!(2), "one row for each step");
    }
}

/// Whether a built server reserves a request's run when it starts, so the
/// same request sent at the same moment waits and joins it. Both servers
/// do (readiness item 371), so the test below runs on both.
const BUILT_SERVER_RESERVES_A_RUN: bool = true;

/// The ledger, with work before its first `approve` that takes long enough
/// for two requests sent together to both be doing it.
fn slow_ledger() -> String {
    let slow = "    turns = 0\n    while turns < 200000:\n        turns = turns + 1\n    seen = Ledger.all().count()\n";
    let program = LEDGER.replace("\r\n", "\n");
    assert!(program.contains("    seen = Ledger.all().count()\n"));
    program.replace("    seen = Ledger.all().count()\n", slow)
}

/// Two of the same request sent at the same moment, before either waits
/// for approval: one runs, the other waits for it and joins the approval it
/// reaches. The row before the `approve` is written once, and both are
/// answered with the same approval. Before, both passed the check for a
/// waiting approval, both wrote the row, and only at the `approve` did the
/// second join the first (readiness item 371).
#[test]
fn the_same_request_sent_at_once_does_its_work_before_the_approval_once() {
    let program = slow_ledger();
    for built in servers().into_iter().filter(|built| !built || BUILT_SERVER_RESERVES_A_RUN) {
        let desk = desk_of(built, &program);
        let start = std::sync::Barrier::new(2);
        let (first, second) = std::thread::scope(|scope| {
            let ask = || {
                start.wait();
                desk.send("POST", "/payouts", r#"{"id":1}"#, &desk.helper)
            };
            let first = scope.spawn(ask);
            let second = scope.spawn(ask);
            (first.join().unwrap(), second.join().unwrap())
        });
        assert_eq!((first.0, second.0), (202, 202), "{} / {}", first.1, second.1);
        assert_eq!(first.1["approval_id"], second.1["approval_id"], "both are answered with one approval");
        assert_eq!(desk.rows(), json!(1), "the work before the approval is done once");
        assert_eq!(desk.records(), 1, "only the request that ran keeps a record");
        let id = first.1["approval_id"].as_str().unwrap().to_string();
        let (status, approved) = desk.approve(&id);
        assert_eq!(status, 202, "{approved}");
        assert_eq!(desk.rows(), json!(2), "approving runs from the one record");
    }
}
