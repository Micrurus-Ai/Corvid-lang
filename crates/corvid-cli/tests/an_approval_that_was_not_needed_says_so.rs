//! A request that ran without needing its approval is recorded as
//! `not_needed`, for everyone who reads it, on `corvid serve` and on a
//! built server alike
//! (`docs/proposals/an-approval-that-was-not-needed-says-so.md`).
//!
//! Two people ask for the same loan to be marked lost. A reviewer approves
//! the first, which deletes the loan, and then the second, whose request
//! returns early and never reaches its `approve`. The reviewer was told
//! `not_needed`; the person who asked read `denied`, of a request nobody
//! denied and which ran. Each test starts the real `corvid` and the server
//! it builds, over a real database.

mod serve_support;

use serde_json::{json, Value};
use std::path::Path;
use std::process::{Child, Command};

const LOANS: &str = r#"identity school:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        student: "desk.view"
        technician: "desk.view, approvals.decide"

database desk:
    engine: sqlite
    location: "desk.sqlite"

table Loan:
    key id: Int
    item: String

action lend(id: Int, item: String) -> String requires permission("desk.view"):
    return match Loan.insert(Loan(id, item)):
        Ok(saved) -> "lent " + saved.item
        Err(_) -> "already lent"

agent marked_lost(id: Int) -> String:
    if Loan.get(id) == None:
        return "There is no such loan"
    approve MarkLost(id)
    return match Loan.get(id):
        None -> "There is no such loan"
        Some(found) -> match Loan.delete(found):
            Ok(gone) -> gone.item + " was marked lost and the loan closed"
            Err(_) -> "Someone changed the loan first"

@approval(role: "technician", risk: "write-off", data: "lab equipment loan", expires_ms: 900000, max_cost_usd: $0.0, irreversible: true)
action mark_lost(id: Int) -> String requires permission("desk.view"):
    return marked_lost(id)

traces: none

server loan_desk:
    route GET "/loans/{id: Int}" -> json String:
        return match Loan.get(path.id):
            Some(loan) -> loan.item
            None -> "no such loan"
"#;

struct Guard(Child);

impl Drop for Guard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// A server of [`LOANS`] in a directory of its own, with two technicians
/// and a student.
struct Desk {
    _server: Guard,
    port: u16,
    tess: Vec<(String, String)>,
    tom: Vec<(String, String)>,
    sam: Vec<(String, String)>,
    _dir: tempfile::TempDir,
}

fn corvid(dir: &Path, args: &[&str]) {
    let out = Command::new(env!("CARGO_BIN_EXE_corvid")).args(args).current_dir(dir).output().unwrap();
    assert!(out.status.success(), "corvid {args:?}: {}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
}

fn desk(built: bool) -> Desk {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), LOANS).unwrap();
    corvid(dir.path(), &["migrate", "plan", "main.cor"]);
    corvid(dir.path(), &["migrate", "up", "--database", "desk.sqlite"]);
    let data = dir.path().join("state");
    std::fs::create_dir_all(&data).unwrap();
    let tess = serve_support::seed_actor(&data, "tess", "technician");
    let tom = serve_support::seed_actor(&data, "tom", "technician");
    let sam = serve_support::seed_actor(&data, "sam", "student");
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
        .env("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret");
    let (child, port) = serve_support::serve_on_its_own_port(&mut command);
    Desk { _server: Guard(child), port, tess, tom, sam, _dir: dir }
}

impl Desk {
    fn send(&self, method: &str, path: &str, body: &str, who: &[(String, String)]) -> (u16, Value) {
        let (status, _, answer) = serve_support::request(self.port, method, path, body, who).expect("the server answers");
        (status, answer)
    }

    /// The page a browser signed in as `who` is shown for `method path`.
    fn page(&self, method: &str, path: &str, who: &[(String, String)]) -> (u16, Value) {
        let (status, page) = self.send(method, path, "", &serve_support::with(who, ("Accept", "text/html")));
        (status, json!(page.as_str().unwrap_or_else(|| panic!("a page, not {page}"))))
    }

    /// The approval and the execution on the record of the call that
    /// approval `id` held, as `who` reads their own activity.
    fn recorded(&self, id: &str, who: &[(String, String)]) -> (u16, Value) {
        let (status, feed) = self.send("GET", "/__activity", "", who);
        let entries = feed["activity"].as_array().unwrap_or_else(|| panic!("a feed, not {feed}"));
        let entry = entries.iter().find(|entry| entry["approval"]["id"] == id).unwrap_or_else(|| panic!("an entry for {id} in {feed}"));
        (
            status,
            json!({
                "approval": entry["approval"]["status"],
                "reviewer": entry["approval"]["reviewer"],
                "execution": entry["execution"]["status"],
            }),
        )
    }
}

