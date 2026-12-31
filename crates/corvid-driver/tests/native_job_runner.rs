//! Native durable jobs ND-2: `corvid build --target=jobs` compiles a
//! program into one job runner that runs whichever agent its durable job
//! names. It decodes the job's arguments by the agent's parameter types
//! through the public JSON mapping and records the job's outcome for its
//! worker. For every payload, refused or run, that outcome is exactly the
//! one the interpreter's executor returns for the same job.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use corvid_runtime::queue::{DurableQueueRuntime, QueueJob};
use corvid_runtime::worker_pool::JobOutcome;
use corvid_vm::{DefaultJobRuntimeExecutor, JobRuntimeExecutor};
use serde_json::{json, Value};

const PROGRAM: &str = r#"
identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        admin: "cards.delete"

type Ticket:
    id: Int
    text: String

type Sorted:
    ticket: Ticket
    urgent: Bool
    weight: Float

agent sort(ticket: Ticket, urgent: Bool, weight: Float) -> Sorted:
    return Sorted(ticket, urgent, weight * 2.0)

agent total(tickets: List<Ticket>) -> Int:
    sum = 0
    for ticket in tickets:
        sum = sum + ticket.id
    return sum

agent first_text(tickets: List<Ticket>) -> Option<String>:
    for ticket in tickets:
        return Some(ticket.text)
    return None

agent tidy(note: String) -> Nothing:
    return

action archive(card: Int) -> Int requires permission("cards.delete"):
    return card
"#;

struct Built {
    dir: tempfile::TempDir,
    runner: PathBuf,
    ir: Arc<corvid_ir::IrFile>,
}

fn build() -> Built {
    let dir = tempfile::tempdir().expect("tempdir");
    let source = dir.path().join("tickets.cor");
    std::fs::write(&source, PROGRAM).unwrap();
    let ir = corvid_driver::compile_to_ir_with_config_at_path(PROGRAM, &source, None).unwrap_or_else(|d| panic!("{d:#?}"));
    corvid_test_paths::linked_test_tools_staticlib();
    let built = corvid_driver::build_job_runner_to_disk(&source, &[]).expect("job runner builds");
    assert!(built.diagnostics.is_empty(), "{:#?}", built.diagnostics);
    let runner = built.output_path.expect("a runner");
    assert!(runner.file_name().unwrap().to_string_lossy().starts_with("tickets-jobs"), "{}", runner.display());
    Built { dir, runner, ir: Arc::new(ir) }
}

/// The outcome the runner records for `job`, and what it printed.
fn run_natively(built: &Built, queue: &Path, job: &QueueJob) -> (JobOutcome, String, Option<i32>) {
    let record = built.dir.path().join(format!("{}.json", job.id));
    let output = Command::new(&built.runner)
        .env("CORVID_JOB_QUEUE", queue)
        .env("CORVID_JOB_ID", &job.id)
        .env("CORVID_JOB_OUTCOME", &record)
        .env_remove("CORVID_TRACE_PATH")
        .output()
        .expect("run the job runner");
    let text = std::fs::read_to_string(&record).unwrap_or_else(|_| {
        panic!("no outcome recorded: {:?}\nstderr: {}", output.status, String::from_utf8_lossy(&output.stderr))
    });
    let outcome = serde_json::from_str(&text).unwrap_or_else(|e| panic!("{e}: {text}"));
    (outcome, String::from_utf8_lossy(&output.stdout).trim().to_string(), output.status.code())
}

