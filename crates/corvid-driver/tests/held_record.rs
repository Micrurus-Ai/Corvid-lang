//! A request held for approval does what comes before each `approve` once
//! (`docs/proposals/an-approval-step-runs-once-and-names-who-may-approve.md`).
//!
//! The request runs again from its start on each approval's run. Bound to
//! its record (`corvid_runtime::held_record`), every model and tool call
//! made before the last approved step is served from the record, so the
//! provider is asked once, the tool runs once and the model's cost is
//! charged once. A call the record does not hold is refused, not made. The
//! record is on disk, written as each call finishes, so a run that stops
//! partway, or a server that restarts, repeats only what did not finish.

use corvid_driver::run_ir_with_runtime;
use corvid_runtime::granted_approval::{Call, GrantedApprover};
use corvid_runtime::held_record::HeldRecord;
use corvid_runtime::held_requests::HeldRequestStore;
use corvid_vm::Value;
use serde_json::json;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const PROGRAM: &str = "model fast:\n    provider: openai\n    name: \"gpt-4o-mini\"\n\n\
                       tool charge(amount: Int) -> Int\n\n\
                       tool notify(note: String) -> Int\n\n\
                       prompt summarize(amount: Int) -> String:\n    route:\n        _ -> fast\n    \"Summarize a payment of {amount}\"\n\n\
                       agent pay(amount: Int) -> String:\n    summary = summarize(amount)\n    charged = charge(amount)\n    approve First(amount)\n    between = notify(\"between\")\n    approve Second(amount)\n    after = notify(\"after\")\n    return summary + \" \" + charged.to_string() + \" \" + between.to_string() + \" \" + after.to_string()\n";

async fn provider() -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "choices": [{"index": 0, "message": {"role": "assistant", "content": "A payment."}, "finish_reason": "stop"}],
            "usage": {"prompt_tokens": 10, "completion_tokens": 3, "total_tokens": 13}
        })))
        .mount(&server)
        .await;
    server
}

#[derive(Default)]
struct Counters {
    charges: Arc<AtomicUsize>,
    notes: Arc<AtomicUsize>,
    /// How many times `notify("after")` fails before it succeeds.
    after_failures: Arc<AtomicUsize>,
}

fn runtime(server: &MockServer, counters: &Counters) -> corvid_runtime::Runtime {
    let charges = counters.charges.clone();
    let notes = counters.notes.clone();
    let after_failures = counters.after_failures.clone();
    corvid_runtime::Runtime::builder()
        .llm(Arc::new(corvid_runtime::OpenAiAdapter::new("sk-test").with_base_url(server.uri())))
        .tool("charge", move |_args| {
            let charges = charges.clone();
            async move { Ok(json!(charges.fetch_add(1, Ordering::SeqCst) + 1)) }
        })
        .tool("notify", move |args| {
            let notes = notes.clone();
            let after_failures = after_failures.clone();
            async move {
                if args.first() == Some(&json!("after")) && after_failures.load(Ordering::SeqCst) > 0 {
                    after_failures.fetch_sub(1, Ordering::SeqCst);
                    return Err(corvid_runtime::RuntimeError::ToolFailed { tool: "notify".into(), message: "the mail server did not answer".into() });
                }
                Ok(json!(notes.fetch_add(1, Ordering::SeqCst) + 1))
            }
        })
        .build()
}

fn step(label: &str, amount: i64) -> Call {
    (label.to_string(), vec![json!(amount)])
}

