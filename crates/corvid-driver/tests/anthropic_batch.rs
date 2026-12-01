//! Batch requests BR-3c: a `with batch` prompt to an Anthropic model goes
//! through Message Batches. The request is submitted under the call's
//! custom id; the job waits while the batch is in progress; the answer is
//! read from the batch's results exactly as an ordinary message is. A job
//! that cannot tell whether its batch was submitted is refused by name, and
//! never submits again.

use corvid_driver::run_ir_with_runtime;
use corvid_runtime::queue::DurableQueueRuntime;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

const PROGRAM: &str = "model careful:\n    provider: anthropic\n    name: \"claude-haiku-4-5\"\n\n\
                       prompt classify(text: String) -> String:\n    route:\n        _ -> careful\n    with batch\n    \"Classify {text}\"\n\n\
                       agent main() -> String:\n    return classify(\"my order never came\")\n";

/// The submitted batch, kept so its results can answer it.
#[derive(Clone, Default)]
struct Submitted(Arc<Mutex<Option<Value>>>);

impl Respond for Submitted {
    fn respond(&self, request: &Request) -> ResponseTemplate {
        *self.0.lock().unwrap() = Some(serde_json::from_slice(&request.body).unwrap());
        ResponseTemplate::new(200).set_body_json(json!({ "id": "msgbatch_1", "processing_status": "in_progress" }))
    }
}

struct Results(Submitted);

impl Respond for Results {
    fn respond(&self, _request: &Request) -> ResponseTemplate {
        let custom_id = self.0 .0.lock().unwrap().as_ref().unwrap()["requests"][0]["custom_id"].clone();
        let line = json!({
            "custom_id": custom_id,
            "result": { "type": "succeeded", "message": {
                "content": [{ "type": "text", "text": "shipping" }],
                "usage": { "input_tokens": 12, "output_tokens": 1 }
            }},
        });
        ResponseTemplate::new(200).set_body_string(format!("{line}\n"))
    }
}

fn attempt(server: &MockServer, queue: &Arc<DurableQueueRuntime>, job: &str) -> corvid_runtime::Runtime {
    corvid_runtime::Runtime::builder()
        .llm(Arc::new(corvid_runtime::AnthropicAdapter::new("sk-ant-test").with_base_url(server.uri())))
        .build()
        .with_durable_job(queue.clone(), job.to_string())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_batch_prompt_goes_through_anthropic_message_batches() {
    let server = MockServer::start().await;
    let submitted = Submitted::default();
    Mock::given(method("POST"))
        .and(path("/v1/messages/batches"))
        .and(header("anthropic-version", "2023-06-01"))
        .respond_with(submitted.clone())
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/messages/batches/msgbatch_1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "id": "msgbatch_1", "processing_status": "in_progress",
            "request_counts": { "processing": 1, "succeeded": 0, "errored": 0, "canceled": 0, "expired": 0 }
        })))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/messages/batches/msgbatch_1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "id": "msgbatch_1", "processing_status": "ended",
            "request_counts": { "processing": 0, "succeeded": 1, "errored": 0, "canceled": 0, "expired": 0 }
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET")).and(path("/v1/messages/batches/msgbatch_1/results")).respond_with(Results(submitted.clone())).mount(&server).await;

    let ir = corvid_driver::compile_to_ir(PROGRAM).unwrap_or_else(|d| panic!("{d:#?}"));
    let queue = Arc::new(DurableQueueRuntime::open_in_memory().unwrap());
    let job = queue.enqueue("main", json!([]), 0, 0.0, None, None).unwrap();

    let waiting = run_ir_with_runtime(&ir, None, vec![], &attempt(&server, &queue, &job.id)).await.unwrap_err();
    assert!(format!("{waiting:?}").contains("msgbatch_1"), "{waiting:?}");
    let request = submitted.0.lock().unwrap().clone().expect("submitted");
    assert!(request["requests"][0]["custom_id"].as_str().unwrap().starts_with("corvid-"));
    assert_eq!(request["requests"][0]["params"]["model"], "claude-haiku-4-5", "the provider's id for the declared model");

    let running = run_ir_with_runtime(&ir, None, vec![], &attempt(&server, &queue, &job.id)).await.unwrap_err();
    assert!(format!("{running:?}").contains("0 of 1 answered"), "{running:?}");

    let answered = run_ir_with_runtime(&ir, None, vec![], &attempt(&server, &queue, &job.id)).await.expect("answered");
    assert_eq!(answered, corvid_vm::Value::String("shipping".into()));
}

/// A submission whose outcome is unknown is never repeated: Anthropic's
/// batches cannot be found by their request's id, so the job is refused
/// by name and a person checks the console.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_batch_whose_submission_is_unknown_is_refused_never_submitted_again() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages/batches"))
        .respond_with(ResponseTemplate::new(502).set_body_string("bad gateway"))
        .expect(1)
        .mount(&server)
        .await;
    let ir = corvid_driver::compile_to_ir(PROGRAM).unwrap_or_else(|d| panic!("{d:#?}"));
    let queue = Arc::new(DurableQueueRuntime::open_in_memory().unwrap());
    let job = queue.enqueue("main", json!([]), 0, 0.0, None, None).unwrap();

    let first = run_ir_with_runtime(&ir, None, vec![], &attempt(&server, &queue, &job.id)).await.unwrap_err();
    assert!(format!("{first}").contains("502"), "{first}");
    let second = format!("{}", run_ir_with_runtime(&ir, None, vec![], &attempt(&server, &queue, &job.id)).await.unwrap_err());
    assert!(second.contains("may have been submitted") && second.contains("Anthropic console"), "{second}");
}

/// A submission the provider certainly refused submitted nothing, so the
/// next run submits again.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_certainly_refused_submission_is_submitted_again() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages/batches"))
        .respond_with(ResponseTemplate::new(429).set_body_string("rate limited"))
        .up_to_n_times(1)
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/messages/batches"))
        .and(header("x-api-key", "sk-ant-test"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "id": "msgbatch_2", "processing_status": "in_progress" })))
        .expect(1)
        .mount(&server)
        .await;
    let ir = corvid_driver::compile_to_ir(PROGRAM).unwrap_or_else(|d| panic!("{d:#?}"));
    let queue = Arc::new(DurableQueueRuntime::open_in_memory().unwrap());
    let job = queue.enqueue("main", json!([]), 0, 0.0, None, None).unwrap();

    let first = format!("{}", run_ir_with_runtime(&ir, None, vec![], &attempt(&server, &queue, &job.id)).await.unwrap_err());
    assert!(first.contains("refused the batch, so nothing was submitted"), "{first}");
    let second = run_ir_with_runtime(&ir, None, vec![], &attempt(&server, &queue, &job.id)).await.unwrap_err();
    assert!(format!("{second:?}").contains("msgbatch_2"), "submitted again and waiting: {second:?}");
}
