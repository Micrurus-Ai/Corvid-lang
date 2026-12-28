//! Native durable jobs ND-3 end to end through the `corvid` binary: with
//! `[jobs] run = "native"`, `corvid jobs run` builds the program's job
//! runner and runs each job in its own process. A batch prompt waits with
//! its worker released and is answered natively from the job's journal,
//! with the provider asked once. A job whose process fails is recorded as
//! that job's failure while the worker runs the next.

use std::path::PathBuf;
use std::process::{Command, Output};

use corvid_runtime::queue::{DurableQueueRuntime, QueueJobStatus};
use serde_json::json;

const PROGRAM: &str = "type Ticket:
    id: Int
    text: String

prompt classify(text: String) -> String:
    with batch
    \"Classify {text}\"

agent sort(ticket: Ticket) -> String:
    return classify(ticket.text)

agent ratio(total: Int, parts: Int) -> Int:
    return total / parts

agent total(tickets: List<Ticket>) -> Int:
    sum = 0
    for ticket in tickets:
        sum = sum + ticket.id
    return sum
";

struct Project {
    dir: tempfile::TempDir,
    staticlib: PathBuf,
}

fn project(jobs: &str) -> Project {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("app.cor"), PROGRAM).unwrap();
    std::fs::write(dir.path().join("corvid.toml"), format!("[jobs]\n{jobs}\n")).unwrap();
    std::fs::create_dir(dir.path().join("batches")).unwrap();
    let staticlib = corvid_test_paths::linked_test_tools_staticlib();
    Project { dir, staticlib }
}

/// `corvid jobs run` for a few seconds, with the env stand-in for models.
fn work(project: &Project) -> Output {
    Command::new(PathBuf::from(env!("CARGO_BIN_EXE_corvid")))
        .current_dir(project.dir.path())
        .args(["jobs", "run", "--for-tests", "--state", "jobs.sqlite", "--source", "app.cor", "--workers", "1", "--max-runtime-ms", "4000"])
        .env("CORVID_RUNTIME_STATICLIB_OVERRIDE", &project.staticlib)
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_RESPONSE", "shipping")
        .env("CORVID_TEST_MOCK_LLM_REQUESTS", project.dir.path().join("requests.jsonl"))
        .env("CORVID_TEST_MOCK_LLM_BATCH_STATE", project.dir.path().join("batches"))
        .env("CORVID_MODEL", "gpt")
        .output()
        .expect("corvid runs")
}

fn queue(project: &Project) -> DurableQueueRuntime {
    DurableQueueRuntime::open(&project.dir.path().join("jobs.sqlite")).expect("queue")
}

