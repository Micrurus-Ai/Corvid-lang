//! Native durable jobs ND-1: a compiled binary run with `CORVID_JOB_QUEUE`
//! and `CORVID_JOB_ID` is bound to that durable job, as the interpreter's
//! worker binds its run. Every model call is journaled in the same queue
//! rows, so a run on either tier is served what a run on the other already
//! paid for. A run that must wait, for a provider's batch, exits with the
//! wait status and records the worker's `JobOutcome::Wait`: when to run it
//! again, and why.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use corvid_driver::{build_or_get_cached_native_for_tests, compile_to_ir_with_config_at_path, native_ability, run_ir_with_runtime};
use corvid_runtime::llm::batch::{BatchApi, BatchState};
use corvid_runtime::llm::{LlmAdapter, LlmRequestRef, LlmResponse, TokenUsage};
use corvid_runtime::queue::DurableQueueRuntime;
use corvid_runtime::RuntimeError;
use corvid_vm::Value;
use serde_json::json;

type BoxFuture<'a, T> = std::pin::Pin<Box<dyn std::future::Future<Output = T> + Send + 'a>>;

const GREETING: &str = "prompt greet(name: String) -> String:\n    \"Greet {name}\"\n\n\
                        agent main() -> String:\n    return greet(\"ana\")\n";

const BATCH: &str = "prompt classify(text: String) -> String:\n    with batch\n    \"Classify {text}\"\n\n\
                     agent main() -> String:\n    return classify(\"my order never came\")\n";

/// The status a run that waits exits with: `EX_TEMPFAIL`.
const WAIT_EXIT: i32 = 75;

struct Project {
    dir: tempfile::TempDir,
    source: PathBuf,
    ir: corvid_ir::IrFile,
}

fn project(program: &str) -> Project {
    let dir = tempfile::tempdir().expect("tempdir");
    let source = dir.path().join("main.cor");
    std::fs::write(&source, program).unwrap();
    let ir = compile_to_ir_with_config_at_path(program, &source, None).expect("program compiles");
    Project { dir, source, ir }
}

/// Links against the release `corvid-test-tools` staticlib, which bundles
/// the current `corvid-runtime`, as the codegen native tests do.
fn native_binary(project: &Project, program: &str) -> PathBuf {
    native_ability(&project.ir).expect("the program compiles to native code");
    corvid_test_paths::linked_test_tools_staticlib();
    build_or_get_cached_native_for_tests(&project.source, program, &project.ir, None).expect("native build").path
}

/// The queue's database, with one job for `main` in it.
fn queue_with_job(dir: &Path) -> (PathBuf, Arc<DurableQueueRuntime>, String) {
    let path = dir.join("queue.db");
    let queue = Arc::new(DurableQueueRuntime::open(&path).expect("queue"));
    let job = queue.enqueue("main", json!([]), 0, 0.0, None, None).expect("enqueue");
    (path, queue, job.id)
}

/// Runs the binary bound to `job`, with the env stand-in for models
/// answering `reply` and writing each request it is sent to `requests`.
fn run_bound(binary: &Path, queue: &Path, job: &str, reply: &str, requests: &Path, outcome: Option<&Path>) -> Output {
    let mut command = Command::new(binary);
    command
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_RESPONSE", reply)
        .env("CORVID_TEST_MOCK_LLM_REQUESTS", requests)
        .env("CORVID_MODEL", "gpt")
        .env("CORVID_JOB_QUEUE", queue)
        .env("CORVID_JOB_ID", job)
        .env_remove("CORVID_JOB_OUTCOME")
        .env_remove("CORVID_TRACE_PATH")
        .env_remove("CORVID_REPLAY_TRACE_PATH");
    if let Some(record) = outcome {
        command.env("CORVID_JOB_OUTCOME", record);
    }
    command.output().expect("run native binary")
}

