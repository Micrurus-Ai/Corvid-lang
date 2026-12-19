//! A job whose argument holds a field checked by a calc of the program's
//! own is refused alike by the interpreter's job executor and a built job
//! runner: neither decoder runs the rule yet, so both refuse every value of
//! the field with the decoder's one sentence. With that compared, such a
//! program builds for native code, and an agent that takes the record (a
//! helper a route calls, or a job) no longer stops a server build.

use std::path::Path;
use std::process::Command;
use std::sync::Arc;

use corvid_runtime::queue::DurableQueueRuntime;
use corvid_runtime::worker_pool::JobOutcome;
use corvid_vm::{DefaultJobRuntimeExecutor, JobRuntimeExecutor};
use serde_json::json;

const PERMITS: &str = r#"calc valid_plate(plate: String) -> Bool:
    return plate.length() == 6

type NewPermit:
    plate: String where valid_plate else "A plate has six characters"
    owner: String

agent issue(new: NewPermit) -> String:
    return new.plate + " for " + new.owner
"#;

fn interpreted(dir: &Path) -> JobOutcome {
    let path = dir.join("permits.cor");
    std::fs::write(&path, PERMITS).unwrap();
    let ir = Arc::new(corvid_driver::compile_to_ir_with_config_at_path(PERMITS, &path, None).unwrap_or_else(|d| panic!("{d:#?}")));
    let queue = DurableQueueRuntime::open(&dir.join("queue.db")).expect("queue");
    let job = queue.enqueue("issue", json!([{ "plate": "AB1234", "owner": "hana" }]), 0, 0.0, None, None).expect("enqueue");
    let executor = DefaultJobRuntimeExecutor::new(ir);
    executor.execute(&corvid_runtime::Runtime::builder().build(), &job).expect("the executor runs")
}

fn built(dir: &Path) -> JobOutcome {
    let path = dir.join("permits.cor");
    std::fs::write(&path, PERMITS).unwrap();
    corvid_test_paths::linked_test_tools_staticlib();
    let build = corvid_driver::build_job_runner_to_disk(&path, &[]).expect("job runner builds");
    assert!(build.diagnostics.is_empty(), "the job runner builds: {:#?}", build.diagnostics);
    let runner = build.output_path.expect("a runner");
    let queue_path = dir.join("queue.db");
    let queue = DurableQueueRuntime::open(&queue_path).expect("queue");
    let job = queue.enqueue("issue", json!([{ "plate": "AB1234", "owner": "hana" }]), 0, 0.0, None, None).expect("enqueue");
    let record = dir.join("outcome.json");
    let output = Command::new(&runner)
        .env("CORVID_JOB_QUEUE", &queue_path)
        .env("CORVID_JOB_ID", &job.id)
        .env("CORVID_JOB_OUTCOME", &record)
        .env_remove("CORVID_TRACE_PATH")
        .output()
        .expect("run the job runner");
    let text = std::fs::read_to_string(&record)
        .unwrap_or_else(|_| panic!("no outcome recorded: {:?}\nstderr: {}", output.status, String::from_utf8_lossy(&output.stderr)));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{e}: {text}"))
}

#[test]
fn a_jobs_argument_with_a_calc_rule_is_refused_alike() {
    let interpreted_dir = tempfile::tempdir().unwrap();
    let built_dir = tempfile::tempdir().unwrap();
    let interpreted = interpreted(interpreted_dir.path());
    let built = built(built_dir.path());
    match &interpreted {
        JobOutcome::Failure { .. } => {}
        other => panic!("the interpreter refuses the argument: {other:?}"),
    }
    let said = format!("{interpreted:?}");
    assert!(said.contains("expected a value the calc `valid_plate` accepts, which decoding cannot check yet"), "{said}");
    assert_eq!(built, interpreted, "the job runner refuses the argument as the interpreter does");
}
