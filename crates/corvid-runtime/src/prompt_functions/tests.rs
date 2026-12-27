//! The conversation's rules, held without either engine: a scripted model
//! and a function that adds.

use super::*;
use crate::approvals::ProgrammaticApprover;
use crate::llm::{LlmAdapter, LlmRequestRef, SamplingParams};
use futures::future::BoxFuture;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

/// Answers each turn with the next reply, and keeps what each turn sent.
pub(super) struct Scripted {
    pub(super) replies: Mutex<VecDeque<Value>>,
    pub(super) histories: Arc<Mutex<Vec<Value>>>,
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
            let history = req.tool_turn.map(|turn| json!(turn.history)).unwrap_or(Value::Null);
            self.histories.lock().unwrap().push(history);
            // A model out of replies fails the call, as a lost connection
            // would: a durable job stops there and is resumed.
            let reply = self.replies.lock().unwrap().pop_front().ok_or_else(|| RuntimeError::Other("the scripted model has no reply left".into()))?;
            Ok(LlmResponse::new(reply, Default::default()))
        })
    }
}

/// `add(a: Int, b: Int) -> Int`.
pub(super) struct Adding {
    definitions: Vec<Value>,
    pub(super) ran: Vec<Vec<i64>>,
    charged: usize,
    /// What names `add` in a durable job's journal.
    pub(super) names: JournalNames,
}

impl Default for Adding {
    fn default() -> Self {
        Self {
            definitions: Vec::new(),
            ran: Vec::new(),
            charged: 0,
            names: JournalNames { names: vec!["add".into()], earlier: None },
        }
    }
}

impl Adding {
    pub(super) fn new() -> Self {
        Self {
            definitions: vec![json!({"type": "function", "function": {"name": "add", "parameters": {
                "type": "object",
                "properties": {"a": {"type": "integer"}, "b": {"type": "integer"}},
                "required": ["a", "b"], "additionalProperties": false}}})],
            ..Self::default()
        }
    }
}

impl PromptFunctions for Adding {
    type Argument = i64;
    type Error = String;
    fn definitions(&self) -> &[Value] {
        &self.definitions
    }
    fn journal_names(&self) -> Result<JournalNames, String> {
        Ok(self.names.clone())
    }
    fn read_argument(&self, _function: &str, _index: usize, raw: &Value) -> Result<i64, String> {
        raw.as_i64().ok_or_else(|| format!("expected an integer, got {raw}"))
    }
    fn charge_turn(&mut self, _response: &LlmResponse) -> Result<(), String> {
        self.charged += 1;
        Ok(())
    }
}

impl RunsAwaiting for Adding {
    async fn run(&mut self, _function: &str, arguments: Vec<i64>) -> Result<String, ConversationStop<String>> {
        self.ran.push(arguments.clone());
        Ok(arguments.iter().sum::<i64>().to_string())
    }
}

pub(super) fn call(id: &str, name: &str, arguments: &str) -> Value {
    json!({"id": id, "type": "function", "function": {"name": name, "arguments": arguments}})
}

pub(super) fn calls(list: Vec<Value>) -> Value {
    json!({"role": "assistant", "tool_calls": list})
}

async fn converse_with(replies: Vec<Value>) -> (Result<LlmResponse, ConversationStop<String>>, Adding, Vec<Value>) {
    let histories = Arc::new(Mutex::new(Vec::new()));
    let runtime = Runtime::builder()
        .approver(Arc::new(ProgrammaticApprover::always_yes()))
        .llm(Arc::new(Scripted { replies: Mutex::new(replies.into()), histories: histories.clone() }))
        .build();
    let request = LlmRequest {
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
    };
    let mut adding = Adding::new();
    let answer = converse(&runtime, &request, "scripted", false, (0, 0), &mut adding).await;
    let sent = histories.lock().unwrap().clone();
    (answer, adding, sent)
}

fn refusal(answer: Result<LlmResponse, ConversationStop<String>>) -> String {
    match answer {
        Err(ConversationStop::Refused(message)) => message,
        other => panic!("expected a refusal, got {other:?}"),
    }
}

