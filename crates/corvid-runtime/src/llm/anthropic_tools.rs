//! Function calling on Anthropic's Messages API (AI breadth: native
//! Anthropic tool use, filed by batch requests BR-6).
//!
//! The interpreter speaks one tool-turn shape, the chat-completions one: a
//! turn's function definitions are `{"type": "function", "function":
//! {"name", "parameters"}}`, an answer that asks for calls is an assistant
//! message with `tool_calls`, and each function's result is a `tool`
//! message. This module translates that shape to Anthropic's and back, so
//! a prompt that calls functions runs the same on either provider, live or
//! through Message Batches:
//!
//! - a definition becomes a tool, `{"name", "description", "input_schema"}`;
//! - an assistant turn with calls becomes `text` and `tool_use` blocks;
//! - consecutive results become one user message of `tool_result` blocks,
//!   since Anthropic's roles alternate;
//! - a `with repair N` retry's user message, saying what refused the answer
//!   before it, becomes a user message of one `text` block;
//! - an answer's `tool_use` blocks become `tool_calls`, each call's input
//!   written as the JSON text the chat-completions shape carries.

use crate::errors::RuntimeError;
use crate::llm::ToolTurn;
use serde_json::{json, Value};

/// The turn's function definitions as Anthropic tools.
pub(super) fn tools(turn: &ToolTurn) -> Value {
    Value::Array(
        turn.definitions
            .iter()
            .map(|definition| {
                let function = &definition["function"];
                let mut tool = json!({ "name": function["name"], "input_schema": function["parameters"] });
                if let Some(description) = function["description"].as_str() {
                    tool["description"] = json!(description);
                }
                tool
            })
            .collect(),
    )
}

/// The turn's history as Anthropic messages, to follow the prompt's own.
pub(super) fn history(turn: &ToolTurn) -> Result<Vec<Value>, RuntimeError> {
    let mut messages: Vec<Value> = Vec::new();
    for entry in &turn.history {
        match entry["role"].as_str() {
            Some("assistant") => {
                let mut blocks = Vec::new();
                if let Some(text) = entry["content"].as_str().filter(|text| !text.is_empty()) {
                    blocks.push(json!({ "type": "text", "text": text }));
                }
                for call in entry["tool_calls"].as_array().into_iter().flatten() {
                    let arguments = call["function"]["arguments"].as_str().unwrap_or("{}");
                    let input: Value = serde_json::from_str(arguments).map_err(|e| failed(format!("a function call's arguments are not JSON: {e}")))?;
                    blocks.push(json!({ "type": "tool_use", "id": call["id"], "name": call["function"]["name"], "input": input }));
                }
                messages.push(json!({ "role": "assistant", "content": blocks }));
            }
            Some("tool") => {
                let result = json!({ "type": "tool_result", "tool_use_id": entry["tool_call_id"], "content": entry["content"] });
                // Results of one turn's calls go back as one user message.
                match messages.last_mut() {
                    Some(last) if last["role"] == "user" && last["content"].is_array() => {
                        last["content"].as_array_mut().expect("checked above").push(result);
                    }
                    _ => messages.push(json!({ "role": "user", "content": [result] })),
                }
            }
            // A `with repair N` retry's turn: what refused the answer before
            // it (`prompt_functions::converse_again`).
            Some("user") => {
                let text = entry["content"].as_str().ok_or_else(|| failed("a function-calling turn's user message holds no text".into()))?;
                messages.push(json!({ "role": "user", "content": [{ "type": "text", "text": text }] }));
            }
            other => return Err(failed(format!("a function-calling turn's history holds a `{}` message", other.unwrap_or("unnamed")))),
        }
    }
    Ok(messages)
}

/// The calls an answer asks for, in the chat-completions shape, or `None`
/// when it answers with text.
pub(super) fn tool_call_message(parsed: &Value) -> Option<Value> {
    let content = parsed["content"].as_array()?;
    let calls: Vec<Value> = content
        .iter()
        .filter(|block| block["type"] == "tool_use")
        .map(|block| {
            json!({
                "id": block["id"],
                "type": "function",
                "function": { "name": block["name"], "arguments": block["input"].to_string() },
            })
        })
        .collect();
    if calls.is_empty() {
        return None;
    }
    let text: String = content.iter().filter(|block| block["type"] == "text").filter_map(|block| block["text"].as_str()).collect();
    Some(json!({ "role": "assistant", "content": if text.is_empty() { Value::Null } else { json!(text) }, "tool_calls": calls }))
}