/// One run of the held request: under an approver granting `steps`, bound
/// to the record `key` in the store in `dir`, opened afresh as a restarted
/// server opens it. The first run grants nothing and records.
async fn run(
    ir: &corvid_ir::IrFile,
    dir: &std::path::Path,
    runtime: corvid_runtime::Runtime,
    steps: Vec<Call>,
    amount: i64,
) -> (Result<Value, corvid_driver::RunError>, Arc<GrantedApprover>, corvid_runtime::Runtime) {
    let store = Arc::new(HeldRequestStore::open(dir).expect("the store opens"));
    let first = steps.is_empty();
    let granted = Arc::new(GrantedApprover::steps(steps, "next".into()));
    let record = if first { HeldRecord::first_run(store, "k") } else { HeldRecord::approved_run(store, "k", granted.clone()) };
    let runtime = runtime.with_approver(granted.clone()).with_held_record(Arc::new(record));
    let outcome = run_ir_with_runtime(ir, Some("pay"), vec![Value::Int(amount)], &runtime).await;
    (outcome, granted, runtime)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn each_approval_s_run_does_nothing_done_before_its_last_step_again() {
    let ir = corvid_driver::compile_to_ir(PROGRAM).unwrap_or_else(|d| panic!("{d:#?}"));
    let server = provider().await;
    let counters = Counters::default();
    let dir = tempfile::tempdir().unwrap();

    // Asked: the model and the charge, then it waits at `First`.
    let (asked, granted, first_runtime) = run(&ir, dir.path(), runtime(&server, &counters), vec![], 5).await;
    assert!(asked.is_err(), "the request waits at its first approval");
    assert_eq!(granted.next_step(), Some(step("First", 5)));
    assert_eq!((counters.charges.load(Ordering::SeqCst), server.received_requests().await.unwrap().len()), (1, 1));
    assert_eq!(first_runtime.llm_usage_records().len(), 1, "the model's cost is charged when the request is asked");

    // `First` approved: the model and the charge are served; the work
    // between the steps runs, and it waits at `Second`.
    let (first, granted, approved_runtime) = run(&ir, dir.path(), runtime(&server, &counters), vec![step("First", 5)], 5).await;
    assert!(first.is_err(), "the request waits at its second approval");
    assert_eq!(granted.next_step(), Some(step("Second", 5)));
    assert_eq!(counters.charges.load(Ordering::SeqCst), 1, "the charge made when the request was asked is not made again");
    assert_eq!(server.received_requests().await.unwrap().len(), 1, "the provider is not asked again");
    assert!(approved_runtime.llm_usage_records().is_empty(), "the served answer is not charged again");
    assert_eq!(counters.notes.load(Ordering::SeqCst), 1, "the work between the steps runs once, after `First`");

    // `Second` approved: everything before it is served; the rest runs.
    let (second, granted, _) = run(&ir, dir.path(), runtime(&server, &counters), vec![step("First", 5), step("Second", 5)], 5).await;
    assert_eq!(second.expect("the request runs to its end"), Value::String("A payment. 1 1 2".into()), "the recorded results, in their order");
    assert!(granted.used() && granted.work_changed().is_none());
    assert_eq!(counters.charges.load(Ordering::SeqCst), 1);
    assert_eq!(server.received_requests().await.unwrap().len(), 1);
    assert_eq!(counters.notes.load(Ordering::SeqCst), 2, "`between` once and `after` once");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_call_the_record_does_not_hold_is_refused_before_the_last_step_and_not_made() {
    let ir = corvid_driver::compile_to_ir(PROGRAM).unwrap_or_else(|d| panic!("{d:#?}"));
    let server = provider().await;
    let counters = Counters::default();
    let dir = tempfile::tempdir().unwrap();
    let _ = run(&ir, dir.path(), runtime(&server, &counters), vec![], 5).await;

    // The approval's run now calls the model with another amount, as a
    // changed program would: the call is not made, and the run says which.
    let (changed, granted, _) = run(&ir, dir.path(), runtime(&server, &counters), vec![step("First", 6)], 6).await;
    let error = changed.expect_err("the run stops");
    assert!(error.to_string().contains("the prompt `summarize`"), "{error}");
    assert_eq!(granted.work_changed().as_deref(), Some("the prompt `summarize`"), "the approver is told, so the reviewer is");
    assert_eq!(server.received_requests().await.unwrap().len(), 1, "the provider is not asked a second time");
    assert_eq!(counters.charges.load(Ordering::SeqCst), 1, "nothing after the refused call runs");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_run_that_stops_partway_repeats_only_the_call_that_did_not_finish() {
    let ir = corvid_driver::compile_to_ir(PROGRAM).unwrap_or_else(|d| panic!("{d:#?}"));
    let server = provider().await;
    let counters = Counters { after_failures: Arc::new(AtomicUsize::new(1)), ..Counters::default() };
    let dir = tempfile::tempdir().unwrap();
    let both = || vec![step("First", 5), step("Second", 5)];
    let _ = run(&ir, dir.path(), runtime(&server, &counters), vec![], 5).await;
    let _ = run(&ir, dir.path(), runtime(&server, &counters), vec![step("First", 5)], 5).await;

    // The last approval's run fails at `notify("after")`, after the last
    // step: the approval stays pending to be approved again.
    let (failed, _, _) = run(&ir, dir.path(), runtime(&server, &counters), both(), 5).await;
    assert!(failed.is_err());

    // Approved again, by a server that opens the record afresh: only the
    // call that failed runs again.
    let (retried, _, _) = run(&ir, dir.path(), runtime(&server, &counters), both(), 5).await;
    assert_eq!(retried.expect("it runs to its end"), Value::String("A payment. 1 1 2".into()));
    assert_eq!(counters.charges.load(Ordering::SeqCst), 1);
    assert_eq!(server.received_requests().await.unwrap().len(), 1);
    assert_eq!(counters.notes.load(Ordering::SeqCst), 2, "`between` was not sent again; `after` was sent once it could be");
}
