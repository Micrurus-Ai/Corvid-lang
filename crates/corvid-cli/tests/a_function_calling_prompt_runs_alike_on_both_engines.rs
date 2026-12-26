//! A prompt whose model may call the program's functions runs the same
//! conversation on the interpreter and as a built binary: the same
//! definitions, the same calls and results sent back, the same answer, and
//! the same refusal when the model breaks one of the conversation's rules.

use std::path::Path;
use std::process::{Command, Output, Stdio};

const SHOP: &str = r#"type Stock:
    sku: String
    on_hand: Int

calc stock_of(sku: String) -> Stock:
    return Stock(sku, 3)

prompt answer_shopper(question: String, look_up: (String) -> Stock, add: (Int, Int) -> Int) -> String:
    """Answer {question}. Call look_up with a product code, and add to total two counts."""

agent main() -> String:
    return answer_shopper("How many blue and red mugs are there?", stock_of, (a, b) -> a + b)
"#;

/// The same prompt, given functions first held in locals, a named one and
/// a lambda: each is named by the function value, as the interpreter names
/// it, not by anything written in the call.
const HELD: &str = r#"type Stock:
    sku: String
    on_hand: Int

calc stock_of(sku: String) -> Stock:
    return Stock(sku, 3)

prompt answer_shopper(question: String, look_up: (String) -> Stock, add: (Int, Int) -> Int) -> String:
    """Answer {question}. Call look_up with a product code, and add to total two counts."""

agent main() -> String:
    find = stock_of
    sum: (Int, Int) -> Int = (x, y) -> x + y
    return answer_shopper("How many blue and red mugs are there?", find, sum)
"#;

fn call(id: &str, name: &str, arguments: &str) -> serde_json::Value {
    serde_json::json!({"id": id, "type": "function", "function": {"name": name, "arguments": arguments}})
}

fn calls(list: Vec<serde_json::Value>) -> serde_json::Value {
    serde_json::json!({"role": "assistant", "tool_calls": list})
}

/// Runs the program on `target` with the model answering `replies` in turn,
/// and returns what it said and its trace's model calls and results.
fn run(dir: &Path, target: &str, replies: &[serde_json::Value]) -> (Output, Vec<serde_json::Value>) {
    run_with(dir, target, serde_json::json!({"answer_shopper": replies}))
}

/// [`run`], with the replies of every prompt the program asks, by name.
fn run_with(dir: &Path, target: &str, replies: serde_json::Value) -> (Output, Vec<serde_json::Value>) {
    let traces = dir.join("target").join("trace");
    let _ = std::fs::remove_dir_all(&traces);
    let output = Command::new(env!("CARGO_BIN_EXE_corvid"))
        .args(["run", "--target", target, "shop.cor"])
        .current_dir(dir)
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_MODEL", "mock-1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", replies.to_string())
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let mut events = Vec::new();
    for entry in std::fs::read_dir(&traces).into_iter().flatten().flatten() {
        for line in std::fs::read_to_string(entry.path()).unwrap().lines() {
            let mut event: serde_json::Value = serde_json::from_str(line).unwrap();
            if matches!(event["kind"].as_str(), Some("llm_call" | "llm_result")) {
                // Which run, and when, differ between any two runs; what the
                // model was asked and answered must not.
                if let Some(fields) = event.as_object_mut() {
                    fields.remove("run_id");
                    fields.remove("ts_ms");
                }
                events.push(event);
            }
        }
    }
    (output, events)
}

fn said(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

fn shop() -> tempfile::TempDir {
    shop_from(SHOP)
}

fn shop_from(source: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("shop.cor"), source).unwrap();
    dir
}

