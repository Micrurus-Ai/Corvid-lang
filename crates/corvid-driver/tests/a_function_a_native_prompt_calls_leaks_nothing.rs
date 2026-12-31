//! A function a native prompt lets its model call answers the model with
//! text the compiled adapter makes for each call
//! (`corvid_codegen_cl::lowering::prompt_functions`). The runtime reads
//! that text and lets it go, so a conversation of any length leaves
//! nothing allocated behind it.

use std::path::Path;
use std::process::Command;

use corvid_driver::{build_or_get_cached_native_for_tests, compile_to_ir_with_config_at_path, native_ability};
use serde_json::json;

const SHOP: &str = r#"calc stock_of(sku: String) -> Int:
    return 3

calc named(sku: String) -> String:
    return "mug " + sku

prompt answer(question: String, look_up: (String) -> Int, name_of: (String) -> String) -> String:
    """Answer {question}. Call look_up with a product code, and name_of to name it."""

agent main() -> String:
    return answer("How many blue mugs are there?", stock_of, named)
"#;

/// Allocations and releases the binary's allocator counted, from the
/// lines `CORVID_DEBUG_ALLOC` makes it print on exit.
fn counts(stderr: &str) -> (i64, i64) {
    let read = |prefix: &str| {
        stderr
            .lines()
            .find_map(|line| line.strip_prefix(prefix).and_then(|rest| rest.trim().parse().ok()))
            .unwrap_or_else(|| panic!("expected `{prefix}N` on standard error, got: {stderr}"))
    };
    (read("ALLOCS="), read("RELEASES="))
}

#[test]
fn every_answer_a_function_gives_a_native_prompts_model_is_let_go() {
    let dir = tempfile::tempdir().expect("tempdir");
    let source = dir.path().join("main.cor");
    std::fs::write(&source, SHOP).unwrap();
    let ir = compile_to_ir_with_config_at_path(SHOP, &source, None).expect("program compiles");
    native_ability(&ir).expect("the program compiles to native code");
    corvid_test_paths::linked_test_tools_staticlib();
    let binary = build_or_get_cached_native_for_tests(&source, SHOP, &ir, None).expect("native build").path;

    // Four calls in one turn, two of each function, then the answer.
    let first = json!({"role": "assistant", "tool_calls": [
        {"id": "c1", "type": "function", "function": {"name": "look_up", "arguments": "{\"sku\":\"blue\"}"}},
        {"id": "c2", "type": "function", "function": {"name": "look_up", "arguments": "{\"sku\":\"red\"}"}},
        {"id": "c3", "type": "function", "function": {"name": "name_of", "arguments": "{\"sku\":\"blue\"}"}},
        {"id": "c4", "type": "function", "function": {"name": "name_of", "arguments": "{\"sku\":\"red\"}"}}
    ]});
    let replies = [first, json!("There are 3 blue mugs.")];
    let output = run(&binary, &replies, dir.path());
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stdout}\n{stderr}");
    assert!(stdout.contains("There are 3 blue mugs."), "{stdout}");
    let (allocs, releases) = counts(&stderr);
    assert_eq!(allocs, releases, "every value the run made is let go: {stderr}");
}

fn run(binary: &Path, replies: &[serde_json::Value], dir: &Path) -> std::process::Output {
    Command::new(binary)
        .env("CORVID_DEBUG_ALLOC", "1")
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", json!({"answer": replies}).to_string())
        .env("CORVID_TEST_MOCK_LLM_RESPONSE", "a reply no turn should need")
        .env("CORVID_TEST_MOCK_LLM_REQUESTS", dir.join("requests.jsonl"))
        .env("CORVID_MODEL", "gpt")
        .env_remove("CORVID_TRACE_PATH")
        .env_remove("CORVID_REPLAY_TRACE_PATH")
        .output()
        .expect("run native binary")
}