fn said(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

fn requests_sent(project: &Project) -> usize {
    std::fs::read_to_string(project.dir.path().join("requests.jsonl")).map(|text| text.lines().count()).unwrap_or(0)
}

#[test]
fn a_batch_job_waits_and_is_answered_natively_from_its_journal() {
    let project = project("run = \"native\"");
    let job = queue(&project).enqueue("sort", json!([{"id": 1, "text": "my order never came"}]), 0, 0.0, None, None).unwrap();

    // The first run submits the batch; the job waits, its worker released.
    let first = work(&project);
    assert!(first.status.success(), "{}", said(&first));
    assert!(said(&first).contains("jobs run: native"), "{}", said(&first));
    let waiting = queue(&project).get(&job.id).unwrap().unwrap();
    assert_eq!((&waiting.status, waiting.attempts), (&QueueJobStatus::ProviderWait, 0), "{}", said(&first));
    assert!(waiting.failure_fingerprint.as_deref().unwrap_or("").contains("is running"), "{waiting:?}");

    // Each later run is a new process: it checks the same batch, which is
    // still running, then answered.
    for _ in 0..2 {
        queue(&project).retry_job(&job.id).unwrap();
        let again = work(&project);
        assert!(again.status.success(), "{}", said(&again));
    }
    let done = queue(&project).get(&job.id).unwrap().unwrap();
    assert_eq!(done.status, QueueJobStatus::Succeeded, "{done:?}");
    assert_eq!(done.attempts, 1, "the waits used no attempt, only the run that finished: {done:?}");
    assert_eq!(requests_sent(&project), 1, "the provider answered the batch once");
}

#[test]
fn a_failing_job_is_its_own_failure_and_the_worker_runs_the_next() {
    let project = project("run = \"native\"");
    let failing = queue(&project).enqueue("ratio", json!([10, 0]), 0, 0.0, None, None).unwrap();
    let good = queue(&project).enqueue("total", json!([[{"id": 4, "text": "a"}, {"id": 5, "text": "b"}]]), 0, 0.0, None, None).unwrap();

    let run = work(&project);
    assert!(run.status.success(), "{}", said(&run));
    let failed = queue(&project).get(&failing.id).unwrap().unwrap();
    assert_ne!(failed.status, QueueJobStatus::Succeeded, "{failed:?}");
    assert_eq!(failed.failure_kind.as_deref(), Some("AgentNative"), "{failed:?}");
    assert!(failed.failure_fingerprint.as_deref().unwrap_or("").contains("exit status"), "{failed:?}");
    let succeeded = queue(&project).get(&good.id).unwrap().unwrap();
    assert_eq!(succeeded.status, QueueJobStatus::Succeeded, "{succeeded:?}");
}

#[test]
fn a_tier_that_names_nothing_refuses_to_start() {
    let project = project("run = \"fast\"");
    let run = work(&project);
    assert!(!run.status.success());
    assert!(said(&run).contains("`[jobs] run = \"fast\"` is not a tier"), "{}", said(&run));
}

#[test]
fn without_the_setting_jobs_run_on_the_interpreter() {
    let project = project("");
    queue(&project).enqueue("total", json!([[{"id": 2, "text": "a"}]]), 0, 0.0, None, None).unwrap();
    let run = work(&project);
    assert!(run.status.success(), "{}", said(&run));
    assert!(said(&run).contains("jobs run: interpreter"), "{}", said(&run));
    assert!(said(&run).contains("succeeded=1"), "{}", said(&run));
}


#[test]
fn scheduled_jobs_follow_the_setting_too() {
    let project = project("run = \"native\"");
    std::fs::write(
        project.dir.path().join("sched.cor"),
        "agent heartbeat(label: String) -> String:\n    return label + \"-fired\"\n\nschedule \"* * * * * *\" zone \"UTC\" -> heartbeat(\"tick\"):\n    missed: run once\n    retries: 3\n",
    )
    .unwrap();
    let run = Command::new(PathBuf::from(env!("CARGO_BIN_EXE_corvid")))
        .current_dir(project.dir.path())
        .args(["schedule", "run", "--source", "sched.cor", "--state", "jobs.sqlite", "--max-runtime-ms", "3500", "--poll-ms", "250"])
        .env("CORVID_RUNTIME_STATICLIB_OVERRIDE", &project.staticlib)
        .output()
        .expect("corvid runs");
    let text = said(&run);
    assert!(run.status.success(), "{text}");
    assert!(text.contains("jobs run: native"), "{text}");
    assert!(!text.contains("succeeded=0") && text.contains("failed=0"), "a scheduled fire ran natively: {text}");
}

/// Worker tools WT-3: a program with an action taking a `Caller` runs its
/// plain jobs natively, and its action jobs still go through the action
/// path on the interpreter.
#[test]
fn a_program_with_a_caller_action_runs_natively_and_keeps_its_action_path() {
    let project = project("run = \"native\"");
    std::fs::write(
        project.dir.path().join("app.cor"),
        "identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed(\"public\")
    roles:
        member: \"cards.edit\"

type Label:
    card: Int
    label: String

agent count(n: Int) -> Int:
    return n + 1

action add_label(input: Label) -> String requires anyone:
    return input.label + \" on \" + input.card.to_string()

action claim(card: Int, by: Caller) -> Int requires permission(\"cards.edit\"):
    return card
",
    )
    .unwrap();
    let plain = queue(&project).enqueue("count", json!([41]), 0, 0.0, None, None).unwrap();
    let action = queue(&project).enqueue("add_label", json!({"card": 7, "label": "urgent"}), 0, 0.0, None, None).unwrap();
    let run = work(&project);
    assert!(run.status.success(), "{}", said(&run));
    assert!(said(&run).contains("jobs run: native"), "{}", said(&run));
    for id in [&plain.id, &action.id] {
        let done = queue(&project).get(id).unwrap().unwrap();
        assert_eq!(done.status, QueueJobStatus::Succeeded, "{done:?}\n{}", said(&run));
    }
}

/// A schedule of an agent imported under another name runs that agent
/// natively too: the job names the agent the compiler bound, which the
/// built job runner has by its own name.
#[test]
fn a_scheduled_agent_imported_under_another_name_runs_natively() {
    let project = project("run = \"native\"");
    std::fs::write(
        project.dir.path().join("counting.cor"),
        "public agent nightly(label: String) -> String:\n    return label + \"-fired\"\n",
    )
    .unwrap();
    std::fs::write(
        project.dir.path().join("sched.cor"),
        "import \"./counting\" use nightly as overnight\n\nschedule \"* * * * * *\" zone \"UTC\" -> overnight(\"tick\"):\n    missed: run once\n    retries: 0\n",
    )
    .unwrap();
    let run = Command::new(PathBuf::from(env!("CARGO_BIN_EXE_corvid")))
        .current_dir(project.dir.path())
        .args(["schedule", "run", "--source", "sched.cor", "--state", "jobs.sqlite", "--max-runtime-ms", "3500", "--poll-ms", "250"])
        .env("CORVID_RUNTIME_STATICLIB_OVERRIDE", &project.staticlib)
        .output()
        .expect("corvid runs");
    let text = said(&run);
    assert!(run.status.success(), "{text}");
    assert!(text.contains("jobs run: native"), "{text}");
    assert!(
        !text.contains("succeeded=0") && text.contains("failed=0") && text.contains("waiting=0") && text.contains("skipped=0"),
        "every fire ran the imported agent natively: {text}"
    );
}
