//! Batch requests BR-3a: `with batch` sends a prompt to the provider's
//! batch API from a durable job. The job records its intent before it
//! submits, waits without holding a worker while the batch runs, and takes
//! the answer when it is ready; its other calls are not repeated, and a
//! batch is never submitted twice. Outside a durable job, or to a provider
//! with no batch API, the prompt is refused by name, never sent as an
//! ordinary call.

use corvid_driver::run_ir_with_runtime;
use corvid_runtime::llm::batch::{BatchApi, BatchState};
use corvid_runtime::llm::{LlmAdapter, LlmRequestRef, LlmResponse, TokenUsage};
use corvid_runtime::queue::{DurableQueueRuntime, QueueJobStatus};
use corvid_runtime::worker_pool::JobOutcome;
use corvid_runtime::RuntimeError;
use serde_json::json;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

const PROGRAM: &str = "tool record_visit(name: String) -> Int\n\n\
                       prompt classify(text: String) -> String:\n    with batch\n    \"Classify {text}\"\n\n\
                       agent main() -> String:\n    visits = record_visit(\"ana\")\n    category = classify(\"my order never came\")\n    return category + \" \" + visits.to_string()\n";

/// A provider whose batch API answers after `running_checks` checks, and
/// counts what it is asked. With `drop_first_submit`, its first submission
/// is accepted but the answer is lost, as when a job stops right after
/// submitting.
#[derive(Default)]
struct TestBatches {
    submitted: AtomicUsize,
    found: AtomicUsize,
    checks: AtomicUsize,
    running_checks: usize,
    drop_first_submit: bool,
    batches: Mutex<Vec<(String, String)>>,
    sent: Mutex<Vec<String>>,
}

impl LlmAdapter for TestBatches {
    fn name(&self) -> &str {
        "test-batches"
    }
    fn handles(&self, model: &str) -> bool {
        model == "gpt"
    }
    fn call<'a>(&'a self, _req: &'a LlmRequestRef<'a>) -> BoxFuture<'a, Result<LlmResponse, RuntimeError>> {
        Box::pin(async { panic!("a batch prompt is never sent as an ordinary call") })
    }
    fn batch(&self) -> Option<&dyn BatchApi> {
        Some(self)
    }
}

impl BatchApi for TestBatches {
    fn submit<'a>(&'a self, req: &'a LlmRequestRef<'a>, custom_id: &'a str) -> BoxFuture<'a, Result<String, RuntimeError>> {
        Box::pin(async move {
            let n = self.submitted.fetch_add(1, Ordering::SeqCst);
            let batch_id = format!("batch_{n}");
            self.batches.lock().unwrap().push((custom_id.to_string(), batch_id.clone()));
            self.sent.lock().unwrap().push(req.rendered.to_string());
            if self.drop_first_submit && n == 0 {
                return Err(RuntimeError::Other("the connection dropped after the provider accepted the batch".into()));
            }
            Ok(batch_id)
        })
    }
    fn find<'a>(&'a self, custom_id: &'a str) -> BoxFuture<'a, Result<Option<String>, RuntimeError>> {
        Box::pin(async move {
            self.found.fetch_add(1, Ordering::SeqCst);
            Ok(self.batches.lock().unwrap().iter().find(|(id, _)| id == custom_id).map(|(_, batch)| batch.clone()))
        })
    }
    fn check<'a>(&'a self, _req: &'a LlmRequestRef<'a>, batch_id: &'a str, _custom_id: &'a str) -> BoxFuture<'a, Result<BatchState, RuntimeError>> {
        Box::pin(async move {
            assert!(self.batches.lock().unwrap().iter().any(|(_, batch)| batch == batch_id), "a batch that was submitted");
            if self.checks.fetch_add(1, Ordering::SeqCst) < self.running_checks {
                return Ok(BatchState::Running { finished: Some(0), total: Some(1) });
            }
            let usage = TokenUsage { prompt_tokens: 1000, completion_tokens: 10, total_tokens: 1010, cache_read_tokens: 0, cache_write_tokens: 0 };
            Ok(BatchState::Answered(LlmResponse::new(json!("shipping"), usage)))
        })
    }
}