#[tokio::test]
async fn a_called_function_s_result_goes_back_and_the_model_answers() {
    let (answer, adding, sent) = converse_with(vec![
        calls(vec![call("c1", "add", r#"{"a": 2, "b": 3}"#)]),
        json!("It is 5."),
    ])
    .await;
    assert_eq!(answer.unwrap().value, json!("It is 5."));
    assert_eq!(adding.ran, vec![vec![2, 3]]);
    assert_eq!(adding.charged, 1, "only the turn that asked for calls is charged here");
    assert_eq!(sent[1][1], json!({"role": "tool", "tool_call_id": "c1", "content": "5"}));
}

#[tokio::test]
async fn a_bad_call_in_a_turn_runs_none_of_that_turn() {
    let (answer, adding, _) = converse_with(vec![calls(vec![
        call("c1", "add", r#"{"a": 1, "b": 1}"#),
        call("c2", "add", r#"{"a": 1}"#),
    ])])
    .await;
    assert_eq!(refusal(answer), "wrong argument count for add");
    assert!(adding.ran.is_empty());
}

#[tokio::test]
async fn each_rule_of_the_conversation_is_refused_in_its_words() {
    let cases = [
        (calls(vec![call("c1", "subtract", "{}")]), "unknown prompt function subtract"),
        (calls(vec![call("c1", "add", r#"{"a": 1, "c": 2}"#)]), "missing argument add.b"),
        (calls(vec![call("c1", "add", r#"{"a": "one", "b": 2}"#)]), "invalid argument add.a: expected an integer, got \"one\""),
        (calls(vec![call("c1", "add", "{}"), call("c1", "add", "{}")]), "wrong argument count for add"),
        (calls(vec![call("", "add", "{}")]), "missing function call id"),
        (json!({"role": "assistant", "tool_calls": []}), "expected a text answer or function calls"),
        (calls((0..9).map(|n| call(&format!("c{n}"), "add", r#"{"a": 1, "b": 1}"#)).collect()), "function-call limit of 8 exceeded"),
    ];
    for (reply, words) in cases {
        let (answer, _, _) = converse_with(vec![reply]).await;
        assert_eq!(refusal(answer), words);
    }
    let (answer, _, _) = converse_with(vec![
        calls(vec![call("c1", "add", r#"{"a": 1, "b": 1}"#)]),
        calls(vec![call("c1", "add", r#"{"a": 1, "b": 1}"#)]),
    ])
    .await;
    assert_eq!(refusal(answer), "invalid or repeated function call c1");
}

impl RunsBlocking for Adding {
    fn run(&mut self, _function: &str, arguments: Vec<i64>) -> Result<String, ConversationStop<String>> {
        self.ran.push(arguments.clone());
        Ok(arguments.iter().sum::<i64>().to_string())
    }
}

#[test]
fn the_blocking_driver_runs_each_function_between_turns() {
    let tokio = tokio::runtime::Runtime::new().unwrap();
    let histories = Arc::new(Mutex::new(Vec::new()));
    let runtime = Runtime::builder()
        .approver(Arc::new(ProgrammaticApprover::always_yes()))
        .llm(Arc::new(Scripted {
            replies: Mutex::new(
                vec![calls(vec![call("c1", "add", r#"{"a": 2, "b": 3}"#), call("c2", "add", r#"{"a": 4, "b": 4}"#)]), json!("5 and 8.")]
                    .into(),
            ),
            histories: histories.clone(),
        }))
        .build();
    let request = LlmRequest {
        output_type: None,
        prompt: "sum".into(),
        model: "scripted".into(),
        rendered: "Add.".into(),
        args: Vec::new(),
        output_schema: None,
        sampling: SamplingParams::default(),
        messages: Vec::new(),
        cache_point: None,
        declared_in: None,
    };
    let mut adding = Adding::new();
    // Each turn is waited for on its own; no function runs inside it.
    let answer = converse_blocking(&runtime, &request, "scripted", false, (0, 0), &mut adding, |conversation| {
        tokio.block_on(conversation.ask())
    })
    .unwrap();
    assert_eq!(answer.value, json!("5 and 8."));
    assert_eq!(adding.ran, vec![vec![2, 3], vec![4, 4]]);
    let sent = histories.lock().unwrap();
    assert_eq!(sent[1][1]["content"], json!("5"));
    assert_eq!(sent[1][2]["content"], json!("8"));
}
