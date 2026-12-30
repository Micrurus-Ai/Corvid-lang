//! A built program builds JSON with std:json's builder (`json_object_new`,
//! `json_object_set_*`, `json_object_finish`) and prints a `JsonValue` or a
//! `JsonBuilder` result, by the interpreter's own code, and gives the same
//! answers and records the same result. A build used to refuse each
//! (readiness 764).
//! (`docs/proposals/a-built-program-builds-json.md`)

use std::path::Path;
use std::process::{Command, Output};

/// A builder changed through a second name, a key set twice, a text with
/// quotes in it, a whole `Float`, `finish` as a snapshot that later changes
/// do not reach, `==` meaning one builder, and builders kept in a list.
const BUILDS: &str = r#"import "std:json" use json_object_new, json_object_set_int, json_object_set_float, json_object_set_string, json_object_set_bool, json_object_finish

type Made:
    first: String
    shared: String
    later: String
    same: Bool
    different: Bool
    empty: String
    listed: String

agent main() -> Made:
    b = json_object_new()
    same = json_object_set_int(b, "id", 42)
    json_object_set_string(b, "name", "Ada \"the\" first")
    json_object_set_bool(same, "admin", true)
    json_object_set_float(b, "score", 2.5)
    json_object_set_float(b, "whole", 3.0)
    first = json_object_finish(b)
    json_object_set_int(b, "id", 7)
    other = json_object_new()
    builders = [json_object_new(), json_object_new()]
    for each in builders:
        json_object_set_int(each, "n", 1)
    listed = json_object_finish(builders[0]) + json_object_finish(builders[1])
    return Made(first, json_object_finish(same), json_object_finish(b), b == same, b == other, json_object_finish(other), listed)
"#;

/// A `JsonValue` printed on its own.
const VALUE: &str = r#"import "std:json" use json_parse

agent main() -> JsonValue:
    return match json_parse("{\"a\": [1, \"x\", null], \"b\": {\"c\": true}}"):
        Ok(v) -> v
        Err(why) -> main()
"#;

/// A `JsonBuilder` printed on its own.
const BUILDER: &str = r#"import "std:json" use json_object_new, json_object_set_int, json_object_set_string

agent main() -> JsonBuilder:
    b = json_object_new()
    json_object_set_int(b, "a", 1)
    json_object_set_string(b, "b", "two")
    return b
"#;

/// A `JsonValue` and a `JsonBuilder` inside a record and a result.
const HELD: &str = r#"import "std:json" use json_parse, json_object_new, json_object_set_int

type Pair:
    value: JsonValue
    builder: JsonBuilder

agent main() -> Result<Pair, String>:
    b = json_object_new()
    json_object_set_int(b, "k", 1)
    return match json_parse("[1, 2.5, \"three\"]"):
        Ok(v) -> Ok(Pair(v, b))
        Err(why) -> Err(why)
"#;

fn run(dir: &Path, target: &str, trace: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_corvid"))
        .args(["run", "main.cor", "--target", target])
        .env("CORVID_TRACE_PATH", trace)
        .current_dir(dir)
        .output()
        .unwrap()
}

/// Each event a trace holds, as its kind and the tool it names, sorted, and
/// the result its `run_completed` records.
fn recorded(trace: &Path) -> (Vec<(String, String)>, serde_json::Value) {
    let text = std::fs::read_to_string(trace).unwrap_or_else(|err| panic!("{}: {err}", trace.display()));
    let mut result = serde_json::Value::Null;
    let mut events: Vec<(String, String)> = text
        .lines()
        .map(|line| {
            let event: serde_json::Value = serde_json::from_str(line).unwrap();
            let field = |name: &str| event.get(name).and_then(|v| v.as_str()).unwrap_or_default().to_string();
            if field("kind") == "run_completed" {
                result = event["result"].clone();
            }
            (field("kind"), field("tool"))
        })
        .collect();
    events.sort();
    (events, result)
}

/// The interpreter's trace, which `corvid run` keeps under `target/trace`.
fn interpreter_trace(dir: &Path) -> std::path::PathBuf {
    let traces = dir.join("target").join("trace");
    let mut found: Vec<_> = std::fs::read_dir(&traces).unwrap().map(|entry| entry.unwrap().path()).collect();
    assert_eq!(found.len(), 1, "one interpreter trace in {}", traces.display());
    found.remove(0)
}

/// Runs `program` on both engines and returns what the interpreter printed
/// and recorded as its result, once both are held equal.
fn alike(program: &str) -> (String, serde_json::Value) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), program).unwrap();
    let native_trace = dir.path().join("native.jsonl");
    let interpreted = run(dir.path(), "interp", &native_trace);
    assert!(interpreted.status.success(), "{}", String::from_utf8_lossy(&interpreted.stderr));
    let answer = String::from_utf8_lossy(&interpreted.stdout).to_string();
    let (interpreted_events, interpreted_result) = recorded(&interpreter_trace(dir.path()));
    let built = run(dir.path(), "native", &native_trace);
    assert!(built.status.success(), "a built program runs it: {}", String::from_utf8_lossy(&built.stderr));
    assert_eq!(String::from_utf8_lossy(&built.stdout), answer, "a built program prints what the interpreter prints");
    let (built_events, built_result) = recorded(&native_trace);
    assert_eq!(built_events, interpreted_events, "both engines record the same events");
    assert_eq!(built_result, interpreted_result, "both engines record the same result");
    // std:json is pure and in memory, so neither engine records a call.
    assert!(!built_events.iter().any(|(_, tool)| tool.starts_with("json_")), "{built_events:?}");
    (answer, interpreted_result)
}

#[test]
fn json_built_with_the_builder_is_alike_on_both_engines() {
    let (answer, _) = alike(BUILDS);
    let printed: serde_json::Value = serde_json::from_str(answer.trim()).unwrap();
    assert_eq!(printed["first"], r#"{"admin":true,"id":42,"name":"Ada \"the\" first","score":2.5,"whole":3.0}"#, "{answer}");
    assert_eq!(printed["shared"], printed["later"], "a change through either name is one builder's: {answer}");
    assert!(printed["later"].as_str().unwrap().contains(r#""id":7"#), "{answer}");
    assert_eq!(printed["same"], true, "{answer}");
    assert_eq!(printed["different"], false, "{answer}");
    assert_eq!(printed["empty"], "{}", "{answer}");
    assert_eq!(printed["listed"], r#"{"n":1}{"n":1}"#, "{answer}");
}

#[test]
fn a_json_value_printed_on_its_own_is_alike_on_both_engines() {
    let (answer, result) = alike(VALUE);
    assert_eq!(answer.trim(), r#"JsonValue({"a":[1,"x",null],"b":{"c":true}})"#);
    assert_eq!(result, serde_json::json!({"a": [1, "x", null], "b": {"c": true}}));
}

#[test]
fn a_json_builder_printed_on_its_own_is_alike_on_both_engines() {
    let (answer, result) = alike(BUILDER);
    assert_eq!(answer.trim(), "JsonBuilder(2 fields)");
    assert_eq!(result, serde_json::json!({"a": 1, "b": "two"}), "a trace records a builder's fields");
}

#[test]
fn json_held_in_a_record_prints_alike_on_both_engines() {
    let (answer, _) = alike(HELD);
    let printed: serde_json::Value = serde_json::from_str(answer.trim()).unwrap();
    assert_eq!(printed["ok"]["value"], serde_json::json!([1, 2.5, "three"]), "{answer}");
    assert_eq!(printed["ok"]["builder"], serde_json::json!({"k": 1}), "{answer}");
}