fn runtime(batches: &Arc<TestBatches>, visits: &Arc<AtomicUsize>) -> corvid_runtime::Runtime {
    let visits = visits.clone();
    corvid_runtime::Runtime::builder()
        .llm(batches.clone())
        .default_model("gpt")
        .model(
            corvid_runtime::RegisteredModel::new("gpt")
                .provider("openai")
                .cost_per_token_in(0.000002)
                .cost_per_token_out(0.000008)
                .cost_per_batch_token(0.000001, 0.000004),
        )
        .tool("record_visit", move |_| {
            let visits = visits.clone();
            async move { Ok(json!(visits.fetch_add(1, Ordering::SeqCst) + 1)) }
        })
        .build()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_batch_prompt_waits_for_its_answer_without_holding_a_worker() {
    let ir = Arc::new(corvid_driver::compile_to_ir(PROGRAM).unwrap_or_else(|d| panic!("{d:#?}")));
    let batches = Arc::new(TestBatches { running_checks: 1, ..Default::default() });
    let visits = Arc::new(AtomicUsize::new(0));
    let queue = Arc::new(DurableQueueRuntime::open_in_memory().unwrap());
    let job = queue.enqueue("main", json!([]), 3, 0.0, None, None).unwrap();
    let executor = Arc::new(corvid_vm::DefaultJobRuntimeExecutor::new(ir).with_durable_queue(queue.clone()));
    let run = |at: u64, worker: &'static str| {
        let leased = queue.lease_next_at(worker, 60_000, at).unwrap().expect("the job is leased");
        let (executor, runtime) = (executor.clone(), runtime(&batches, &visits));
        async move {
            let used = runtime.clone();
            let outcome = tokio::task::spawn_blocking(move || corvid_vm::JobRuntimeExecutor::execute(executor.as_ref(), &used, &leased))
                .await
                .unwrap()
                .unwrap();
            (outcome, runtime)
        }
    };
    let wait = |outcome: JobOutcome, worker: &str| {
        let JobOutcome::Wait { until_ms, reason } = outcome else { panic!("the job waits: {outcome:?}") };
        let waiting = queue.wait_leased(&job.id, worker, until_ms, reason.clone()).unwrap();
        assert_eq!((waiting.status, waiting.attempts), (QueueJobStatus::ProviderWait, 0));
        (until_ms, reason)
    };

    // The first run submits the batch and waits.
    let (outcome, _) = run(corvid_runtime::now_ms(), "first").await;
    let (until, reason) = wait(outcome, "first");
    assert!(reason.contains("batch_0") && reason.contains("classify"), "{reason}");
    assert_eq!(batches.submitted.load(Ordering::SeqCst), 1);
    assert_eq!(batches.sent.lock().unwrap().as_slice(), ["Classify \"my order never came\""]);

    // The next run finds it still running, and waits again.
    let (outcome, _) = run(until + 1, "second").await;
    let (until, reason) = wait(outcome, "second");
    assert!(reason.contains("0 of 1 answered"), "{reason}");

    // The run after takes the answer and finishes. Nothing ran twice.
    let (outcome, last) = run(until + 1, "third").await;
    assert!(matches!(outcome, JobOutcome::Success { .. }), "{outcome:?}");
    assert_eq!(batches.submitted.load(Ordering::SeqCst), 1, "submitted once");
    assert_eq!(visits.load(Ordering::SeqCst), 1, "the visit before the batch is not repeated");

    // Charged at the batch price: 1000 × $1 + 10 × $4 per million tokens.
    let usage = last.llm_usage_records();
    let batch_call = usage.iter().find(|record| record.prompt == "classify").expect("the batch call is in the usage ledger");
    assert!((batch_call.cost_usd.to_float() - 0.00104).abs() < 1e-12, "{}, not the ordinary $0.00208", batch_call.cost_usd);
}

