//! What a function-calling prompt's journal is named by in a durable job,
//! and how a conversation an earlier release saved is read.
//!
//! Both engines name a prompt's functions by the hash of their source text
//! (`journal_name`). The interpreter also gives the names an earlier
//! release gave, and a conversation saved under them goes on under them.
//! Native code cannot give those, so it refuses a job holding such a turn.

use super::tests::{call, calls, Adding, Scripted};
use super::*;
use crate::approvals::ProgrammaticApprover;
use crate::llm::SamplingParams;
use crate::queue::{DurableQueueRuntime, JobCheckpointKind};
use std::sync::{Arc, Mutex};

fn request() -> LlmRequest {
    LlmRequest {
        output_type: None,
        prompt: "sum".into(),
        model: "scripted".into(),
        rendered: "Add 2 and 3.".into(),
        args: Vec::new(),
        output_schema: None,
        sampling: SamplingParams::default(),
        messages: Vec::new(),
        cache_point: None,
        declared_in: None,
    }
}

/// One attempt at the job: a fresh runtime bound to it, whose model gives
/// `replies` and no more.
async fn attempt(queue: &Arc<DurableQueueRuntime>, job: &str, replies: Vec<Value>, names: JournalNames) -> (Result<LlmResponse, ConversationStop<String>>, Adding, usize) {
    let histories = Arc::new(Mutex::new(Vec::new()));
    let runtime = Runtime::builder()
        .approver(Arc::new(ProgrammaticApprover::always_yes()))
        .llm(Arc::new(Scripted { replies: Mutex::new(replies.into()), histories: histories.clone() }))
        .build()
        .with_durable_job(queue.clone(), job.to_string());
    let mut adding = Adding::new();
    adding.names = names;
    let answer = converse(&runtime, &request(), "scripted", false, (0, 0), &mut adding).await;
    let asked = histories.lock().unwrap().len();
    (answer, adding, asked)
}

fn names(names: &[&str], earlier: Option<&[&str]>) -> JournalNames {
    let owned = |list: &[&str]| list.iter().map(|name| name.to_string()).collect();
    JournalNames { names: owned(names), earlier: earlier.map(owned) }
}

fn job() -> (Arc<DurableQueueRuntime>, String) {
    let queue = Arc::new(DurableQueueRuntime::open_in_memory().unwrap());
    let job = queue.enqueue("main", json!([]), 3, 0.0, None, None).unwrap();
    (queue, job.id)
}

