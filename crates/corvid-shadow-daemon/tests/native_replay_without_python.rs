//! A native shadow replay of a program that imports Python needs no Python:
//! every call is answered from the recording. The daemon is built without
//! Python support, so a replay that placed the Python plugin could replay
//! no such program.

use corvid_shadow_daemon::{NativeShadowExecutor, ShadowExecutionMode, ShadowReplayExecutor};

const PROGRAM: &str = "\
import python \"./python/sums\" as sums effects: pure:
    fn total(values: List<Int>) -> Int

agent main() -> Int:
    return sums.total([1, 2])
";

/// What `corvid run --target native` recorded of the program, with an answer
/// the function does not give: only the recording can have given it.
const RECORDING: &str = r#"{"kind":"schema_header","version":3,"writer":"corvid-codegen-cl","commit_sha":null,"source_path":"../../program.cor","tzdb_version":"2025b","ts_ms":1798763100614,"run_id":"run-1"}
{"kind":"seed_read","ts_ms":1798763100615,"run_id":"run-1","purpose":"rollout_default_seed","value":1798763100614}
{"kind":"run_started","ts_ms":1798763101348,"run_id":"run-1","agent":"main","args":[]}
{"kind":"tool_call","ts_ms":1798763101348,"run_id":"run-1","tool":"python:./python/sums.total","args":[[1,2]]}
{"kind":"tool_result","ts_ms":1798763101396,"run_id":"run-1","tool":"python:./python/sums.total","result":300}
{"kind":"run_completed","ts_ms":1798763101396,"run_id":"run-1","ok":true,"result":300,"error":null}
"#;

#[tokio::test]
async fn a_native_shadow_replay_goes_on_where_the_programs_python_is_gone() {
    let project = tempfile::tempdir().unwrap();
    let source = project.path().join("program.cor");
    let module = project.path().join("python").join("sums.py");
    std::fs::create_dir_all(module.parent().unwrap()).unwrap();
    std::fs::write(&source, PROGRAM).unwrap();
    std::fs::write(&module, "def total(values):\n    return sum(values)\n").unwrap();
    std::fs::write(project.path().join("corvid.toml"), "[python]\nlibrary = \"found\"\n").unwrap();
    let recording = project.path().join("recording.jsonl");
    std::fs::write(&recording, RECORDING).unwrap();

    let executor = NativeShadowExecutor::from_program_path(&source).unwrap();
    std::fs::remove_file(&module).unwrap();
    let outcome = executor.execute(&recording, ShadowExecutionMode::Replay).await.unwrap();

    assert!(outcome.ok, "native shadow error: {:?}", outcome.error);
    assert_eq!(outcome.shadow_output, Some(serde_json::json!(300)));
    assert!(outcome.replay_divergence.is_none(), "{:?}", outcome.replay_divergence);
}