/// A job that stopped after the provider accepted its batch, before the
/// batch id was recorded, finds the batch by its custom id. It never
/// submits again.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_batch_is_never_submitted_twice() {
    let ir = corvid_driver::compile_to_ir(PROGRAM).unwrap_or_else(|d| panic!("{d:#?}"));
    let batches = Arc::new(TestBatches { drop_first_submit: true, ..Default::default() });
    let visits = Arc::new(AtomicUsize::new(0));
    let queue = Arc::new(DurableQueueRuntime::open_in_memory().unwrap());
    let job = queue.enqueue("main", json!([]), 3, 0.0, None, None).unwrap();
    let attempt = || runtime(&batches, &visits).with_durable_job(queue.clone(), job.id.clone());

    let first = run_ir_with_runtime(&ir, None, vec![], &attempt()).await;
    assert!(format!("{:?}", first.unwrap_err()).contains("connection dropped"));
    let second = run_ir_with_runtime(&ir, None, vec![], &attempt()).await;
    assert!(format!("{:?}", second.unwrap_err()).contains("JobWaiting"), "the found batch is waited on");
    assert_eq!(batches.found.load(Ordering::SeqCst), 1, "the batch is looked up by its custom id");
    assert_eq!(batches.submitted.load(Ordering::SeqCst), 1, "and never submitted again");
    let third = run_ir_with_runtime(&ir, None, vec![], &attempt()).await.expect("answered");
    assert_eq!(third, corvid_vm::Value::String("shipping 1".into()));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_batch_prompt_outside_a_durable_job_is_refused_by_name() {
    let ir = corvid_driver::compile_to_ir(PROGRAM).unwrap_or_else(|d| panic!("{d:#?}"));
    let batches = Arc::new(TestBatches::default());
    let error = run_ir_with_runtime(&ir, None, vec![], &runtime(&batches, &Arc::default())).await.unwrap_err();
    let message = format!("{error}");
    assert!(message.contains("classify") && message.contains("corvid jobs enqueue"), "{message}");
    assert_eq!(batches.submitted.load(Ordering::SeqCst), 0, "nothing is sent");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_provider_with_no_batch_api_is_refused_never_sent_ordinarily() {
    let ir = corvid_driver::compile_to_ir(PROGRAM).unwrap_or_else(|d| panic!("{d:#?}"));
    let queue = Arc::new(DurableQueueRuntime::open_in_memory().unwrap());
    let job = queue.enqueue("main", json!([]), 0, 0.0, None, None).unwrap();
    let runtime = corvid_runtime::Runtime::builder()
        .llm(Arc::new(corvid_runtime::MockAdapter::new("gpt").reply("classify", json!("shipping"))))
        .default_model("gpt")
        .tool("record_visit", |_| async { Ok(json!(1)) })
        .build()
        .with_durable_job(queue, job.id);
    let message = format!("{}", run_ir_with_runtime(&ir, None, vec![], &runtime).await.unwrap_err());
    assert!(message.contains("no batch API"), "{message}");
}

fn errors(source: &str) -> Vec<String> {
    match corvid_driver::compile_to_ir(source) {
        Ok(_) => Vec::new(),
        Err(diagnostics) => diagnostics.into_iter().map(|d| format!("[{}] {}", d.code, d.message)).collect(),
    }
}

#[test]
fn a_prompt_a_batch_cannot_answer_is_refused_at_compile_time() {
    let streams = errors("prompt draft(name: String) -> Stream<String>:\n    with batch\n    \"Write to {name}\"\n");
    assert!(streams.iter().any(|e| e.starts_with("[E0260]") && e.contains("streams")), "{streams:#?}");
}

#[test]
fn batch_prices_come_as_a_pair() {
    let found = errors(
        "model fast:\n    provider: openai\n    name: \"gpt-4o-mini\"\n    input_cost_per_million: $0.15\n    output_cost_per_million: $0.60\n    batch_input_cost_per_million: $0.075\n",
    );
    assert!(found.iter().any(|e| e.contains("batch_output_cost_per_million")), "{found:#?}");
}

/// A provider whose batch API answers a function-calling prompt: its first
/// turn asks for `lookup("7")`, the turn after answers with text. Each
/// turn is submitted as its own batch (batch requests BR-6).
#[derive(Default)]
struct FunctionTurns {
    custom_ids: Mutex<Vec<String>>,
    /// What the function returned, as the second turn received it.
    function_results: Mutex<Vec<String>>,
}

impl LlmAdapter for FunctionTurns {
    fn name(&self) -> &str {
        "function-turns"
    }
    fn handles(&self, model: &str) -> bool {
        model == "gpt"
    }
    fn supports_tool_turns(&self) -> bool {
        true
    }
    fn call<'a>(&'a self, _req: &'a LlmRequestRef<'a>) -> BoxFuture<'a, Result<LlmResponse, RuntimeError>> {
        Box::pin(async { panic!("a batch prompt's turn is never sent as an ordinary call") })
    }
    fn batch(&self) -> Option<&dyn BatchApi> {
        Some(self)
    }
}