fn failed(message: String) -> RuntimeError {
    RuntimeError::AdapterFailed { adapter: "anthropic".into(), message }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn turn() -> ToolTurn {
        ToolTurn {
            definitions: vec![json!({"type": "function", "function": {"name": "lookup", "parameters": {"type": "object", "properties": {"order": {"type": "string"}}, "required": ["order"]}}})],
            history: vec![
                json!({"role": "assistant", "content": "Checking.", "tool_calls": [
                    {"id": "toolu_1", "type": "function", "function": {"name": "lookup", "arguments": "{\"order\":\"7\"}"}},
                    {"id": "toolu_2", "type": "function", "function": {"name": "lookup", "arguments": "{\"order\":\"8\"}"}}
                ]}),
                json!({"role": "tool", "tool_call_id": "toolu_1", "content": "shipped"}),
                json!({"role": "tool", "tool_call_id": "toolu_2", "content": "late"}),
            ],
            final_answer_only: false,
        }
    }

    #[test]
    fn definitions_and_history_become_anthropic_tools_and_blocks() {
        assert_eq!(tools(&turn()), json!([{"name": "lookup", "input_schema": {"type": "object", "properties": {"order": {"type": "string"}}, "required": ["order"]}}]));
        assert_eq!(
            history(&turn()).unwrap(),
            vec![
                json!({"role": "assistant", "content": [
                    {"type": "text", "text": "Checking."},
                    {"type": "tool_use", "id": "toolu_1", "name": "lookup", "input": {"order": "7"}},
                    {"type": "tool_use", "id": "toolu_2", "name": "lookup", "input": {"order": "8"}}
                ]}),
                json!({"role": "user", "content": [
                    {"type": "tool_result", "tool_use_id": "toolu_1", "content": "shipped"},
                    {"type": "tool_result", "tool_use_id": "toolu_2", "content": "late"}
                ]}),
            ],
            "one turn's results go back as one user message"
        );
    }

    #[test]
    fn a_tool_use_answer_reads_as_the_shared_tool_call_shape() {
        let answer = json!({"content": [
            {"type": "text", "text": "Let me look."},
            {"type": "tool_use", "id": "toolu_9", "name": "lookup", "input": {"order": "7"}}
        ], "stop_reason": "tool_use"});
        let message = tool_call_message(&answer).expect("calls");
        assert_eq!(message["tool_calls"][0]["function"]["name"], "lookup");
        assert_eq!(message["tool_calls"][0]["id"], "toolu_9");
        let arguments: Value = serde_json::from_str(message["tool_calls"][0]["function"]["arguments"].as_str().unwrap()).unwrap();
        assert_eq!(arguments, json!({"order": "7"}));
        assert_eq!(message["content"], "Let me look.");
        assert!(tool_call_message(&json!({"content": [{"type": "text", "text": "Done."}]})).is_none(), "a text answer has no calls");
    }

    /// A retry's turns, the refused answer and what refused it, follow the
    /// results as an assistant message and a user message, so the roles
    /// still alternate.
    #[test]
    fn a_retrys_turns_follow_the_results_in_alternating_roles() {
        let mut turn = turn();
        turn.history.push(json!({"role": "assistant", "content": "draft"}));
        turn.history.push(json!({"role": "user", "content": "A judge refused it: too vague\nRespond again, with an answer the judge will accept."}));
        let messages = history(&turn).unwrap();
        assert_eq!(messages.iter().map(|m| m["role"].as_str().unwrap()).collect::<Vec<_>>(), ["assistant", "user", "assistant", "user"]);
        assert_eq!(messages[2], json!({"role": "assistant", "content": [{"type": "text", "text": "draft"}]}));
        assert_eq!(messages[3]["content"][0]["text"], "A judge refused it: too vague\nRespond again, with an answer the judge will accept.");
    }

    /// The round trip the interpreter makes: Anthropic's answer, read as
    /// the shared shape, is history Anthropic reads back as it was.
    #[test]
    fn an_answer_read_back_into_history_is_what_anthropic_sent() {
        let answer = json!({"content": [{"type": "tool_use", "id": "toolu_3", "name": "lookup", "input": {"order": "9"}}]});
        let message = tool_call_message(&answer).unwrap();
        let turn = ToolTurn { definitions: Vec::new(), history: vec![message], final_answer_only: false };
        assert_eq!(history(&turn).unwrap()[0]["content"], answer["content"]);
    }
}
