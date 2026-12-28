//! A list's slot chosen by a grounded index holds what the list holds.
//! Only the choice of slot came from a source; the slot of a `List<Int>`
//! is an `Int`, so a plain `Int` is stored there, as at any other index.
//! Reading the slot back through the same index stays grounded.
use corvid_driver::{compile_to_ir, run_ir_with_runtime, Runtime, Value};
use corvid_runtime::MockAdapter;
use serde_json::json;
use std::process::Command;
use std::sync::Arc;

const PROGRAM: &str = r#"
effect retrieval:
    data: grounded

prompt shelf(topic: String) -> Grounded<Int> uses retrieval:
    """Which shelf holds {topic}"""

prompt keeper(topic: String) -> Grounded<String> uses retrieval:
    """Who keeps {topic}"""

agent main() -> Int:
    counts = [0, 0, 0]
    at = shelf("finches")
    counts[at] = 9
    counts[at] += 1
    seen: Map<String, Int> = {"ana": 1}
    who = keeper("finches")
    seen[who] = 4
    seen[who] += 1
    return counts[0] * 100 + counts[1] * 10 + counts[2] + seen["ana"].unwrap_or(0) * 1000
"#;

async fn on_the_interpreter() {
    let ir = compile_to_ir(PROGRAM).unwrap_or_else(|errors| panic!("the program compiles: {errors:#?}"));
    let adapter = MockAdapter::new("mock-1").reply("shelf", json!(1)).reply("keeper", json!("ana"));
    let runtime = Runtime::builder().llm(Arc::new(adapter)).default_model("mock-1").build();
    match run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("the program runs") {
        Value::Int(n) => assert_eq!(n, 5100),
        other => panic!("expected an Int, got {other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_plain_value_is_stored_at_a_grounded_index_on_both_engines() {
    on_the_interpreter().await;

    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("main.cor");
    std::fs::write(&source, PROGRAM).unwrap();
    corvid_test_paths::linked_test_tools_staticlib();
    let built = corvid_driver::build_native_to_disk_with(&source, &[], &corvid_driver::NativeBuildOptions::for_tests()).unwrap();
    assert!(built.diagnostics.is_empty(), "{:?}", built.diagnostics);
    let out = Command::new(built.output_path.unwrap())
        .env("CORVID_MODEL", "mock-1")
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", r#"{"shelf":[1],"keeper":["ana"]}"#)
        .env("CORVID_DEBUG_ALLOC", "1")
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    // The index's number is read and the index let go: nothing leaks.
    let stderr = String::from_utf8_lossy(&out.stderr);
    let count = |key: &str| stderr.lines().find_map(|line| line.strip_prefix(key)).and_then(|n| n.trim().parse::<i64>().ok());
    assert!(count("ALLOCS=").is_some(), "the leak detector reported: {stderr}");
    assert_eq!(count("ALLOCS="), count("RELEASES="), "every allocation is released: {stderr}");
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "5100");
}

/// The slot is typed by the list, so what the list cannot hold is still
/// refused there, in the list's terms.
#[test]
fn a_grounded_index_does_not_change_what_the_slot_takes() {
    let wrong = PROGRAM.replace("counts[at] = 9", "counts[at] = \"nine\"");
    let errors = format!("{:?}", compile_to_ir(&wrong).expect_err("text is not an Int"));
    assert!(errors.contains("expected `Int`") || errors.contains("expected: \"Int\""), "{errors}");
    assert!(!errors.contains("Grounded"), "{errors}");
}
