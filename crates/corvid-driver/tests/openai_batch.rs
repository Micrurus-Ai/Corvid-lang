//! Batch requests BR-3b: a `with batch` prompt to an OpenAI model goes
//! through the OpenAI Batch API. Its request is uploaded as a one-line JSONL
//! file and a batch is created over it, carrying the call's custom id; the
//! job waits while the batch runs; the answer is read from the batch's
//! output file exactly as an ordinary completion is. A batch is found again
//! by the custom id in its metadata, across every page of the list.

use corvid_driver::run_ir_with_runtime;
use corvid_runtime::llm::batch::BatchApi;
use corvid_runtime::queue::DurableQueueRuntime;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

const PROGRAM: &str = "model fast:\n    provider: openai\n    name: \"gpt-4o-mini\"\n\n\
                       prompt classify(text: String) -> String:\n    route:\n        _ -> fast\n    with batch\n    \"Classify {text}\"\n\n\
                       agent main() -> String:\n    return classify(\"my order never came\")\n";

/// The uploaded batch line, kept so the batch's results can answer it.
#[derive(Clone, Default)]
struct Uploaded(Arc<Mutex<Option<Value>>>);

impl Respond for Uploaded {
    fn respond(&self, request: &Request) -> ResponseTemplate {
        let body = String::from_utf8_lossy(&request.body).to_string();
        let line = body.lines().find(|line| line.starts_with("{\"")).expect("the request's JSONL line is uploaded");
        *self.0.lock().unwrap() = Some(serde_json::from_str(line).unwrap());
        ResponseTemplate::new(200).set_body_json(json!({ "id": "file-in", "purpose": "batch" }))
    }
}

/// The batch's output file: the answer to the uploaded line.
struct Results(Uploaded);

impl Respond for Results {
    fn respond(&self, _request: &Request) -> ResponseTemplate {
        let custom_id = self.0 .0.lock().unwrap().as_ref().unwrap()["custom_id"].clone();
        let line = json!({
            "custom_id": custom_id,
            "response": { "status_code": 200, "body": {
                "choices": [{ "index": 0, "message": { "role": "assistant", "content": "shipping" }, "finish_reason": "stop" }],
                "usage": { "prompt_tokens": 12, "completion_tokens": 1, "total_tokens": 13 }
            }},
            "error": null,
        });
        ResponseTemplate::new(200).set_body_string(format!("{line}\n"))
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_batch_prompt_goes_through_the_openai_batch_api() {
    let server = MockServer::start().await;
    let uploaded = Uploaded::default();
    Mock::given(method("POST")).and(path("/v1/files")).respond_with(uploaded.clone()).expect(1).mount(&server).await;
    Mock::given(method("POST"))
        .and(path("/v1/batches"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "id": "batch_abc", "status": "validating" })))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/batches/batch_abc"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "id": "batch_abc", "status": "in_progress", "request_counts": { "total": 1, "completed": 0, "failed": 0 }
        })))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/batches/batch_abc"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "id": "batch_abc", "status": "completed", "output_file_id": "file-out", "error_file_id": null,
            "request_counts": { "total": 1, "completed": 1, "failed": 0 }
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET")).and(path("/v1/files/file-out/content")).respond_with(Results(uploaded.clone())).mount(&server).await;

    let ir = corvid_driver::compile_to_ir(PROGRAM).unwrap_or_else(|d| panic!("{d:#?}"));
    let queue = Arc::new(DurableQueueRuntime::open_in_memory().unwrap());
    let job = queue.enqueue("main", json!([]), 0, 0.0, None, None).unwrap();
    let attempt = || {
        corvid_runtime::Runtime::builder()
            .llm(Arc::new(corvid_runtime::OpenAiAdapter::new("sk-test").with_base_url(server.uri())))
            .build()
            .with_durable_job(queue.clone(), job.id.clone())
    };

    let submitted = run_ir_with_runtime(&ir, None, vec![], &attempt()).await.unwrap_err();
    assert!(format!("{submitted:?}").contains("batch_abc"), "{submitted:?}");
    let line = uploaded.0.lock().unwrap().clone().expect("uploaded");
    assert_eq!(line["url"], "/v1/chat/completions");
    assert_eq!(line["body"]["model"], "gpt-4o-mini", "the provider's id for the declared model");
    assert!(line["body"].to_string().contains("my order never came"));
    let batches: Vec<Value> = server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .filter(|request| request.url.path() == "/v1/batches")
        .map(|request| serde_json::from_slice(&request.body).unwrap())
        .collect();
    assert_eq!(batches[0]["metadata"]["corvid_custom_id"], line["custom_id"], "the batch carries the custom id");
    assert_eq!(batches[0]["completion_window"], "24h");

    let running = run_ir_with_runtime(&ir, None, vec![], &attempt()).await.unwrap_err();
    assert!(format!("{running:?}").contains("0 of 1 answered"), "{running:?}");

    let answered = run_ir_with_runtime(&ir, None, vec![], &attempt()).await.expect("answered");
    assert_eq!(answered, corvid_vm::Value::String("shipping".into()));
}

/// A job that lost its batch id finds the batch by its custom id, on any
/// page of the list.
#[tokio::test]
async fn a_batch_is_found_by_its_custom_id_on_any_page() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/batches"))
        .and(query_param("after", "batch_2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "data": [{ "id": "batch_3", "metadata": { "corvid_custom_id": "corvid-wanted" } }], "has_more": false
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/batches"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "data": [{ "id": "batch_1", "metadata": {} }, { "id": "batch_2", "metadata": { "corvid_custom_id": "corvid-other" } }],
            "has_more": true
        })))
        .mount(&server)
        .await;
    let adapter = corvid_runtime::OpenAiAdapter::new("sk-test").with_base_url(server.uri());
    assert_eq!(adapter.find("corvid-wanted").await.unwrap().as_deref(), Some("batch_3"));
    assert_eq!(adapter.find("corvid-missing").await.unwrap(), None, "none after the last page");
}

/// A request the batch could not answer fails with the provider's reason.
#[tokio::test]
async fn a_request_the_batch_could_not_answer_fails_with_the_providers_reason() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/batches/batch_x"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "id": "batch_x", "status": "completed", "output_file_id": null, "error_file_id": "file-err" })))
        .mount(&server)
        .await;
    let line = json!({ "custom_id": "corvid-a", "response": { "status_code": 400, "body": { "error": { "message": "the model does not exist" } } }, "error": null });
    Mock::given(method("GET"))
        .and(path("/v1/files/file-err/content"))
        .respond_with(ResponseTemplate::new(200).set_body_string(format!("{line}\n")))
        .mount(&server)
        .await;
    let adapter = corvid_runtime::OpenAiAdapter::new("sk-test").with_base_url(server.uri());
    let req = corvid_runtime::llm::LlmRequest {
        output_type: None,
        cache_point: None,
        declared_in: None,
        prompt: "classify".into(),
        model: "gpt-4o-mini".into(),
        rendered: "Classify".into(),
        args: vec![],
        output_schema: None,
        sampling: Default::default(),
        messages: Vec::new(),
    };
    match adapter.check(&req.as_ref(), "batch_x", "corvid-a").await.unwrap() {
        corvid_runtime::llm::batch::BatchState::Failed(reason) => assert!(reason.contains("the model does not exist"), "{reason}"),
        other => panic!("{other:?}"),
    }
}