/// The outcome the interpreter's executor returns for `job`.
async fn run_interpreted(ir: &Arc<corvid_ir::IrFile>, job: &QueueJob) -> JobOutcome {
    let executor = DefaultJobRuntimeExecutor::new(ir.clone());
    let job = job.clone();
    tokio::task::spawn_blocking(move || executor.execute(&corvid_runtime::Runtime::builder().build(), &job))
        .await
        .unwrap()
        .expect("the executor runs")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn every_job_has_the_outcome_the_interpreter_gives_it() {
    let built = build();
    let queue_path = built.dir.path().join("queue.db");
    let queue = DurableQueueRuntime::open(&queue_path).expect("queue");
    let archive = {
        let id = built.ir.actions[0].agent;
        built.ir.agents.iter().find(|agent| agent.id == id).unwrap().name.clone()
    };
    let ticket = json!({"id": 7, "text": "my order never came"});
    let cases: Vec<(&str, &str, &str, Value)> = vec![
        ("a record, a Bool and a Float", "sort", "success", json!([ticket, true, 1.25])),
        ("a list", "total", "success", json!([[ticket, {"id": 5, "text": "refund"}]])),
        ("an option answered", "first_text", "success", json!([[ticket]])),
        ("an option empty", "first_text", "success", json!([[]])),
        ("no result", "tidy", "success", json!(["done"])),
        ("a schedule's envelope", "total", "success", json!({"schedule_id": "nightly", "scheduled_fire_ms": 1, "payload": [[ticket]]})),
        ("a payload that is not an array", "total", "PayloadShape", json!({"tickets": []})),
        ("too few arguments", "sort", "PayloadArity", json!([ticket])),
        ("an argument of the wrong type", "sort", "PayloadType", json!([ticket, "yes", 1.0])),
        ("a record with a wrong field", "total", "PayloadType", json!([[{"id": "seven", "text": "x"}]])),
        ("a record with an unknown key", "total", "PayloadType", json!([[{"id": 7, "text": "x", "urgent": true}]])),
        ("an Int where a Float is declared", "sort", "success", json!([ticket, false, 3])),
        ("a task the program does not declare", "nightly_report", "skip", json!([])),
        ("an action's body", archive.as_str(), "ActionNotRunAsAgent", json!([1])),
    ];
    for (case, task, kind, payload) in cases {
        let job = queue.enqueue(task, payload, 0, 0.0, None, None).expect("enqueue");
        let interpreted = run_interpreted(&built.ir, &job).await;
        let (native, printed, status) = run_natively(&built, &queue_path, &job);
        assert_eq!(native, interpreted, "{case}: the runner's outcome is the interpreter's");
        let found = match &native {
            JobOutcome::Success { .. } => "success",
            JobOutcome::Skip => "skip",
            JobOutcome::Wait { .. } => "wait",
            JobOutcome::Failure { failure_kind, .. } => failure_kind.as_str(),
        };
        assert_eq!(found, kind, "{case}: {native:?}");
        let expected_status = match &interpreted {
            JobOutcome::Failure { .. } => 1,
            _ => 0,
        };
        assert_eq!(status, Some(expected_status), "{case}");
        if let JobOutcome::Success { .. } = interpreted {
            assert!(!printed.is_empty(), "{case}: the runner prints the result");
        }
    }
}

#[test]
fn a_runner_outside_a_job_refuses_to_start() {
    let built = build();
    let output = Command::new(&built.runner).env_remove("CORVID_JOB_QUEUE").env_remove("CORVID_JOB_ID").output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("a job runner runs one durable job"), "{stderr}");
}

/// Worker tools WT-3: a program with an action taking a `Caller` still gets
/// a runner. The agents that take a `Caller` are left out of it; a job
/// naming an action's body is refused as on the interpreter, and one naming
/// another left-out agent is refused by name. An agent that takes a search
/// result before its `Caller` once stopped the whole runner from building.
const WITH_CALLER: &str = r#"
identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        member: "cards.edit"

agent count(n: Int) -> Int:
    return n + 1

agent who(by: Caller) -> String:
    return by.id

type Note:
    text: String

agent scored(found: Ranked<Note>, by: Caller) -> String:
    return found.item.text + by.id

agent ranked(found: Ranked<Note>) -> String:
    return found.item.text

agent listed(found: List<Ranked<Note>>) -> Int:
    return found.length()

type Mixed:
    found: List<Ranked<Note>>
    values: Tensor<Float32, [2]>

agent mixed(m: Mixed) -> Int:
    return m.found.length()

action claim(card: Int, by: Caller) -> Int requires permission("cards.edit"):
    return card
