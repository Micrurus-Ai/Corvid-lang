//! Large values beside the trace (large values LV-1): a value longer than
//! 64 KiB is kept once in `<run>.values/<sha256>` beside the run's trace,
//! the trace line holds a reference, and replay answers with the very
//! value, its hash checked.

use corvid_driver::{compile_to_ir, run_ir_with_runtime};
use corvid_runtime::Runtime;
use corvid_vm::Value;

const PROGRAM: &str = "tool big_text(n: Int) -> String\n\nagent main() -> String:\n    return big_text(400000)\n";

#[tokio::test]
async fn a_large_tool_result_is_kept_beside_the_trace_and_replayed_exactly() {
    let ir = compile_to_ir(PROGRAM).expect("compiles");
    let dir = tempfile::tempdir().unwrap();
    let runtime = Runtime::builder()
        .tool("big_text", |args| async move {
            let n = args[0].as_u64().unwrap_or(0) as usize;
            Ok(serde_json::json!("corvid ".repeat(n / 7)))
        })
        .trace_to(dir.path())
        .build();
    let recorded = run_ir_with_runtime(&ir, Some("main"), vec![], &runtime).await.expect("recorded run");
    let trace = runtime.tracer().path().to_path_buf();
    drop(runtime);
    let Value::String(text) = &recorded else { panic!("{recorded:?}") };
    assert!(text.len() > 300_000);

    // The trace holds references; the value is stored once beside it,
    // though both the tool's result and the run's result are that value.
    let size = std::fs::metadata(&trace).unwrap().len();
    assert!(size < 20_000, "the trace file is small: {size} bytes");
    let values = corvid_trace_schema::large_values::values_dir(&trace);
    assert_eq!(std::fs::read_dir(&values).unwrap().count(), 1, "one value, stored once");

    // Replay answers from the trace with no tool registered.
    let replay = Runtime::builder().replay_from(&trace).build();
    let replayed = run_ir_with_runtime(&ir, Some("main"), vec![], &replay).await.expect("replayed run");
    assert_eq!(replayed, recorded, "the very value comes back");

    // A value changed after recording is refused, naming its hash.
    let stored = std::fs::read_dir(&values).unwrap().next().unwrap().unwrap().path();
    let hash = stored.file_name().unwrap().to_string_lossy().to_string();
    std::fs::write(&stored, "altered").unwrap();
    let error = corvid_trace_schema::read_events_from_path(&trace).unwrap_err().to_string();
    assert!(error.contains(&hash), "{error}");

    // A trace copied without its values directory names the directory and
    // says it travels with the trace (large values LV-2).
    std::fs::remove_dir_all(&values).unwrap();
    let error = corvid_trace_schema::read_events_from_path(&trace).unwrap_err().to_string();
    assert!(error.contains("which is missing") && error.contains(&values.display().to_string()), "{error}");
    let replay = Runtime::builder().replay_from(&trace).build();
    let error = run_ir_with_runtime(&ir, Some("main"), vec![], &replay).await.expect_err("no values, no replay").to_string();
    assert!(error.contains("which is missing"), "{error}");
}
