//! A function-calling prompt in a durable job names its conversation by
//! the hash of each function's source text, on both engines
//! (`corvid_runtime::prompt_functions::journal_name`). So a job one engine
//! started is finished by the other, asking its model nothing it was
//! already answered, and running no function whose result is saved.
//!
//! A function is named with every function it reaches, so changing a
//! helper it calls starts a new conversation, on both engines alike.
//!
//! A function that captures a value is refused in a durable job by both,
//! in the same words.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use corvid_driver::{build_or_get_cached_native_for_tests, compile_to_ir_with_config_at_path, native_ability, run_ir_with_runtime};
use corvid_runtime::llm::{LlmAdapter, LlmRequestRef, LlmResponse, TokenUsage};
use corvid_runtime::queue::DurableQueueRuntime;
use corvid_runtime::RuntimeError;
use corvid_vm::Value;
use serde_json::{json, Value as Json};

type BoxFuture<'a, T> = std::pin::Pin<Box<dyn std::future::Future<Output = T> + Send + 'a>>;

/// A named function and a lambda, both given to the prompt, each calling a
/// helper.
const SHOP: &str = r#"calc count_for(sku: String) -> Int:
    return 3

calc plus(a: Int, b: Int) -> Int:
    return a + b

calc stock_of(sku: String) -> Int:
    return count_for(sku)

prompt answer(question: String, look_up: (String) -> Int, add: (Int, Int) -> Int) -> String:
    """Answer {question}. Call look_up with a product code, and add to total two counts."""

agent main() -> String:
    return answer("How many blue and red mugs are there?", stock_of, (a, b) -> plus(a, b))
"#;

/// `SHOP` with the named function's helper changed.
const SHOP_WITH_A_NEW_COUNT: &str = r#"calc count_for(sku: String) -> Int:
    return 4

calc plus(a: Int, b: Int) -> Int:
    return a + b

calc stock_of(sku: String) -> Int:
    return count_for(sku)

prompt answer(question: String, look_up: (String) -> Int, add: (Int, Int) -> Int) -> String:
    """Answer {question}. Call look_up with a product code, and add to total two counts."""

agent main() -> String:
    return answer("How many blue and red mugs are there?", stock_of, (a, b) -> plus(a, b))
"#;

/// `SHOP` with the lambda's helper changed.
const SHOP_WITH_A_NEW_SUM: &str = r#"calc count_for(sku: String) -> Int:
    return 3

calc plus(a: Int, b: Int) -> Int:
    return b + a

calc stock_of(sku: String) -> Int:
    return count_for(sku)

prompt answer(question: String, look_up: (String) -> Int, add: (Int, Int) -> Int) -> String:
    """Answer {question}. Call look_up with a product code, and add to total two counts."""

agent main() -> String:
    return answer("How many blue and red mugs are there?", stock_of, (a, b) -> plus(a, b))
"#;

/// A lambda that reads `extra`, a value it captures.
const CAPTURING: &str = r#"prompt answer(question: String, add: (Int, Int) -> Int) -> String:
    """Answer {question}."""

agent main() -> String:
    extra = 1
    return answer("What is two and three?", (a, b) -> a + b + extra)
"#;

/// A lambda written where a local is in scope, which it does not read.
const NEIGHBOUR: &str = r#"prompt answer(question: String, add: (Int, Int) -> Int) -> String:
    """Answer {question}."""

agent main() -> String:
    question = "What is two and three?"
    return answer(question, (a, b) -> a + b)
"#;

const ANSWER: &str = "There are 6 mugs.";

fn first_turn() -> Json {
    json!({"role": "assistant", "tool_calls": [
        {"id": "c1", "type": "function", "function": {"name": "look_up", "arguments": "{\"sku\":\"blue\"}"}},
        {"id": "c2", "type": "function", "function": {"name": "look_up", "arguments": "{\"sku\":\"red\"}"}},
        {"id": "c3", "type": "function", "function": {"name": "add", "arguments": "{\"a\":3,\"b\":3}"}}
    ]})
}

struct Project {
    dir: tempfile::TempDir,
    source: PathBuf,
    program: &'static str,
    ir: corvid_ir::IrFile,
}

fn project(program: &'static str) -> Project {
    let dir = tempfile::tempdir().expect("tempdir");
    let source = dir.path().join("main.cor");
    std::fs::write(&source, program).unwrap();
    let ir = compile_to_ir_with_config_at_path(program, &source, None).expect("program compiles");
    Project { dir, source, program, ir }
}

fn native_binary(project: &Project) -> PathBuf {
    native_ability(&project.ir).expect("the program compiles to native code");
    corvid_test_paths::linked_test_tools_staticlib();
    build_or_get_cached_native_for_tests(&project.source, project.program, &project.ir, None).expect("native build").path
}