fn two_turns() -> Vec<Value> {
    vec![calls(vec![call("c1", "add", r#"{"a": 2, "b": 3}"#)]), json!("It is 5.")]
}

#[test]
fn a_function_is_named_by_its_source_unless_it_captures_or_has_none() {
    assert_eq!(journal_name(Some("abc"), false), Ok("abc".to_string()));
    assert_eq!(journal_name(Some("abc"), true), Err(CAPTURES_IN_A_DURABLE_JOB.to_string()));
    assert_eq!(journal_name(None, false), Err(NO_SOURCE_IN_A_DURABLE_JOB.to_string()));
}

#[tokio::test]
async fn each_turn_saved_under_the_source_name_is_marked_so() {
    let (queue, job) = job();
    let (answer, _, asked) = attempt(&queue, &job, two_turns(), names(&["hash"], None)).await;
    assert_eq!(answer.unwrap().value, json!("It is 5."));
    assert_eq!(asked, 2);
    let turns: Vec<_> = queue.resume_state(&job).unwrap().checkpoints.into_iter().filter(|c| c.label.starts_with("prompt/")).collect();
    assert_eq!(turns.len(), 2, "{turns:#?}");
    assert!(turns.iter().all(|turn| turn.payload["named"] == json!("source")), "{turns:#?}");

    // Resumed by the same names, the job asks the model nothing.
    let (answer, adding, asked) = attempt(&queue, &job, Vec::new(), names(&["hash"], None)).await;
    assert_eq!(answer.unwrap().value, json!("It is 5."));
    assert_eq!((asked, adding.ran.len()), (0, 0), "the result was served from the journal");
}

#[tokio::test]
async fn a_conversation_saved_under_an_earlier_name_goes_on_under_it() {
    let (queue, job) = job();
    // The earlier release named the function by the debug text of its body;
    // it saved the first turn and the function's result, then stopped.
    let (stopped, _, _) = attempt(&queue, &job, vec![two_turns().remove(0)], names(&["debug text"], None)).await;
    assert!(stopped.is_err(), "the model had no second reply");
    let saved_under_earlier = queue.resume_state(&job).unwrap().checkpoints.len();

    // This release names it by its source, and still gives the old name.
    let (answer, adding, asked) =
        attempt(&queue, &job, vec![json!("It is 5.")], names(&["hash"], Some(&["debug text"]))).await;
    assert_eq!(answer.unwrap().value, json!("It is 5."));
    assert_eq!(adding.ran.len(), 0, "the function's saved result was read, not run again");
    assert_eq!(asked, 1, "only the turn the earlier release never reached is asked");

    // Every turn of that conversation is under the earlier name: none was
    // written under the new one.
    let checkpoints = queue.resume_state(&job).unwrap().checkpoints;
    let labels: std::collections::BTreeSet<_> = checkpoints.iter().filter(|c| c.label.starts_with("prompt/")).map(|c| c.label.clone()).collect();
    assert_eq!(labels.len(), 1, "one conversation, one name: {labels:#?}");
    assert!(checkpoints.len() > saved_under_earlier);
}

#[tokio::test]
async fn native_code_refuses_a_job_an_earlier_release_saved() {
    let (queue, job) = job();
    // A turn as an earlier release wrote it: no mark of the source name.
    queue
        .record_step_checkpoint(&job, JobCheckpointKind::ToolResult, format!("prompt/{}/1", "0".repeat(64)), json!({"response": {}, "usage": {}, "result": {}}), None, queue.resume_state(&job).unwrap().next_sequence)
        .unwrap();
    // Native code gives no earlier names.
    let (answer, adding, asked) = attempt(&queue, &job, two_turns(), names(&["hash"], None)).await;
    match answer {
        Err(ConversationStop::Refused(message)) => assert_eq!(message, SAVED_BY_AN_EARLIER_RELEASE),
        other => panic!("expected the job to be refused, got {other:?}"),
    }
    assert_eq!((asked, adding.ran.len()), (0, 0), "nothing was asked or run");
}

#[tokio::test]
async fn a_batch_turn_is_not_taken_for_an_earlier_releases_turn() {
    let (queue, job) = job();
    queue
        .record_step_checkpoint(&job, JobCheckpointKind::CallResult, format!("prompt/{}/1/turn1", "0".repeat(64)), json!({"result": {}}), None, queue.resume_state(&job).unwrap().next_sequence)
        .unwrap();
    let (answer, _, _) = attempt(&queue, &job, two_turns(), names(&["hash"], None)).await;
    assert_eq!(answer.unwrap().value, json!("It is 5."));
}

/// A turn another model answered, when the call to the first failed, is
/// saved with that model, so a resumed job charges it at that model's price.
#[tokio::test]
async fn a_saved_turn_keeps_the_model_that_answered_it() {
    let (queue, job) = job();
    let runtime = || Runtime::builder().build().with_durable_job(queue.clone(), job.clone());
    let context = runtime().durable_job().cloned().expect("a durable job");
    let mut journal = super::journal::ConversationJournal::open(&context, "turn".into(), None).unwrap();
    let moved = LlmResponse { answered_by: Some("backup".into()), ..LlmResponse::new(json!("It is 5."), Default::default()) };
    journal.commit(&moved, None).unwrap();
    let context = runtime().durable_job().cloned().expect("a durable job");
    let mut resumed = super::journal::ConversationJournal::open(&context, "turn".into(), None).unwrap();
    let saved = resumed.response().unwrap().expect("the saved turn");
    assert_eq!(saved.charged_model("primary"), "backup");
}