fn stdout_of(output: &Output) -> String {
    assert!(
        output.status.success(),
        "native run failed: {:?}\nstdout: {}\nstderr: {}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

fn requests_sent(requests: &Path) -> usize {
    std::fs::read_to_string(requests).map(|text| text.lines().count()).unwrap_or(0)
}

/// A provider for `gpt` that answers every call with `reply`, and counts
/// its calls and its batch submissions. Its batches are answered at the
/// first check.
struct Counting {
    reply: &'static str,
    calls: AtomicUsize,
    submitted: AtomicUsize,
}

impl Counting {
    fn new(reply: &'static str) -> Arc<Self> {
        Arc::new(Self { reply, calls: AtomicUsize::new(0), submitted: AtomicUsize::new(0) })
    }
}

impl LlmAdapter for Counting {
    fn name(&self) -> &str {
        "counting"
    }
    fn handles(&self, model: &str) -> bool {
        model == "gpt"
    }
    fn call<'a>(&'a self, _req: &'a LlmRequestRef<'a>) -> BoxFuture<'a, Result<LlmResponse, RuntimeError>> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Box::pin(async move { Ok(LlmResponse::new(json!(self.reply), TokenUsage::default())) })
    }
    fn batch(&self) -> Option<&dyn BatchApi> {
        Some(self)
    }
}

impl BatchApi for Counting {
    fn submit<'a>(&'a self, _req: &'a LlmRequestRef<'a>, custom_id: &'a str) -> BoxFuture<'a, Result<String, RuntimeError>> {
        self.submitted.fetch_add(1, Ordering::SeqCst);
        Box::pin(async move { Ok(format!("counting-{custom_id}")) })
    }
    fn find<'a>(&'a self, _custom_id: &'a str) -> BoxFuture<'a, Result<Option<String>, RuntimeError>> {
        Box::pin(async { Ok(None) })
    }
    fn check<'a>(&'a self, req: &'a LlmRequestRef<'a>, _batch_id: &'a str, _custom_id: &'a str) -> BoxFuture<'a, Result<BatchState, RuntimeError>> {
        Box::pin(async move { Ok(BatchState::Answered(self.call(req).await?)) })
    }
}

