//! A request that reaches two `approve` statements is shown to a reviewer
//! one step at a time, held between them, on `corvid serve` and on a built
//! server alike (`docs/proposals/several-approvals-in-one-request.md`).
//!
//! The same steps run against each server, each in a directory of its
//! own, and every status and body is compared, with what differs between
//! any two runs (ids and times) taken out. Each test starts the real
//! `corvid` and the server it builds, over a real database.

mod serve_support;

use serde_json::{json, Value};
use std::path::Path;
use std::process::{Child, Command, Stdio};

const PAYOUTS: &str = r#"database desk:
    engine: sqlite
    location: "desk.sqlite"

table Payout:
    key id: Int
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
    approve CheckAccount(id)
    approve SendMoney(id)
    return match Payout.insert(Payout(id, "paid")):
        Ok(saved) -> "paid " + saved.id.to_string()
        Err(_) -> "already paid"

traces: none

server desk_api:
    @approval(role: "manager", risk: "payout", data: "account", expires_ms: 900000, max_cost_usd: $0.0, irreversible: true)
    route POST "/payouts" body Ask -> json String requires authenticated:
        return pay_out(body.id)

    route GET "/payouts/{id: Int}" -> json String:
        return match Payout.get(path.id):
            Some(payout) -> payout.note
            None -> "not paid"
"#;

struct Guard(Child);

impl Drop for Guard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// A server of [`PAYOUTS`] in a directory of its own, with a helper who
/// asks and a manager who decides.
struct Desk {
    _server: Guard,
    port: u16,
    helper: Vec<(String, String)>,
    manager: Vec<(String, String)>,
    log: std::path::PathBuf,
    data: std::path::PathBuf,
    _dir: tempfile::TempDir,
}

fn corvid(dir: &Path, args: &[&str]) {
    let out = Command::new(env!("CARGO_BIN_EXE_corvid")).args(args).current_dir(dir).output().unwrap();
    assert!(out.status.success(), "corvid {args:?}: {}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
}

fn desk(built: bool) -> Desk {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), PAYOUTS).unwrap();
    corvid(dir.path(), &["migrate", "plan", "main.cor"]);
    corvid(dir.path(), &["migrate", "up", "--database", "desk.sqlite"]);
    let data = dir.path().join("state");
    std::fs::create_dir_all(&data).unwrap();
    // What the server logs, for a test to read.
    let log = dir.path().join("server.log");
    let helper = serve_support::seed_actor(&data, "hana", "helper");
    let manager = serve_support::seed_actor(&data, "mo", "manager");
    let mut command = if built {
        serve_support::built_server(dir.path())
    } else {
        let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
        command.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).current_dir(dir.path());
        command
    };
    command
        .env("CORVID_SERVE_DATA_DIR", &data)
        .env("CORVID_CSRF_SECRET", serve_support::CSRF_SECRET)
        .env("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id")
        .env("CORVID_PUBLIC_URL", "http://127.0.0.1")
        .env("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret")
        .stderr(Stdio::from(std::fs::File::create(&log).unwrap()));
    let (child, port) = serve_support::serve_on_its_own_port(&mut command);
    Desk { _server: Guard(child), port, helper, manager, log, data, _dir: dir }
}

impl Desk {
    fn send(&self, method: &str, path: &str, body: &str, who: &[(String, String)]) -> (u16, Value) {
        let (status, _, answer) = serve_support::request(self.port, method, path, body, who).expect("the server answers");
        (status, answer)
    }

    /// What the server has logged so far.
    fn logged(&self) -> String {
        std::fs::read_to_string(&self.log).unwrap_or_default()
    }
}

