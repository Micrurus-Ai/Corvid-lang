//! A function-calling prompt with `with repair N`, in a durable job.
//!
//! The prompt journals its own turns and functions
//! (`corvid-vm/src/interp/prompt/journal.rs`), named by a fingerprint of
//! its first request. A `with repair N` retry never goes through that
//! journal: the retry is sent as an ordinary model call, without the
//! functions, so the job's call journal names it, by what it answers (the
//! prompt's text and the refused reply), as it names every other retry
//! (`call_label` in `corvid-runtime/src/runtime/job_journal.rs`). The
//! words saying why the reply was refused are in neither name, so a job
//! resumed by a release that words a refusal differently is served its
//! retry (readiness item 425, found with 421).

use corvid_driver::run_ir_with_runtime;
use corvid_runtime::llm::{LlmAdapter, LlmRequestRef, LlmResponse, TokenUsage};
use corvid_runtime::queue::{DurableQueueRuntime, JobCheckpointKind};
use corvid_runtime::RuntimeError;
use serde_json::{json, Value};
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

const PROGRAM: &str = "prompt triage(text: String, lookup: (String) -> String) -> String:\n    with repair 1\n    with judged \"names when the order shipped\" min 0.5\n    \"\"\"Triage {text}\"\"\"\n\n\
                       agent main() -> String:\n    return triage(\"order 7 never came\", fn (order) -> \"shipped yesterday\")\n";

/// The marker every retry's text holds after the prompt's own text.
const RETRY_MARKER: &str = "Your previous response was:";

/// A model whose first turn asks for `lookup("7")` and whose second turn
/// answers `draft`, which the judge scores below the floor. The retry is
/// answered in full and passes. It counts every call, and keeps the retry's
/// request as the journal sees it.
#[derive(Default)]
struct Triage {
    asked: AtomicUsize,
    retry: Mutex<Option<(String, String, String, Value)>>,
}

impl LlmAdapter for Triage {
    fn name(&self) -> &str {
        "triage"
    }
    fn handles(&self, model: &str) -> bool {
        model == "gpt"
    }
    fn supports_tool_turns(&self) -> bool {
        true
    }
    fn call<'a>(&'a self, req: &'a LlmRequestRef<'a>) -> BoxFuture<'a, Result<LlmResponse, RuntimeError>> {
        self.asked.fetch_add(1, Ordering::SeqCst);
        let answer = if req.prompt == corvid_runtime::judged_guard::JUDGE_PROMPT_NAME {
            json!({ "score": if req.rendered.contains("VALUE:\ndraft") { 0.1 } else { 0.9 } })
        } else if let Some(turn) = req.tool_turn {
            if turn.history.is_empty() {
                json!({ "role": "assistant", "tool_calls": [{ "id": "call_1", "type": "function", "function": { "name": "lookup", "arguments": "{\"order\":\"7\"}" } }] })
            } else {
                json!("draft")
            }
        } else {
            assert!(req.rendered.contains(RETRY_MARKER), "the only call without functions is the retry: {}", req.rendered);
            *self.retry.lock().unwrap() = Some((req.prompt.to_string(), req.model.to_string(), req.rendered.to_string(), json!(req.args)));
            json!("Shipped yesterday; it should arrive today.")
        };
        Box::pin(async move { Ok(LlmResponse::new(answer, TokenUsage::default())) })
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_function_calling_prompts_retry_is_journalled_by_what_it_answers() {
    let ir = corvid_driver::compile_to_ir(PROGRAM).unwrap_or_else(|d| panic!("{d:#?}"));
    let model = Arc::new(Triage::default());
    let queue = Arc::new(DurableQueueRuntime::open_in_memory().unwrap());
    let job = queue.enqueue("main", json!([]), 3, 0.0, None, None).unwrap();
    let attempt = || {
        corvid_runtime::Runtime::builder()
            .llm(model.clone())
            .default_model("gpt")
            .build()
            .with_durable_job(queue.clone(), job.id.clone())
    };

    // Two turns, two judgements and one retry.
    let first = run_ir_with_runtime(&ir, None, vec![], &attempt()).await.expect("the retry passes");
    assert_eq!(first, corvid_vm::Value::String("Shipped yesterday; it should arrive today.".into()));
    assert_eq!(model.asked.load(Ordering::SeqCst), 5);

    // The prompt's own journal holds its turns and nothing of the retry.
    let checkpoints = queue.resume_state(&job.id).unwrap().checkpoints;
    let turns: Vec<_> = checkpoints.iter().filter(|c| c.label.starts_with("prompt/")).collect();
    assert_eq!(turns.len(), 2, "the function's result and the final turn: {checkpoints:#?}");
    assert!(turns.iter().all(|c| !c.payload.to_string().contains(RETRY_MARKER)), "{turns:#?}");

    // The retry is in the call journal, named by the prompt's text and the
    // refused reply, with no word of why the reply was refused.
    let (prompt, model_name, rendered, args) = model.retry.lock().unwrap().clone().expect("the retry was sent");
    let (asked, refused) = rendered.split_once(&format!("\n\n{RETRY_MARKER}\n")).expect("a retry's text");
    let refused_reply: Value = serde_json::from_str(refused.lines().next().unwrap()).unwrap();
    assert_eq!(refused_reply, json!("draft"));
    let identity = json!({ "prompt": prompt, "model": model_name, "rendered": { "repair_retry": { "prompt": asked, "refused_reply": refused_reply } }, "args": args });
    let named = format!("call/model/{}/1", corvid_models::sha256_hex(json!({ "kind": "model", "identity": identity }).to_string().as_bytes()));
    let retry = checkpoints.iter().find(|c| c.label == named).unwrap_or_else(|| panic!("the retry is journalled as {named}: {checkpoints:#?}"));
    assert_eq!(retry.kind, JobCheckpointKind::CallResult);
    assert_eq!(retry.payload["result"]["response"], json!("Shipped yesterday; it should arrive today."));

    // Resumed, the job asks the model nothing again.
    let resumed = run_ir_with_runtime(&ir, None, vec![], &attempt()).await.expect("served from the journal");
    assert_eq!(resumed, first);
    assert_eq!(model.asked.load(Ordering::SeqCst), 5, "the resumed job makes no new model call");
}
