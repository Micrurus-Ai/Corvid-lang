//! A prompt that takes a `JsonValue`, answers one, or answers a record that
//! holds one, runs alike on the interpreter and in a built program: the
//! model is asked the same text, the answer reads the same, and the trace
//! records the same call. A build used to refuse each (readiness 764).
//! (`docs/proposals/a-built-program-builds-json.md`)

use std::path::Path;
use std::process::{Command, Output};

const PROVIDER_KEYS: &[&str] = &["ANTHROPIC_API_KEY", "OPENAI_API_KEY", "OPENAI_COMPAT_API_KEY", "GEMINI_API_KEY", "CORVID_ANSWERS", "CORVID_TEST_MOCK_LLM", "CORVID_MODEL"];

const PROGRAM: &str = r#"import "std:json" use json_parse, json_get_string, json_get_array

type Filed:
    shelf: String
    details: JsonValue

prompt tag(order: JsonValue) -> JsonValue:
    """
    Tag this order: {order}
    """

prompt file(order: JsonValue, note: String) -> Filed:
    """
    File this order ({note}): {order}
    """

agent parsed(text: String) -> JsonValue:
    return match json_parse(text):
        Ok(value) -> value
        Err(why) -> parsed("{}")

agent main() -> String:
    order = parsed("{\"id\": 7, \"items\": [\"tea\", \"cup\"], \"gift\": false}")
    tagged = tag(order)
    tag_text = match json_get_string(tagged, "tag"):
        Ok(t) -> t
        Err(why) -> "err: " + why
    scores = match json_get_array(tagged, "score"):
        Ok(items) -> items.length().to_string()
        Err(why) -> "err: " + why
    filed = file(order, "fragile")
    reader = match json_get_string(filed.details, "reader"):
        Ok(r) -> r
        Err(why) -> "err: " + why
    return tag_text + " " + scores + " " + filed.shelf + " " + reader + " " + (filed.details == parsed("{\"reader\": \"ada\", \"n\": 1}")).to_string()
"#;

const TAG: &str = r#"{"asked":"Tag this order: {\"gift\":false,\"id\":7,\"items\":[\"tea\",\"cup\"]}","answer":{"tag":"kitchen","score":[1,2.5,null]}}"#;
const FILE: &str = r#"{"asked":"File this order (\"fragile\"): {\"gift\":false,\"id\":7,\"items\":[\"tea\",\"cup\"]}","answer":{"shelf":"B4","details":{"n":1,"reader":"ada"}}}"#;

fn run(dir: &Path, target: &str, trace: &Path) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    for key in PROVIDER_KEYS {
        command.env_remove(key);
    }
    command.args(["run", "main.cor", "--target", target]).env("CORVID_TRACE_PATH", trace).current_dir(dir).output().unwrap()
}

/// Each event a trace holds, without what differs between any two runs
/// (times, ids, a seed) or between the two writers.
fn events(trace: &Path) -> Vec<serde_json::Value> {
    let text = std::fs::read_to_string(trace).unwrap_or_else(|err| panic!("{}: {err}", trace.display()));
    text.lines()
        .map(|line| {
            let mut event: serde_json::Value = serde_json::from_str(line).unwrap();
            let object = event.as_object_mut().unwrap();
            for key in ["ts_ms", "run_id", "writer", "source_path", "commit_sha", "value"] {
                object.remove(key);
            }
            event
        })
        .collect()
}

fn interpreter_trace(dir: &Path) -> std::path::PathBuf {
    let traces = dir.join("target").join("trace");
    let mut found: Vec<_> = std::fs::read_dir(&traces).unwrap().map(|entry| entry.unwrap().path()).collect();
    assert_eq!(found.len(), 1, "one interpreter trace in {}", traces.display());
    found.remove(0)
}

#[test]
fn a_prompt_sends_and_reads_untyped_json_alike_on_both_engines() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("corvid.toml"), "name = \"orders\"\nversion = \"0.1.0\"\n\n[models]\nanswers = \"recorded\"\n").unwrap();
    std::fs::write(dir.path().join("main.cor"), PROGRAM).unwrap();
    std::fs::create_dir_all(dir.path().join("answers")).unwrap();
    std::fs::write(dir.path().join("answers").join("tag.jsonl"), format!("{TAG}\n")).unwrap();
    std::fs::write(dir.path().join("answers").join("file.jsonl"), format!("{FILE}\n")).unwrap();
    let native_trace = dir.path().join("native.jsonl");

    let interpreted = run(dir.path(), "interp", &native_trace);
    assert!(interpreted.status.success(), "{}", String::from_utf8_lossy(&interpreted.stderr));
    let answer = String::from_utf8_lossy(&interpreted.stdout).to_string();
    // A recorded answer is found only when the question matches it, so the
    // answer also holds the text each engine asked.
    assert_eq!(answer.trim(), "kitchen 3 B4 ada true");
    let interpreted_events = events(&interpreter_trace(dir.path()));

    let built = run(dir.path(), "native", &native_trace);
    assert!(built.status.success(), "a built program runs it: {}", String::from_utf8_lossy(&built.stderr));
    assert_eq!(String::from_utf8_lossy(&built.stdout), answer, "a built program answers what the interpreter answers");
    let built_events = events(&native_trace);
    assert_eq!(built_events, interpreted_events, "both engines record the same calls");
    assert_eq!(built_events.iter().filter(|event| event["kind"] == "llm_call").count(), 2, "{built_events:?}");
}