/// What a server answers as tess and sam each ask for loan 1 to be marked
/// lost and tom approves both: tess's deletes the loan, and sam's then
/// returns without reaching its `approve`. Each answer is kept whole for
/// the assertions and without ids and times for comparing.
fn as_answered(desk: &Desk) -> Vec<(String, u16, Value, Value)> {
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
    let (tess, tom, sam) = (&desk.tess, &desk.tom, &desk.sam);
    let id_of = |answer: &Value| answer["approval_id"].as_str().unwrap_or_else(|| panic!("an approval id in {answer}")).to_string();

    said("the loan is made", desk.send("POST", "/actions/lend", r#"{"id":1,"item":"Microscope"}"#, tess));
    let hers = id_of(&said("tess asks", desk.send("POST", "/actions/mark_lost", r#"{"id":1}"#, tess)));
    let his = id_of(&said("sam asks", desk.send("POST", "/actions/mark_lost", r#"{"id":1}"#, sam)));
    said("tom approves tess's request", desk.send("POST", &format!("/__approvals/{hers}/approve"), "", tom));
    said("the loan is gone", desk.send("GET", "/loans/1", "", &[]));
    said("tom approves sam's request", desk.send("POST", &format!("/__approvals/{his}/approve"), "", tom));
    said("sam reads his request", desk.send("GET", &format!("/__approvals/{his}"), "", sam));
    said("sam reads his request as a page", desk.page("GET", &format!("/__approvals/{his}"), sam));
    said("tom reads sam's request", desk.send("GET", &format!("/__approvals/{his}"), "", tom));
    said("sam reads the record of his call", desk.recorded(&his, sam));
    said("sam's request cannot be approved again", desk.send("POST", &format!("/__approvals/{his}/approve"), "", tom));
    said("tom is shown that as a page", desk.page("POST", &format!("/__approvals/{his}/approve"), tom));
    said("sam's request cannot be denied either", desk.send("POST", &format!("/__approvals/{his}/deny"), "", tom));
    said("tess reads hers, which was approved", desk.send("GET", &format!("/__approvals/{hers}"), "", tess));
    said("nothing waits", desk.send("GET", "/__approvals", "", tom));
    answers
}

/// What `corvid serve` must answer at each step.
fn says_what_happened(answers: &[(String, u16, Value, Value)]) {
    let answer = |what: &str| answers.iter().find(|(said, ..)| said == what).map(|(_, status, body, _)| (*status, body.clone())).unwrap_or_else(|| panic!("{what}"));

    assert_eq!((answer("tess asks").0, answer("sam asks").0), (202, 202));
    let (status, hers) = answer("tom approves tess's request");
    assert_eq!((status, &hers["status"], &hers["result"]), (200, &json!("approved"), &json!("Microscope was marked lost and the loan closed")), "{hers}");

    // The reviewer is told that sam's request needed no approval.
    let (status, told) = answer("tom approves sam's request");
    assert_eq!((status, &told["status"], &told["result"]), (200, &json!("not_needed"), &json!("There is no such loan")), "{told}");

    // The person who asked reads the same: nobody denied it, and it ran.
    let (status, own) = answer("sam reads his request");
    assert_eq!(status, 200, "{own}");
    assert_eq!((&own["status"], &own["ran"], &own["result"]), (&json!("not_needed"), &json!("yes"), &json!("There is no such loan")), "{own}");
    assert_eq!(own["detail"], "This ran without needing approval, so nobody approved or denied it.", "{own}");
    // Still not what the program computed for the reviewer.
    assert!(own.get("arguments").is_none(), "{own}");

    // The page says it in words, and does not send them to ask again.
    let (status, page) = answer("sam reads his request as a page");
    let page = page.as_str().unwrap().to_string();
    assert_eq!(status, 200, "{page}");
    assert!(page.contains("<h1>Done</h1>") && page.contains("Mark lost has run. It turned out not to need approval, so there is no need to send it again."), "{page}");
    assert!(page.contains("It returned: There is no such loan"), "{page}");
    assert!(!page.contains("not approved") && !page.contains("did not run") && !page.contains("not_needed"), "{page}");

    // The reviewer who comes back reads the same status.
    let (_, whole) = answer("tom reads sam's request");
    assert_eq!((&whole["status"], &whole["ran"], &whole["arguments"]), (&json!("not_needed"), &json!("yes"), &json!([1])), "{whole}");

    // The record of the call says the same, and that it ran.
    let (_, record) = answer("sam reads the record of his call");
    assert_eq!(record, json!({"approval": "not_needed", "reviewer": "tom", "execution": "succeeded"}));

    // It is decided: it cannot be run a second time, and the refusal says
    // how it ended, in its status and in words.
    for again in ["sam's request cannot be approved again", "sam's request cannot be denied either"] {
        let (status, refused) = answer(again);
        assert_eq!((status, &refused["error"], &refused["status"]), (409, &json!("approval_already_decided"), &json!("not_needed")), "{refused}");
        assert_eq!(refused["ran"], "yes", "{refused}");
        assert_eq!(refused["detail"], "This request already ran without needing approval, so there is nothing to decide.", "{refused}");
    }
    let (status, page) = answer("tom is shown that as a page");
    let page = page.as_str().unwrap().to_string();
    assert_eq!(status, 409, "{page}");
    assert!(page.contains("This request already ran without needing approval, so there is nothing to decide.") && !page.contains("approval_already_decided"), "{page}");

    // An approved request reads as it always has.
    let (_, hers) = answer("tess reads hers, which was approved");
    assert_eq!((&hers["status"], &hers["ran"]), (&json!("approved"), &json!("yes")), "{hers}");
    assert!(hers.get("detail").is_none(), "{hers}");
    assert_eq!(answer("nothing waits").1, json!({"approvals": []}));
}

#[test]
fn a_request_that_ran_without_its_approval_reads_not_needed_on_corvid_serve() {
    says_what_happened(&as_answered(&desk(false)));
}

#[test]
fn a_request_that_ran_without_its_approval_reads_not_needed_on_both_servers() {
    let served = as_answered(&desk(false));
    says_what_happened(&served);
    let built = as_answered(&desk(true));
    assert_eq!(served.len(), built.len());
    for ((what, status, _, served), (_, built_status, _, built)) in served.iter().zip(&built) {
        assert_eq!((status, served), (built_status, built), "{what}");
    }
}
