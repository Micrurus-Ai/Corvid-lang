//! Batch requests BR-1: inside a durable job every model and tool call is
//! journaled, and a job that runs again, from the start, as a resumed job
//! does, is served each recorded result instead of calling again. A resumed
//! job repeats no paid call and no side effect. Outside a job nothing is
//! journaled, and a secret is never written to the journal.

use corvid_driver::run_ir_with_runtime;
use corvid_runtime::queue::{DurableQueueRuntime, JobCheckpointKind};
use corvid_vm::Value;
use serde_json::json;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const PROGRAM: &str = "model fast:\n    provider: openai\n    name: \"gpt-4o-mini\"\n\n\
                       tool record_visit(name: String) -> Int\n\n\
                       tool flaky() -> Int\n\n\
                       prompt greet(name: String) -> String:\n    route:\n        _ -> fast\n    \"Greet {name}\"\n\n\
                       agent main() -> String:\n    visits = record_visit(\"ana\")\n    hello = greet(\"ana\")\n    again = record_visit(\"ana\")\n    step = flaky()\n    return hello + \" \" + visits.to_string() + \" \" + again.to_string() + \" \" + step.to_string()\n";

async fn provider() -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "choices": [{"index": 0, "message": {"role": "assistant", "content": "Hello, Ana."}, "finish_reason": "stop"}]
        })))
        .mount(&server)
        .await;
    server
}

struct Counters {
    visits: Arc<AtomicUsize>,
    flaky_attempts: Arc<AtomicUsize>,
}

/// A runtime whose `record_visit` counts real visits, and whose `flaky`
/// fails the first time it runs and succeeds after.
fn runtime(server: &MockServer, counters: &Counters) -> corvid_runtime::Runtime {
    let visits = counters.visits.clone();
    let flaky = counters.flaky_attempts.clone();
    corvid_runtime::Runtime::builder()
        .llm(Arc::new(corvid_runtime::OpenAiAdapter::new("sk-test").with_base_url(server.uri())))
        .tool("record_visit", move |_args| {
            let visits = visits.clone();
            async move { Ok(json!(visits.fetch_add(1, Ordering::SeqCst) + 1)) }
        })
        .tool("flaky", move |_args| {
            let flaky = flaky.clone();
            async move {
                if flaky.fetch_add(1, Ordering::SeqCst) == 0 {
                    Err(corvid_runtime::RuntimeError::ToolFailed { tool: "flaky".into(), message: "not yet".into() })
                } else {
                    Ok(json!(7))
                }
            }
        })
        .build()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_job_that_runs_again_repeats_no_call_it_already_made() {
    let ir = corvid_driver::compile_to_ir(PROGRAM).unwrap_or_else(|d| panic!("{d:#?}"));
    let server = provider().await;
    let counters = Counters { visits: Arc::default(), flaky_attempts: Arc::default() };
    let queue = Arc::new(DurableQueueRuntime::open_in_memory().expect("queue"));
    let job = queue.enqueue("main", json!([]), 0, 0.0, None, None).expect("enqueue");

    // The first attempt visits twice and greets once, then `flaky` fails.
    let first = run_ir_with_runtime(&ir, None, vec![], &runtime(&server, &counters).with_durable_job(queue.clone(), job.id.clone())).await;
    assert!(first.is_err(), "the first attempt fails at `flaky`");
    assert_eq!(counters.visits.load(Ordering::SeqCst), 2);
    assert_eq!(server.received_requests().await.unwrap().len(), 1);

    // The job runs again from the start: both visits and the greeting are
    // served from its journal; only `flaky` runs again, and succeeds.
    let second = run_ir_with_runtime(&ir, None, vec![], &runtime(&server, &counters).with_durable_job(queue.clone(), job.id.clone()))
        .await
        .expect("the second attempt finishes");
    assert_eq!(second, Value::String("Hello, Ana. 1 2 7".into()), "the recorded results, in their order");
    assert_eq!(counters.visits.load(Ordering::SeqCst), 2, "no visit is repeated");
    assert_eq!(server.received_requests().await.unwrap().len(), 1, "the provider is not asked again");
    assert_eq!(counters.flaky_attempts.load(Ordering::SeqCst), 2, "the call that failed runs again");

    let journaled = queue.resume_state(&job.id).unwrap().checkpoints.into_iter().filter(|c| c.kind == JobCheckpointKind::CallResult).count();
    assert_eq!(journaled, 4, "two visits, the greeting and the successful `flaky`");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn outside_a_job_nothing_is_journaled() {
    let ir = corvid_driver::compile_to_ir(PROGRAM).unwrap_or_else(|d| panic!("{d:#?}"));
    let server = provider().await;
    let counters = Counters { visits: Arc::default(), flaky_attempts: Arc::new(AtomicUsize::new(1)) };
    let runtime = runtime(&server, &counters);
    run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("runs");
    run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("runs again");
    assert_eq!(counters.visits.load(Ordering::SeqCst), 4, "each run visits for real");
    assert_eq!(server.received_requests().await.unwrap().len(), 2);
}
