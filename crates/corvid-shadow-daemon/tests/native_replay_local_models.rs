//! A native shadow replay of a program that imports a local model finds the
//! model, as `corvid run` does. The built program sits in the build cache
//! and opens each model beside itself, so the native tier places the
//! program's models there before every start, cached binary or not.
#![cfg(feature = "local-models")]

use corvid_driver::{BuiltProgramStart, build_or_get_cached_native, compile_to_ir_with_config_at_path, prepare_built_program};
use corvid_models::testing::WORD_TOKENIZER;
use corvid_shadow_daemon::{NativeShadowExecutor, ShadowExecutionMode, ShadowReplayExecutor};

#[tokio::test]
async fn a_native_shadow_replay_places_the_programs_local_model_beside_the_binary() {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(tmp.path().join("models")).unwrap();
    std::fs::write(tmp.path().join("models").join("tokenizer.json"), WORD_TOKENIZER).unwrap();
    let source_path = tmp.path().join("program.cor");
    let source = "\
import model \"models/tokenizer.json\" as tok effects: local_inference

effect local_inference:
    cost: $0.01

agent main() -> Int:
    return tok.count(\"hello corvid world\")
";
    std::fs::write(&source_path, source).unwrap();

    let ir = compile_to_ir_with_config_at_path(source, &source_path, None).unwrap_or_else(|d| panic!("{d:#?}"));
    let binary = build_or_get_cached_native(&source_path, source, &ir, None).expect("native compile").path;
    // Recorded the way `corvid run` starts the built program.
    let recorded_trace = tmp.path().join("recorded-native.jsonl");
    let recorded = std::process::Command::new(&binary)
        .env("CORVID_TRACE_PATH", &recorded_trace)
        .envs(prepare_built_program(&source_path, &ir, &binary, BuiltProgramStart::Live).unwrap())
        .output()
        .expect("run native recording");
    assert!(
        recorded.status.success(),
        "recording failed\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&recorded.stdout),
        String::from_utf8_lossy(&recorded.stderr)
    );

    // The build cache is shared: what was placed beside the binary for one
    // run need not be there for the next.
    let placed = binary.parent().unwrap().join("models");
    std::fs::remove_dir_all(&placed).unwrap();

    let executor = NativeShadowExecutor::from_program_path(&source_path).unwrap();
    let outcome = executor.execute(&recorded_trace, ShadowExecutionMode::Replay).await.unwrap();

    assert!(outcome.ok, "native shadow error: {:?}", outcome.error);
    assert_eq!(outcome.recorded_output, Some(serde_json::json!(3)));
    assert_eq!(outcome.shadow_output, Some(serde_json::json!(3)));
    assert!(placed.join("tokenizer.json").exists(), "the tokenizer is placed beside the binary again");
}