"#;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_program_with_a_caller_action_builds_a_runner_for_its_other_agents() {
    let dir = tempfile::tempdir().expect("tempdir");
    let source = dir.path().join("cards.cor");
    std::fs::write(&source, WITH_CALLER).unwrap();
    let ir = Arc::new(corvid_driver::compile_to_ir_with_config_at_path(WITH_CALLER, &source, None).unwrap_or_else(|d| panic!("{d:#?}")));
    corvid_test_paths::linked_test_tools_staticlib();
    let built = corvid_driver::build_job_runner_to_disk(&source, &[]).expect("job runner builds");
    assert!(built.diagnostics.is_empty(), "{:#?}", built.diagnostics);
    let built = Built { runner: built.output_path.expect("a runner"), ir: ir.clone(), dir };

    let queue_path = built.dir.path().join("queue.db");
    let queue = DurableQueueRuntime::open(&queue_path).expect("queue");
    let claim = {
        let id = ir.actions[0].agent;
        ir.agents.iter().find(|agent| agent.id == id).unwrap().name.clone()
    };
    let forged = json!({"id": "anyone", "tenant": "public", "display_name": "x", "roles": ["member"], "permissions": ["cards.edit"]});
    let cases = [
        ("count", json!([41]), "success"),
        (claim.as_str(), json!([1, forged.clone()]), "ActionNotRunAsAgent"),
        ("who", json!([forged.clone()]), "PayloadType"),
        ("who", json!(["anyone"]), "PayloadType"),
        // A search result has no JSON form, so it is refused by type, before
        // the `Caller`, though native code holds it as a record of its own.
        ("scored", json!([{"item": {"text": "a"}, "score": 0.5}, forged.clone()]), "PayloadType"),
        ("ranked", json!([{"item": {"text": "a"}, "score": 0.5}]), "PayloadType"),
    ];
    for (task, payload, kind) in cases {
        let job = queue.enqueue(task, payload, 0, 0.0, None, None).expect("enqueue");
        let interpreted = run_interpreted(&ir, &job).await;
        let (native, _, _) = run_natively(&built, &queue_path, &job);
        assert_eq!(native, interpreted, "{task}: the runner's outcome is the interpreter's");
        let found = match &native {
            JobOutcome::Success { .. } => "success",
            JobOutcome::Failure { failure_kind, .. } => failure_kind.as_str(),
            other => panic!("{other:?}"),
        };
        assert_eq!(found, kind, "{task}: {native:?}");
    }
    // A list of search results: both read `[]`, and both refuse an item at
    // `found[0]` in the decoder's words, though native code holds a search
    // result as a record it could read. The runner reads the argument by
    // the program's own type first.
    // A record holding such a list beside a tensor: the check reads the
    // tensor as the interpreter does, so an empty list runs on both.
    let tensor = json!({"element": "Float32", "shape": [2], "data": [1, 2]});
    let mixed = [
        ("mixed", json!([{"found": [], "values": tensor.clone()}]), "success", ""),
        ("mixed", json!([{"found": [{"item": {"text": "a"}, "score": 0.5}], "values": tensor}]), "PayloadType", "param `m`: at `found[0]`"),
    ];
    let listed = [
        ("listed", json!([[]]), "success", ""),
        ("listed", json!([[{"item": {"text": "a"}, "score": 0.5}]]), "PayloadType", "param `found`: at `[0]`"),
    ];
    for (task, payload, kind, place) in listed.into_iter().chain(mixed) {
        let job = queue.enqueue(task, payload.clone(), 0, 0.0, None, None).expect("enqueue");
        let interpreted = run_interpreted(&ir, &job).await;
        let (native, _, _) = run_natively(&built, &queue_path, &job);
        assert_eq!(native, interpreted, "{payload}: the runner's outcome is the interpreter's");
        match &native {
            JobOutcome::Success { .. } => assert_eq!(kind, "success", "{payload}: {native:?}"),
            JobOutcome::Failure { failure_kind, failure_fingerprint, .. } => {
                assert_eq!(failure_kind, kind, "{payload}: {native:?}");
                assert!(failure_fingerprint.contains(place), "{failure_fingerprint}");
            }
            other => panic!("{other:?}"),
        }
    }
}