fn queue_with_job(dir: &Path) -> (PathBuf, Arc<DurableQueueRuntime>, String) {
    let path = dir.join("queue.db");
    let queue = Arc::new(DurableQueueRuntime::open(&path).expect("queue"));
    let job = queue.enqueue("main", json!([]), 0, 0.0, None, None).expect("enqueue");
    (path, queue, job.id)
}

/// Runs the binary bound to `job`, its model answering `replies` in turn and
/// writing each request it is sent to `requests`.
fn run_bound(binary: &Path, queue: &Path, job: &str, replies: &[Json], requests: &Path) -> Output {
    Command::new(binary)
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", json!({"answer": replies}).to_string())
        .env("CORVID_TEST_MOCK_LLM_RESPONSE", "a reply no turn should need")
        .env("CORVID_TEST_MOCK_LLM_REQUESTS", requests)
        .env("CORVID_MODEL", "gpt")
        .env("CORVID_JOB_QUEUE", queue)
        .env("CORVID_JOB_ID", job)
        .env_remove("CORVID_JOB_OUTCOME")
        .env_remove("CORVID_TRACE_PATH")
        .env_remove("CORVID_REPLAY_TRACE_PATH")
        .output()
        .expect("run native binary")
}

fn said(output: &Output) -> (bool, String, String) {
    (
        output.status.success(),
        String::from_utf8_lossy(&output.stdout).trim().to_string(),
        String::from_utf8_lossy(&output.stderr).to_string(),
    )
}

fn requests_sent(requests: &Path) -> usize {
    std::fs::read_to_string(requests).map(|text| text.lines().count()).unwrap_or(0)
}

/// A model for `gpt` that answers each turn with the next of `replies`, and
/// fails a turn it has no reply for, as a lost connection would.
struct Scripted {
    replies: std::sync::Mutex<std::collections::VecDeque<Json>>,
    asked: AtomicUsize,
}

impl Scripted {
    fn new(replies: Vec<Json>) -> Arc<Self> {
        Arc::new(Self { replies: std::sync::Mutex::new(replies.into()), asked: AtomicUsize::new(0) })
    }
}

impl LlmAdapter for Scripted {
    fn name(&self) -> &str {
        "scripted"
    }
    fn handles(&self, model: &str) -> bool {
        model == "gpt"
    }
    fn supports_tool_turns(&self) -> bool {
        true
    }
    fn call<'a>(&'a self, _req: &'a LlmRequestRef<'a>) -> BoxFuture<'a, Result<LlmResponse, RuntimeError>> {
        self.asked.fetch_add(1, Ordering::SeqCst);
        let reply = self.replies.lock().unwrap().pop_front();
        Box::pin(async move {
            reply
                .map(|reply| LlmResponse::new(reply, TokenUsage::default()))
                .ok_or_else(|| RuntimeError::Other("the connection to the model was lost".into()))
        })
    }
}