fn interpreter_runtime(provider: &Arc<Counting>, queue: &Arc<DurableQueueRuntime>, job: &str) -> corvid_runtime::Runtime {
    corvid_runtime::Runtime::builder()
        .llm(provider.clone())
        .default_model("gpt")
        .build()
        .with_durable_job(queue.clone(), job.to_string())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_native_run_is_served_the_journal_the_interpreter_wrote() {
    let project = project(GREETING);
    let (queue_path, queue, job) = queue_with_job(project.dir.path());

    let provider = Counting::new("Hello from the interpreter");
    let interpreted = run_ir_with_runtime(&project.ir, None, vec![], &interpreter_runtime(&provider, &queue, &job)).await.expect("interpreter run");
    assert_eq!(interpreted, Value::String("Hello from the interpreter".into()));
    assert_eq!(provider.calls.load(Ordering::SeqCst), 1);

    // The job runs again, natively: the greeting comes from the journal, and
    // no model is asked.
    let binary = native_binary(&project, GREETING);
    let requests = project.dir.path().join("requests.jsonl");
    let native = stdout_of(&run_bound(&binary, &queue_path, &job, "Hello from the native run", &requests, None));
    assert_eq!(native, "Hello from the interpreter");
    assert_eq!(requests_sent(&requests), 0, "the native run asks no model for an answer the job already has");

    // Unbound, the same binary asks its model.
    let unbound = Command::new(&binary)
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_RESPONSE", "Hello from the native run")
        .env("CORVID_MODEL", "gpt")
        .env_remove("CORVID_JOB_QUEUE")
        .env_remove("CORVID_JOB_ID")
        .output()
        .unwrap();
    assert_eq!(stdout_of(&unbound), "Hello from the native run");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_interpreter_is_served_the_journal_a_native_run_wrote() {
    let project = project(GREETING);
    let (queue_path, queue, job) = queue_with_job(project.dir.path());

    let binary = native_binary(&project, GREETING);
    let requests = project.dir.path().join("requests.jsonl");
    let native = stdout_of(&run_bound(&binary, &queue_path, &job, "Hello from the native run", &requests, None));
    assert_eq!(native, "Hello from the native run");
    assert_eq!(requests_sent(&requests), 1);

    let provider = Counting::new("Hello from the interpreter");
    let interpreted = run_ir_with_runtime(&project.ir, None, vec![], &interpreter_runtime(&provider, &queue, &job)).await.expect("interpreter run");
    assert_eq!(interpreted, Value::String("Hello from the native run".into()));
    assert_eq!(provider.calls.load(Ordering::SeqCst), 0, "the interpreter asks no model for an answer the job already has");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_native_batch_prompt_waits_and_reports_its_wait() {
    let project = project(BATCH);
    let (queue_path, queue, job) = queue_with_job(project.dir.path());
    let binary = native_binary(&project, BATCH);
    let requests = project.dir.path().join("requests.jsonl");
    let record = project.dir.path().join("outcome.json");

    // The first run submits the batch and waits.
    let before = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64;
    let submitted = run_bound(&binary, &queue_path, &job, "shipping", &requests, Some(&record));
    assert_eq!(submitted.status.code(), Some(WAIT_EXIT), "stderr: {}", String::from_utf8_lossy(&submitted.stderr));
    assert!(submitted.stdout.is_empty(), "a run that waits prints no result");
    let wait: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&record).unwrap()).unwrap();
    assert_eq!(wait["outcome"], "wait", "{wait}");
    let until = wait["until_ms"].as_u64().expect("when to run again");
    assert!(until >= before + 60_000, "the first check is a minute away: {wait}");
    let reason = wait["reason"].as_str().unwrap();
    assert!(reason.contains("classify") && reason.contains("mockbatch-"), "{reason}");

    // The second run checks the batch it submitted, finds it running, and
    // waits again; the wait goes to standard error without a record file.
    let running = run_bound(&binary, &queue_path, &job, "shipping", &requests, None);
    assert_eq!(running.status.code(), Some(WAIT_EXIT));
    let stderr = String::from_utf8_lossy(&running.stderr);
    let wait: serde_json::Value = serde_json::from_str(stderr.lines().last().unwrap()).unwrap_or_else(|e| panic!("{e}: {stderr}"));
    let outcome: corvid_runtime::worker_pool::JobOutcome = serde_json::from_value(wait.clone()).expect("the record is the worker's own outcome");
    assert!(matches!(outcome, corvid_runtime::worker_pool::JobOutcome::Wait { .. }), "{outcome:?}");
    let again = wait["reason"].as_str().unwrap();
    assert!(again.contains("0 of 1 answered"), "{again}");
    assert_eq!(again.split('`').nth(1), reason.split('`').nth(1), "the same batch, not a second one");

    // The interpreter takes the job up from the native runs' journal: it
    // checks the batch they submitted and submits none of its own.
    let provider = Counting::new("shipping");
    let answered = run_ir_with_runtime(&project.ir, None, vec![], &interpreter_runtime(&provider, &queue, &job)).await.expect("answered");
    assert_eq!(answered, Value::String("shipping".into()));
    assert_eq!(provider.submitted.load(Ordering::SeqCst), 0, "the batch is never submitted twice");
}

#[test]
fn a_run_naming_only_half_of_a_job_refuses_to_start() {
    let project = project(GREETING);
    let binary = native_binary(&project, GREETING);
    let output = Command::new(&binary)
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_MODEL", "gpt")
        .env("CORVID_JOB_ID", "job-1")
        .env_remove("CORVID_JOB_QUEUE")
        .output()
        .unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("CORVID_JOB_ID is set without CORVID_JOB_QUEUE"), "{stderr}");
}
