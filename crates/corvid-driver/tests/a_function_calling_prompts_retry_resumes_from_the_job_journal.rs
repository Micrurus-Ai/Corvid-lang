//! A function-calling prompt with `with repair N`, in a durable job.
//!
//! The retry is one more turn of the prompt's conversation (readiness item
//! 433): the refused answer and what refused it go on as the next turns,
//! the functions are still offered, and the model sees every result they
//! gave. So a retry can answer from what the first answer looked up. The
//! retry's turns are journalled with the conversation's own
//! (`corvid-runtime/src/prompt_functions/journal.rs`), under the same name,
//! with nothing of the words saying why the reply was refused, so a resumed
//! job asks the model nothing again.
//!
//! A job an earlier release saved holds no retry turns: that release sent
//! the retry as an ordinary model call, without the functions, and named it
//! in the job's call journal by what it answers. Such a job still resumes
//! without asking again.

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

/// The words a refusal by the judge opens with, in the retry's turn.
const JUDGE_REFUSED: &str = "A judge refused it:";

/// A model whose first turn asks for `lookup("7")` and whose second turn
/// answers `draft`, which the judge scores below the floor. The retry turn
/// answers with what `lookup` said, which it can read only in the
/// conversation it was given. It counts every call, and keeps the first
/// turn's request.
#[derive(Default)]
struct Triage {
    asked: AtomicUsize,
    first_turn: Mutex<Option<(String, Vec<Value>)>>,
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
        } else {
            let turn = req.tool_turn.expect("every turn, the retry's too, offers the functions");
            assert!(!req.rendered.contains("Your previous response was:"), "the retry turn carries the prompt's own text: {}", req.rendered);
            let history = &turn.history;
            let looked_up = history.iter().find(|t| t["role"] == "tool").and_then(|t| t["content"].as_str());
            let retrying = history.last().is_some_and(|t| t["role"] == "user" && t["content"].as_str().is_some_and(|c| c.starts_with(JUDGE_REFUSED)));
            match (history.is_empty(), retrying, looked_up) {
                (true, _, _) => {
                    *self.first_turn.lock().unwrap() = Some((req.rendered.to_string(), req.args[..req.args.len() - 1].to_vec()));
                    json!({ "role": "assistant", "tool_calls": [{ "id": "call_1", "type": "function", "function": { "name": "lookup", "arguments": "{\"order\":\"7\"}" } }] })
                }
                (false, false, _) => json!("draft"),
                (false, true, Some(result)) => json!(format!("The order {}.", result.trim_matches('"'))),
                (false, true, None) => json!("I do not know when it shipped."),
            }
        };
        Box::pin(async move { Ok(LlmResponse::new(answer, TokenUsage::default())) })
    }
}

fn runtime(model: &Arc<Triage>, queue: &Arc<DurableQueueRuntime>, job: &str) -> corvid_runtime::Runtime {
    corvid_runtime::Runtime::builder()
        .llm(model.clone())
        .default_model("gpt")
        .build()
        .with_durable_job(queue.clone(), job.to_string())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_function_calling_prompts_retry_reads_the_results_and_resumes_from_its_journal() {
    let ir = corvid_driver::compile_to_ir(PROGRAM).unwrap_or_else(|d| panic!("{d:#?}"));
    let model = Arc::new(Triage::default());
    let queue = Arc::new(DurableQueueRuntime::open_in_memory().unwrap());
    let job = queue.enqueue("main", json!([]), 3, 0.0, None, None).unwrap();

    // Two turns, a judgement, the retry turn and a second judgement.
    let first = run_ir_with_runtime(&ir, None, vec![], &runtime(&model, &queue, &job.id)).await.expect("the retry passes");
    assert_eq!(first, corvid_vm::Value::String("The order shipped yesterday.".into()), "the retry read what `lookup` said");
    assert_eq!(model.asked.load(Ordering::SeqCst), 5);

    // The conversation's journal holds the function's result, the refused
    // answer and the retry's answer, under one name, with no word of why
    // the answer was refused.
    let checkpoints = queue.resume_state(&job.id).unwrap().checkpoints;
    let turns: Vec<_> = checkpoints.iter().filter(|c| c.label.starts_with("prompt/")).collect();
    assert_eq!(turns.len(), 3, "{checkpoints:#?}");
    assert!(turns.iter().all(|c| c.label == turns[0].label), "{turns:#?}");
    assert_eq!(turns[1].payload["response"], json!("draft"));
    assert_eq!(turns[2].kind, JobCheckpointKind::AgentStep);
    assert_eq!(turns[2].payload["response"], json!("The order shipped yesterday."));
    assert_eq!(turns[2].payload["retry_of"], json!("draft"));
    assert!(checkpoints.iter().all(|c| !c.payload.to_string().contains(JUDGE_REFUSED)), "{checkpoints:#?}");

    // Resumed, the job asks the model nothing again.
    let resumed = run_ir_with_runtime(&ir, None, vec![], &runtime(&model, &queue, &job.id)).await.expect("served from the journal");
    assert_eq!(resumed, first);
    assert_eq!(model.asked.load(Ordering::SeqCst), 5, "the resumed job makes no new model call");
}

/// A job an earlier release saved: the conversation's two turns, the two
/// judgements, and the retry as that release sent it, an ordinary model
/// call named in the call journal by what it answers. Built here from a
/// run of today's release, with the retry turn taken out and the call put
/// in its place.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_job_an_earlier_release_saved_with_its_retry_outside_the_conversation_still_resumes() {
    let ir = corvid_driver::compile_to_ir(PROGRAM).unwrap_or_else(|d| panic!("{d:#?}"));
    let model = Arc::new(Triage::default());
    let queue = Arc::new(DurableQueueRuntime::open_in_memory().unwrap());
    let today = queue.enqueue("main", json!([]), 3, 0.0, None, None).unwrap();
    run_ir_with_runtime(&ir, None, vec![], &runtime(&model, &queue, &today.id)).await.expect("the retry passes");
    let (rendered, args) = model.first_turn.lock().unwrap().clone().expect("the first turn was sent");

    let earlier = queue.enqueue("main", json!([]), 3, 0.0, None, None).unwrap();
    for checkpoint in queue.resume_state(&today.id).unwrap().checkpoints {
        if checkpoint.payload.get("retry_of").is_some() {
            continue;
        }
        queue.record_checkpoint(&earlier.id, checkpoint.kind, checkpoint.label, checkpoint.payload, None).unwrap();
    }
    // The name that release gave its retry (`call_label` in
    // `corvid-runtime/src/runtime/job_journal.rs`).
    let identity = json!({ "prompt": "triage", "model": "gpt", "rendered": { "repair_retry": { "prompt": rendered, "refused_reply": "draft" } }, "args": args });
    let named = format!("call/model/{}/1", corvid_models::sha256_hex(json!({ "kind": "model", "identity": identity }).to_string().as_bytes()));
    // The answer today's run judged, so its judgement is served too.
    let answer = "The order shipped yesterday.";
    queue
        .record_checkpoint(&earlier.id, JobCheckpointKind::CallResult, named, json!({ "result": { "response": answer, "usage": TokenUsage::default() } }), None)
        .unwrap();

    let asked = model.asked.load(Ordering::SeqCst);
    let resumed = run_ir_with_runtime(&ir, None, vec![], &runtime(&model, &queue, &earlier.id)).await.expect("served from the journal");
    assert_eq!(resumed, corvid_vm::Value::String(answer.into()));
    assert_eq!(model.asked.load(Ordering::SeqCst), asked, "the resumed job makes no new model call");
}