async fn interpret(project: &Project, model: &Arc<Scripted>, queue: &Arc<DurableQueueRuntime>, job: &str) -> Result<Value, String> {
    let runtime = corvid_runtime::Runtime::builder()
        .llm(model.clone())
        .default_model("gpt")
        .build()
        .with_durable_job(queue.clone(), job.to_string());
    run_ir_with_runtime(&project.ir, None, vec![], &runtime).await.map_err(|error| format!("{error:?}"))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_conversation_the_interpreter_began_is_finished_by_a_built_program() {
    let project = project(SHOP);
    let (queue_path, queue, job) = queue_with_job(project.dir.path());

    // The interpreter runs the first turn's three calls and saves their
    // results; the model is lost before the turn that answers.
    let model = Scripted::new(vec![first_turn()]);
    let stopped = interpret(&project, &model, &queue, &job).await;
    assert!(stopped.is_err(), "the second turn had no reply: {stopped:?}");
    assert_eq!(model.asked.load(Ordering::SeqCst), 2);

    // The built program takes the job up: only the turn that answers is
    // asked, with the saved results sent back.
    let binary = native_binary(&project);
    let requests = project.dir.path().join("requests.jsonl");
    let (ok, stdout, stderr) = said(&run_bound(&binary, &queue_path, &job, &[json!(ANSWER)], &requests));
    assert!(ok, "the built program finishes the job: {stderr}");
    assert_eq!(stdout, ANSWER);
    assert_eq!(requests_sent(&requests), 1, "only the turn the interpreter never reached is asked");
    // Both engines wrote under one name: the interpreter's three results
    // and the built program's answer are one conversation.
    let turns: Vec<_> = queue.resume_state(&job).unwrap().checkpoints.into_iter().filter(|c| c.label.starts_with("prompt/")).collect();
    let names: std::collections::BTreeSet<_> = turns.iter().map(|c| c.label.clone()).collect();
    assert_eq!(names.len(), 1, "one conversation, one name: {turns:#?}");
    assert_eq!(turns.len(), 4, "three saved results and the answer: {turns:#?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_conversation_a_built_program_finished_is_read_by_the_interpreter() {
    let project = project(SHOP);
    let (queue_path, queue, job) = queue_with_job(project.dir.path());

    let binary = native_binary(&project);
    let requests = project.dir.path().join("requests.jsonl");
    let (ok, stdout, stderr) = said(&run_bound(&binary, &queue_path, &job, &[first_turn(), json!(ANSWER)], &requests));
    assert!(ok, "{stderr}");
    assert_eq!(stdout, ANSWER);
    assert_eq!(requests_sent(&requests), 2);

    // Run again on the interpreter, the job asks its model nothing.
    let model = Scripted::new(Vec::new());
    let answered = interpret(&project, &model, &queue, &job).await.expect("served from the journal");
    assert_eq!(answered, Value::String(ANSWER.into()));
    assert_eq!(model.asked.load(Ordering::SeqCst), 0, "every turn came from the journal the built program wrote");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_function_that_captures_a_value_is_refused_alike_in_a_durable_job() {
    let project = project(CAPTURING);
    let (queue_path, queue, job) = queue_with_job(project.dir.path());

    let model = Scripted::new(vec![json!("5")]);
    let interpreted = interpret(&project, &model, &queue, &job).await.expect_err("refused");
    assert!(interpreted.contains("durable prompt tools must be capture-free functions"), "{interpreted}");
    assert_eq!(model.asked.load(Ordering::SeqCst), 0);

    let binary = native_binary(&project);
    let requests = project.dir.path().join("requests.jsonl");
    let (ok, _, stderr) = said(&run_bound(&binary, &queue_path, &job, &[json!("5")], &requests));
    assert!(!ok, "the built program refuses too");
    assert!(stderr.contains("durable prompt tools must be capture-free functions"), "{stderr}");
    assert_eq!(requests_sent(&requests), 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_lambda_that_reads_no_outer_value_runs_in_a_durable_job_on_both() {
    let project = project(NEIGHBOUR);
    let (queue_path, queue, job) = queue_with_job(project.dir.path());

    let model = Scripted::new(vec![json!("5")]);
    let interpreted = interpret(&project, &model, &queue, &job).await.expect("a lambda next to a local captures nothing");
    assert_eq!(interpreted, Value::String("5".into()));

    // The built program, on the same job, is served the interpreter's answer.
    let binary = native_binary(&project);
    let requests = project.dir.path().join("requests.jsonl");
    let (ok, stdout, stderr) = said(&run_bound(&binary, &queue_path, &job, &[json!("6")], &requests));
    assert!(ok, "{stderr}");
    assert_eq!(stdout, "5");
    assert_eq!(requests_sent(&requests), 0);
}

/// The interpreter finishes a job; then `changed`, which differs from
/// `SHOP` only in a helper, runs on the same job. The built program asks
/// its model again, from the first turn, and the interpreter reads the
/// built program's new conversation without asking anything.
async fn a_changed_helper_starts_a_new_conversation(changed: &'static str) {
    let before = project(SHOP);
    let (queue_path, queue, job) = queue_with_job(before.dir.path());
    let model = Scripted::new(vec![first_turn(), json!(ANSWER)]);
    let answered = interpret(&before, &model, &queue, &job).await.expect("the first program answers");
    assert_eq!(answered, Value::String(ANSWER.into()));

    let after = project(changed);
    let binary = native_binary(&after);
    let requests = before.dir.path().join("requests.jsonl");
    let (ok, stdout, stderr) = said(&run_bound(&binary, &queue_path, &job, &[first_turn(), json!("There are 8 mugs.")], &requests));
    assert!(ok, "{stderr}");
    assert_eq!(stdout, "There are 8 mugs.");
    assert_eq!(requests_sent(&requests), 2, "a function whose helper changed is not served the old conversation");

    let model = Scripted::new(Vec::new());
    let answered = interpret(&after, &model, &queue, &job).await.expect("served from the journal");
    assert_eq!(answered, Value::String("There are 8 mugs.".into()));
    assert_eq!(model.asked.load(Ordering::SeqCst), 0, "both engines name the changed program's conversation alike");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_changed_helper_of_a_named_function_starts_a_new_conversation_on_both() {
    a_changed_helper_starts_a_new_conversation(SHOP_WITH_A_NEW_COUNT).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_changed_helper_of_a_lambda_starts_a_new_conversation_on_both() {
    a_changed_helper_starts_a_new_conversation(SHOP_WITH_A_NEW_SUM).await;
}