#[test]
fn a_function_calling_prompt_runs_alike_on_both_engines() {
    let dir = shop();
    let replies = [
        calls(vec![call("c1", "look_up", r#"{"sku": "MUG-BLUE"}"#), call("c2", "look_up", r#"{"sku": "MUG-RED"}"#)]),
        calls(vec![call("c3", "add", r#"{"a": 3, "b": 3}"#)]),
        serde_json::json!("There are 6 mugs."),
    ];
    let (interpreted, interpreted_calls) = run(dir.path(), "interp", &replies);
    let (built, built_calls) = run(dir.path(), "native", &replies);
    assert!(interpreted.status.success(), "{}", said(&interpreted));
    assert!(built.status.success(), "{}", said(&built));
    assert_eq!(String::from_utf8_lossy(&interpreted.stdout), String::from_utf8_lossy(&built.stdout));
    assert!(String::from_utf8_lossy(&built.stdout).contains("There are 6 mugs."));
    assert_eq!(interpreted_calls, built_calls, "the conversation differs between the engines");

    // The functions ran, and what each answered went back to the model.
    let last = built_calls.iter().rev().find(|e| e["kind"] == "llm_call").unwrap();
    let history = last["args"].as_array().unwrap().last().unwrap()["history"].clone();
    let results: Vec<_> = history.as_array().unwrap().iter().filter(|m| m["role"] == "tool").map(|m| m["content"].clone()).collect();
    assert_eq!(
        results,
        vec![
            serde_json::json!(r#"{"on_hand":3,"sku":"MUG-BLUE"}"#),
            serde_json::json!(r#"{"on_hand":3,"sku":"MUG-RED"}"#),
            serde_json::json!("6"),
        ]
    );
    // Each function is described by its own parameters' names.
    let tools = last["args"].as_array().unwrap().last().unwrap()["tools"].clone();
    assert_eq!(tools[0]["function"]["parameters"]["required"], serde_json::json!(["sku"]));
    assert_eq!(tools[1]["function"]["parameters"]["required"], serde_json::json!(["a", "b"]));
}

#[test]
fn a_function_held_in_a_local_runs_alike_on_both_engines() {
    let dir = shop_from(HELD);
    let replies = [
        calls(vec![call("c1", "look_up", r#"{"sku": "MUG-BLUE"}"#)]),
        calls(vec![call("c2", "add", r#"{"x": 3, "y": 3}"#)]),
        serde_json::json!("There are 6 mugs."),
    ];
    let (interpreted, interpreted_calls) = run(dir.path(), "interp", &replies);
    let (built, built_calls) = run(dir.path(), "native", &replies);
    assert!(interpreted.status.success(), "{}", said(&interpreted));
    assert!(built.status.success(), "{}", said(&built));
    assert_eq!(String::from_utf8_lossy(&interpreted.stdout), String::from_utf8_lossy(&built.stdout));
    assert_eq!(interpreted_calls, built_calls, "the conversation differs between the engines");
    // Named by the values: the declaration's `sku`, the lambda's `x` and `y`.
    let last = built_calls.iter().rev().find(|e| e["kind"] == "llm_call").unwrap();
    let tools = last["args"].as_array().unwrap().last().unwrap()["tools"].clone();
    assert_eq!(tools[0]["function"]["parameters"]["required"], serde_json::json!(["sku"]));
    assert_eq!(tools[1]["function"]["parameters"]["required"], serde_json::json!(["x", "y"]));
    let history = last["args"].as_array().unwrap().last().unwrap()["history"].clone();
    let results: Vec<_> = history.as_array().unwrap().iter().filter(|m| m["role"] == "tool").map(|m| m["content"].clone()).collect();
    assert_eq!(results, vec![serde_json::json!(r#"{"on_hand":3,"sku":"MUG-BLUE"}"#), serde_json::json!("6")]);
}

#[test]
fn a_broken_rule_of_the_conversation_is_refused_alike_on_both_engines() {
    let dir = shop();
    let nine: Vec<_> = (0..9).map(|n| call(&format!("c{n}"), "add", r#"{"a": 1, "b": 1}"#)).collect();
    let cases = [
        (vec![calls(vec![call("c1", "subtract", "{}")])], "unknown prompt function subtract"),
        (vec![calls(vec![call("c1", "add", r#"{"a": "one", "b": 2}"#)])], "invalid argument add.a"),
        (
            vec![calls(vec![call("c1", "add", r#"{"a": 1, "b": 1}"#)]), calls(vec![call("c1", "add", r#"{"a": 1, "b": 1}"#)])],
            "invalid or repeated function call c1",
        ),
        (vec![calls(nine)], "function-call limit of 8 exceeded"),
    ];
    for (replies, words) in cases {
        let (interpreted, _) = run(dir.path(), "interp", &replies);
        let (built, _) = run(dir.path(), "native", &replies);
        assert!(!interpreted.status.success() && !built.status.success(), "{words}: both must fail");
        assert_eq!(interpreted.status.code(), built.status.code(), "{words}");
        assert!(said(&interpreted).contains(words), "{words}: {}", said(&interpreted));
        assert!(said(&built).contains(words), "{words}: {}", said(&built));
    }
}

/// A prompt that takes functions and may repair its answer.
const COUNTED: &str = r#"type Stock:
    sku: String
    on_hand: Int

calc stock_of(sku: String) -> Stock:
    return Stock(sku, 3)

prompt answer_shopper(question: String, look_up: (String) -> Stock) -> String:
    with repair 1
    with judged "says how many there are" min 0.5
    """Answer {question}. Call look_up with a product code."""

agent main() -> String:
    return answer_shopper("How many blue mugs are there?", stock_of)
"#;

/// A repair retry is the conversation's next turns on both engines: the
/// refused answer and why it was refused go on after the function's result,
/// the functions are offered again, and the retry is answered from what
/// the first answer looked up.
#[test]
fn a_repair_retry_continues_the_conversation_on_both_engines() {
    let dir = shop_from(COUNTED);
    // The judge refuses the first answer and accepts the retry's.
    let replies = serde_json::json!({
        "answer_shopper": [
            calls(vec![call("c1", "look_up", r#"{"sku": "MUG-BLUE"}"#)]),
            "Some.",
            "There are 3 blue mugs.",
        ],
        "__corvid_eval_judge": [{"score": 0.1}, {"score": 0.9}],
    });
    let (interpreted, interpreted_calls) = run_with(dir.path(), "interp", replies.clone());
    let (built, built_calls) = run_with(dir.path(), "native", replies);
    assert!(interpreted.status.success(), "{}", said(&interpreted));
    assert!(built.status.success(), "{}", said(&built));
    assert_eq!(String::from_utf8_lossy(&interpreted.stdout), String::from_utf8_lossy(&built.stdout));
    assert!(String::from_utf8_lossy(&built.stdout).contains("There are 3 blue mugs."), "{}", said(&built));
    assert_eq!(interpreted_calls, built_calls, "the conversation differs between the engines");

    // The retry carries the lookup's result, the refused answer and why,
    // and still offers the function.
    let retry = built_calls.iter().filter(|e| e["kind"] == "llm_call" && e["prompt"] == "answer_shopper").last().unwrap();
    let turn = retry["args"].as_array().unwrap().last().unwrap().clone();
    let history = turn["history"].as_array().unwrap();
    let roles: Vec<_> = history.iter().map(|m| m["role"].as_str().unwrap_or_default()).collect();
    assert_eq!(roles, ["assistant", "tool", "assistant", "user"], "{history:?}");
    assert_eq!(history[1]["content"], serde_json::json!(r#"{"on_hand":3,"sku":"MUG-BLUE"}"#));
    assert!(history[3]["content"].as_str().unwrap().starts_with("A judge refused it:"), "{history:?}");
    assert_eq!(turn["tools"][0]["function"]["name"], "look_up");
}
