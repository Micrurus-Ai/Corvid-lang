//! A `with repair N` retry of a function-calling prompt is one more turn of
//! its conversation (readiness item 433): the model sees the results it was
//! given, keeps its functions, and spends the same allowance of calls.

use super::tests::{call, calls, Adding};
use super::*;
use crate::approvals::ProgrammaticApprover;
use crate::llm::{LlmAdapter, LlmRequestRef, SamplingParams};
use futures::future::BoxFuture;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

/// What one turn sent: its history and whether it could only answer.
type Sent = Arc<Mutex<Vec<(Value, bool)>>>;

/// Answers each turn with the next reply, and keeps what each turn sent.
struct Scripted {
    replies: Mutex<VecDeque<Value>>,
    sent: Sent,
}

impl LlmAdapter for Scripted {
    fn supports_tool_turns(&self) -> bool {
        true
    }
    fn name(&self) -> &str {
        "scripted"
    }
    fn handles(&self, model: &str) -> bool {
        model == "scripted"
    }
    fn call<'a>(&'a self, req: &'a LlmRequestRef<'a>) -> BoxFuture<'a, Result<LlmResponse, RuntimeError>> {
        Box::pin(async move {
            let turn = req.tool_turn.expect("every turn of the conversation carries its functions");
            assert_eq!(turn.definitions.len(), 1, "the functions are offered on every turn");
            assert_eq!(req.rendered, "Add 2 and 3.", "every turn carries the prompt's own text");
            self.sent.lock().unwrap().push((json!(turn.history), turn.final_answer_only));
            let reply = self.replies.lock().unwrap().pop_front().ok_or_else(|| RuntimeError::Other("the scripted model has no reply left".into()))?;
            Ok(LlmResponse::new(reply, Default::default()))
        })
    }
}

fn scripted_runtime(replies: Vec<Value>, sent: &Sent) -> Runtime {
    Runtime::builder()
        .approver(Arc::new(ProgrammaticApprover::always_yes()))
        .llm(Arc::new(Scripted { replies: Mutex::new(replies.into()), sent: sent.clone() }))
        .build()
}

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

const WHY: &str = "score 0.10 is below min 0.5";

#[tokio::test]
async fn a_retry_is_the_next_turn_and_sees_the_results_it_was_given() {
    let sent = Sent::default();
    let runtime = scripted_runtime(vec![calls(vec![call("c1", "add", r#"{"a": 2, "b": 3}"#)]), json!("draft"), json!("It is 5.")], &sent);
    let request = request();
    let mut adding = Adding::new();
    let (first, mut conversation) = converse_and_keep(&runtime, &request, "scripted", false, (0, 0), &mut adding).await.unwrap();
    assert_eq!(first.value, json!("draft"));
    let again = converse_again(&mut conversation, &first.value, RefusedBy::Judge, WHY, &mut adding).await.unwrap();
    assert_eq!(again.value, json!("It is 5."));
    assert_eq!(adding.ran, vec![vec![2, 3]], "nothing runs twice");

    let sent = sent.lock().unwrap();
    assert_eq!(sent.len(), 3);
    let (retry, final_only) = &sent[2];
    assert!(!final_only);
    assert_eq!(retry[1], json!({"role": "tool", "tool_call_id": "c1", "content": "5"}), "the retry sees the function's result");
    assert_eq!(retry[2], json!({"role": "assistant", "content": "draft"}));
    assert_eq!(retry[3], json!({"role": "user", "content": crate::prompt_repair_feedback(RefusedBy::Judge, WHY)}));
    assert_eq!(retry.as_array().unwrap().len(), 4);
}

#[tokio::test]
async fn a_retry_may_call_functions_and_they_count_toward_the_same_limit() {
    let sent = Sent::default();
    let seven = (0..7).map(|n| call(&format!("c{n}"), "add", r#"{"a": 1, "b": 1}"#)).collect();
    let runtime = scripted_runtime(
        vec![
            calls(seven),
            json!("draft"),
            calls(vec![call("c7", "add", r#"{"a": 2, "b": 3}"#)]),
            json!("It is 5."),
        ],
        &sent,
    );
    let request = request();
    let mut adding = Adding::new();
    let (first, mut conversation) = converse_and_keep(&runtime, &request, "scripted", false, (0, 0), &mut adding).await.unwrap();
    let again = converse_again(&mut conversation, &first.value, RefusedBy::Type, WHY, &mut adding).await.unwrap();
    assert_eq!(again.value, json!("It is 5."));
    assert_eq!(adding.ran.len(), 8);
    let sent = sent.lock().unwrap();
    assert!(!sent[2].1, "one call was left when the retry began");
    assert!(sent[3].1, "the eighth call, made in the retry, spends the limit: the next turn may only answer");
}

#[tokio::test]
async fn a_retry_that_begins_with_the_limit_spent_may_only_answer() {
    let eight = || (0..8).map(|n| call(&format!("c{n}"), "add", r#"{"a": 1, "b": 1}"#)).collect::<Vec<_>>();
    let sent = Sent::default();
    let runtime = scripted_runtime(vec![calls(eight()), json!("draft"), json!("It is 5.")], &sent);
    let request = request();
    let mut adding = Adding::new();
    let (first, mut conversation) = converse_and_keep(&runtime, &request, "scripted", false, (0, 0), &mut adding).await.unwrap();
    let again = converse_again(&mut conversation, &first.value, RefusedBy::Type, WHY, &mut adding).await.unwrap();
    assert_eq!(again.value, json!("It is 5."));
    assert!(sent.lock().unwrap()[2].1, "the retry's turn is told it may only answer");

    // A model that asks for a call anyway is refused, as on any turn.
    let sent = Sent::default();
    let runtime = scripted_runtime(vec![calls(eight()), json!("draft"), calls(vec![call("c8", "add", r#"{"a": 1, "b": 1}"#)])], &sent);
    let mut adding = Adding::new();
    let (first, mut conversation) = converse_and_keep(&runtime, &request, "scripted", false, (0, 0), &mut adding).await.unwrap();
    match converse_again(&mut conversation, &first.value, RefusedBy::Type, WHY, &mut adding).await {
        Err(ConversationStop::Refused(words)) => assert_eq!(words, "function-call limit of 8 exceeded"),
        other => panic!("expected the limit's refusal, got {other:?}"),
    }
    assert_eq!(adding.ran.len(), 8);
}

#[test]
fn the_blocking_driver_retries_in_the_same_conversation() {
    let tokio = tokio::runtime::Runtime::new().unwrap();
    let sent = Sent::default();
    let runtime = scripted_runtime(vec![calls(vec![call("c1", "add", r#"{"a": 2, "b": 3}"#)]), json!("draft"), json!("It is 5.")], &sent);
    let request = request();
    let mut adding = Adding::new();
    let ask = |conversation: &Conversation<'_>| tokio.block_on(conversation.ask());
    let (first, mut conversation) = converse_blocking_and_keep(&runtime, &request, "scripted", false, (0, 0), &mut adding, ask).unwrap();
    let again = converse_blocking_again(&mut conversation, &first.value, RefusedBy::Judge, WHY, &mut adding, ask).unwrap();
    assert_eq!(again.value, json!("It is 5."));
    assert_eq!(adding.ran, vec![vec![2, 3]]);
    let sent = sent.lock().unwrap();
    assert_eq!(sent[2].0[1]["content"], json!("5"));
    assert_eq!(sent[2].0[3]["role"], json!("user"));
}