/// What a server answers as two payouts are asked for, each stepping
/// through its two approvals: the first approved twice and paid, the
/// second approved once and denied at its second step. Each answer is
/// kept whole for the assertions and without ids and times for comparing.
fn steps_as_answered(desk: &Desk) -> Vec<(String, u16, Value, Value)> {
    fn without_ids(value: &mut Value) {
        match value {
            Value::Object(fields) => {
                for differs in ["id", "approval_id", "created_ms", "updated_ms", "expires_ms", "result_kept_until_ms"] {
                    fields.remove(differs);
                }
                fields.values_mut().for_each(without_ids);
            }
            Value::Array(items) => items.iter_mut().for_each(without_ids),
            Value::String(text) if text.starts_with("/__approvals/") => *text = "/__approvals/<id>".into(),
            _ => {}
        }
    }
    let mut answers = Vec::new();
    let mut said = |what: &str, (status, body): (u16, Value)| -> Value {
        let mut compared = body.clone();
        without_ids(&mut compared);
        answers.push((what.to_string(), status, body.clone(), compared));
        body
    };
    let (helper, manager) = (&desk.helper, &desk.manager);
    let id_of = |answer: &Value, field: &str| answer[field].as_str().unwrap_or_else(|| panic!("an id in `{field}` of {answer}")).to_string();

    // The first payout: both steps approved.
    let first = id_of(&said("the helper asks", desk.send("POST", "/payouts", r#"{"id":1}"#, helper)), "approval_id");
    said("the helper reads their request", desk.send("GET", &format!("/__approvals/{first}"), "", helper));
    said("the helper may not approve the first step", desk.send("POST", &format!("/__approvals/{first}/approve"), "", helper));
    let approved = said("the manager approves the first step", desk.send("POST", &format!("/__approvals/{first}/approve"), "", manager));
    let second = id_of(&approved["next_approval"], "id");
    said("the helper reads their request between the steps", desk.send("GET", &format!("/__approvals/{first}"), "", helper));
    said("the manager lists what waits", desk.send("GET", "/__approvals", "", manager));
    said("the manager reads the first step", desk.send("GET", &format!("/__approvals/{first}"), "", manager));
    said("the manager reads the second step", desk.send("GET", &format!("/__approvals/{second}"), "", manager));
    said("the first step cannot be approved again", desk.send("POST", &format!("/__approvals/{first}/approve"), "", manager));
    said("the helper may not approve the second step", desk.send("POST", &format!("/__approvals/{second}/approve"), "", helper));
    said("nothing is paid between the steps", desk.send("GET", "/payouts/1", "", &[]));
    said("the manager approves the second step", desk.send("POST", &format!("/__approvals/{second}/approve"), "", manager));
    said("the helper reads what it returned", desk.send("GET", &format!("/__approvals/{first}"), "", helper));
    said("it is paid once", desk.send("GET", "/payouts/1", "", &[]));

    // The second payout: denied at its second step.
    let first = id_of(&said("the helper asks again", desk.send("POST", "/payouts", r#"{"id":2}"#, helper)), "approval_id");
    let approved = said("the manager approves its first step", desk.send("POST", &format!("/__approvals/{first}/approve"), "", manager));
    let second = id_of(&approved["next_approval"], "id");
    said("the manager denies its second step", desk.send("POST", &format!("/__approvals/{second}/deny"), "", manager));
    said("the helper reads that it was not approved", desk.send("GET", &format!("/__approvals/{first}"), "", helper));
    said("nothing was paid", desk.send("GET", "/payouts/2", "", &[]));
    said("nothing waits", desk.send("GET", "/__approvals", "", manager));
    answers
}

/// Each `approve` a request reaches is shown to a reviewer in turn, the
/// first is not asked again, and a denial of the second leaves nothing of
/// the request done, on `corvid serve` and a built server alike.
#[test]
fn a_request_with_two_approvals_is_approved_step_by_step_on_both_servers() {
    let served = steps_as_answered(&desk(false));
    let answer = |what: &str| served.iter().find(|(said, ..)| said == what).map(|(_, status, body, _)| (*status, body.clone())).unwrap_or_else(|| panic!("{what}"));

    assert_eq!(answer("the helper asks").0, 202);
    // The first step is approved, and the request waits for the second,
    // shown as it will run.
    let (status, approved) = answer("the manager approves the first step");
    assert_eq!(status, 202, "{approved}");
    assert_eq!((&approved["status"], &approved["next_approval"]["action"], &approved["next_approval"]["arguments"]), (&json!("approved"), &json!("SendMoney"), &json!([1])), "{approved}");
    assert!(approved.get("result").is_none(), "nothing has run to its end: {approved}");
    assert_eq!(approved["detail"], "Approved `CheckAccount(1)`. The request now asks for `SendMoney(1)`, which waits for a reviewer.", "{approved}");
    // The person who asked reads where the request stands, step by step.
    let (_, between) = answer("the helper reads their request between the steps");
    assert_eq!((&between["status"], &between["action"], &between["ran"]), (&json!("pending"), &json!("SendMoney"), &json!("no")), "{between}");
    assert_eq!(between["steps"].as_array().map(Vec::len), Some(2), "{between}");
    assert_eq!((&between["steps"][0]["action"], &between["steps"][0]["status"]), (&json!("CheckAccount"), &json!("approved")), "{between}");
    // Only the second step waits, with what it asks.
    let (_, waiting) = answer("the manager lists what waits");
    let waiting = waiting["approvals"].as_array().cloned().unwrap_or_default();
    assert_eq!(waiting.len(), 1, "{waiting:?}");
    assert_eq!((&waiting[0]["action"], &waiting[0]["arguments"], &waiting[0]["requester_actor_id"]), (&json!("SendMoney"), &json!([1]), &json!("hana")), "{waiting:?}");
    assert_eq!(answer("the manager reads the first step").1["next_approval"]["action"], "SendMoney");
    assert_eq!(answer("the manager reads the second step").1["follows"]["action"], "CheckAccount");
    assert_eq!(answer("the first step cannot be approved again").0, 409);
    assert_eq!(answer("the helper may not approve the second step").0, 403);
    assert_eq!(answer("nothing is paid between the steps").1, json!("not paid"));
    // The second step runs the request to its end; the first is not asked
    // again, and nothing else waits.
    let (status, done) = answer("the manager approves the second step");
    assert_eq!((status, &done["status"], &done["result"]), (200, &json!("approved"), &json!("paid 1")), "{done}");
    let (_, read) = answer("the helper reads what it returned");
    assert_eq!((&read["status"], &read["ran"], &read["result"]), (&json!("approved"), &json!("yes"), &json!("paid 1")), "{read}");
    assert_eq!(answer("it is paid once").1, json!("paid"));
    // A denial of the second step leaves nothing of the request done.
    let (status, denied) = answer("the manager denies its second step");
    assert_eq!((status, &denied["status"]), (200, &json!("denied")), "{denied}");
    let (_, refused) = answer("the helper reads that it was not approved");
    assert_eq!((&refused["status"], &refused["action"], &refused["ran"]), (&json!("denied"), &json!("SendMoney"), &json!("no")), "{refused}");
    assert_eq!(answer("nothing was paid").1, json!("not paid"));
    assert_eq!(answer("nothing waits").1["approvals"], json!([]));

    // A built server answers every step the same.
    let built = steps_as_answered(&desk(true));
    assert_eq!(served.len(), built.len());
    for ((what, status, _, body), (_, built_status, _, built_body)) in served.iter().zip(&built) {
        assert_eq!((status, body), (built_status, built_body), "{what}: corvid serve and the built server answered differently");
    }
}

/// The person's page says, in words, which steps were approved and which
/// waits.
#[test]
fn the_requesters_page_says_which_steps_are_approved() {
    let desk = desk(false);
    let (_, asked) = desk.send("POST", "/payouts", r#"{"id":5}"#, &desk.helper);
    let first = asked["approval_id"].as_str().expect("an approval id").to_string();
    let (status, _) = desk.send("POST", &format!("/__approvals/{first}/approve"), "", &desk.manager);
    assert_eq!(status, 202);
    let as_a_page = serve_support::with(&desk.helper, ("Accept", "text/html"));
    let (status, _, page) = serve_support::request(desk.port, "GET", &format!("/__approvals/{first}"), "", &as_a_page).expect("the server answers");
    assert_eq!(status, 200, "{page}");
    let page = page.as_str().unwrap_or_else(|| panic!("a page, not {page}")).to_string();
    assert!(page.contains("<h1>Waiting for approval</h1>"), "{page}");
    assert!(page.contains("Check account was approved.") && page.contains("Send money is waiting for someone to approve it."), "{page}");
}

/// A request held at its next step has not failed, so neither server logs
/// a failed approval as the request steps through its two approvals.
#[test]
fn a_stop_at_the_next_step_is_not_logged_as_a_failure_on_either_server() {
    for built in [false, true] {
        let desk = desk(built);
        let (_, asked) = desk.send("POST", "/payouts", r#"{"id":7}"#, &desk.helper);
        let first = asked["approval_id"].as_str().expect("an approval id").to_string();
        let (status, approved) = desk.send("POST", &format!("/__approvals/{first}/approve"), "", &desk.manager);
        assert_eq!(status, 202, "{approved}");
        let second = approved["next_approval"]["id"].as_str().expect("the next step's id").to_string();
        let (status, done) = desk.send("POST", &format!("/__approvals/{second}/approve"), "", &desk.manager);
        assert_eq!(status, 200, "{done}");
        let logged = desk.logged();
        let failures: Vec<&str> = logged.lines().filter(|line| line.contains("approval `") && line.contains("failed")).collect();
        let server = if built { "the built server" } else { "corvid serve" };
        assert!(failures.is_empty(), "{server} logged a failed approval where nothing failed: {failures:#?}");
    }
}

/// A built server decides a step by running the held request again in a
/// run of its own. That run stops at the request's next `approve` and
/// says so on its grant line, which the runner decides by: nothing failed,
/// so it says nothing else, where it once said the approval had failed.
#[test]
fn a_held_run_that_stops_at_the_next_step_says_only_that() {
    use corvid_runtime::ffi_bridge::held_run_exports::{GrantSeen, HeldRun, GRANT_LINE, HELD_RUN_ENV};
    let desk = desk(true);
    let (_, asked) = desk.send("POST", "/payouts", r#"{"id":7}"#, &desk.helper);
    let id = asked["approval_id"].as_str().expect("an approval id");
    let held = corvid_runtime::held_requests::HeldRequestStore::open(&desk.data).unwrap().get(id).unwrap().expect("the request is held");
    // The handlers `corvid build` made, which the server starts.
    let runner = desk._dir.path().join("target").join("bin").join(if cfg!(windows) { "main-routes.exe" } else { "main-routes" });
    let run = HeldRun { record_key: None,
        handler: held.agent,
        arguments: held.arguments,
        granted: vec![("CheckAccount".into(), vec![json!(7)])],
        decided_by: Default::default(),
        next_id: format!("{id}-step-2"),
        check: false,
        kept: Vec::new(),
    };
    let mut child = Command::new(&runner)
        .env(HELD_RUN_ENV, "1")
        .env("CORVID_SERVE_DATA_DIR", &desk.data)
        .current_dir(desk._dir.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    {
        use std::io::Write;
        writeln!(child.stdin.take().unwrap(), "{}", serde_json::to_string(&run).unwrap()).unwrap();
    }
    let out = child.wait_with_output().unwrap();
    let said = String::from_utf8_lossy(&out.stderr);
    // One line after each `approve`; the runner decides by the last.
    let seen: GrantSeen = said
        .lines()
        .filter_map(|line| line.strip_prefix(GRANT_LINE))
        .last()
        .map(|seen| serde_json::from_str(seen).unwrap())
        .unwrap_or_else(|| panic!("the run says what its approver saw: {said}"));
    assert_eq!((seen.answered, seen.next), (1, Some(("SendMoney".into(), vec![json!(7)]))), "{said}");
    let other: Vec<&str> = said.lines().filter(|line| !line.starts_with(GRANT_LINE)).collect();
    assert!(other.is_empty(), "the run says nothing but what its approver saw: {other:#?}");
}