impl BatchApi for FunctionTurns {
    fn submit<'a>(&'a self, _req: &'a LlmRequestRef<'a>, custom_id: &'a str) -> BoxFuture<'a, Result<String, RuntimeError>> {
        Box::pin(async move {
            self.custom_ids.lock().unwrap().push(custom_id.to_string());
            Ok(format!("batch_{custom_id}"))
        })
    }
    fn find<'a>(&'a self, _custom_id: &'a str) -> BoxFuture<'a, Result<Option<String>, RuntimeError>> {
        Box::pin(async { Ok(None) })
    }
    fn check<'a>(&'a self, req: &'a LlmRequestRef<'a>, _batch_id: &'a str, _custom_id: &'a str) -> BoxFuture<'a, Result<BatchState, RuntimeError>> {
        Box::pin(async move {
            let usage = TokenUsage { prompt_tokens: 100, completion_tokens: 10, total_tokens: 110, cache_read_tokens: 0, cache_write_tokens: 0 };
            let history = req.tool_turn.map_or(0, |turn| turn.history.len());
            let answer = if history == 0 {
                json!({ "role": "assistant", "tool_calls": [{ "id": "call_1", "type": "function", "function": { "name": "lookup", "arguments": "{\"order\":\"7\"}" } }] })
            } else {
                let result = req.tool_turn.unwrap().history.last().unwrap()["content"].as_str().unwrap_or("").to_string();
                self.function_results.lock().unwrap().push(result.clone());
                json!(format!("shipping: {result}"))
            };
            Ok(BatchState::Answered(LlmResponse::new(answer, usage)))
        })
    }
}

const FUNCTION_PROGRAM: &str = "prompt triage(text: String, lookup: (String) -> String) -> String:\n    with batch\n    \"Triage {text}\"\n\n\
                                agent main() -> String:\n    return triage(\"order 7 never came\", fn (order) -> \"shipped yesterday\")\n";

/// Batch requests BR-6: a `with batch` prompt that calls functions sends
/// each model turn as its own batch from a durable job, waits between them,
/// runs the function when its turn's answer asks for it, and answers once
/// the last turn does.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_batch_prompt_that_calls_functions_sends_each_turn_as_its_own_batch() {
    let ir = Arc::new(corvid_driver::compile_to_ir(FUNCTION_PROGRAM).unwrap_or_else(|d| panic!("{d:#?}")));
    let turns = Arc::new(FunctionTurns::default());
    let queue = Arc::new(DurableQueueRuntime::open_in_memory().unwrap());
    let job = queue.enqueue("main", json!([]), 3, 0.0, None, None).unwrap();
    let executor = Arc::new(corvid_vm::DefaultJobRuntimeExecutor::new(ir).with_durable_queue(queue.clone()));
    let mut at = corvid_runtime::now_ms();
    let mut outcomes = Vec::new();
    for worker in ["first", "second", "third", "fourth"] {
        let leased = queue.lease_next_at(worker, 60_000, at).unwrap().expect("the job is leased");
        let runtime = corvid_runtime::Runtime::builder().llm(turns.clone()).default_model("gpt").build();
        let executor = executor.clone();
        let outcome = tokio::task::spawn_blocking(move || corvid_vm::JobRuntimeExecutor::execute(executor.as_ref(), &runtime, &leased))
            .await
            .unwrap()
            .unwrap();
        match outcome {
            JobOutcome::Wait { until_ms, reason } => {
                queue.wait_leased(&job.id, worker, until_ms, reason).unwrap();
                at = until_ms + 1;
                outcomes.push("wait");
            }
            JobOutcome::Success { .. } => {
                outcomes.push("done");
                break;
            }
            other => panic!("unexpected outcome {other:?}"),
        }
    }
    assert_eq!(outcomes, ["wait", "wait", "done"], "one wait per turn");
    let ids = turns.custom_ids.lock().unwrap().clone();
    assert_eq!(ids.len(), 2, "one batch per turn: {ids:?}");
    assert_ne!(ids[0], ids[1], "each turn has its own custom id");
    let results = turns.function_results.lock().unwrap().clone();
    assert_eq!(results.len(), 1, "the second turn is checked once: {results:?}");
    assert!(results[0].contains("shipped yesterday"), "the second turn carries the function's result: {results:?}");
}

/// A provider that cannot answer with function calls is refused by name,
/// never sent the turn.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_batch_prompt_that_calls_functions_needs_a_provider_that_answers_with_them() {
    let ir = corvid_driver::compile_to_ir(FUNCTION_PROGRAM).unwrap_or_else(|d| panic!("{d:#?}"));
    let batches = Arc::new(TestBatches::default());
    let queue = Arc::new(DurableQueueRuntime::open_in_memory().unwrap());
    let job = queue.enqueue("main", json!([]), 3, 0.0, None, None).unwrap();
    let runtime = corvid_runtime::Runtime::builder().llm(batches.clone()).default_model("gpt").build().with_durable_job(queue, job.id);
    let message = format!("{}", run_ir_with_runtime(&ir, None, vec![], &runtime).await.unwrap_err());
    assert!(message.contains("cannot answer with function calls"), "{message}");
    assert_eq!(batches.submitted.load(Ordering::SeqCst), 0, "nothing was sent");
}
