//! A built program that stops before its run begins says why on its error
//! output. A native shadow replay of it reports that reason, with how the
//! program ended, as a failed interpreter run reports its error. Before,
//! the reason was dropped: the report said only that the shadow trace was
//! missing or empty, which sent the reader looking in the wrong place.

use corvid_driver::{BuiltProgramStart, build_or_get_cached_native, compile_to_ir_with_config_at_path, prepare_built_program};
use corvid_shadow_daemon::{NativeShadowExecutor, ShadowExecutionMode, ShadowExecutorError, ShadowReplayExecutor};

/// A program that declares a connector refuses to start without a
/// connector mode, before its run begins. This run never calls it.
const PROGRAM: &str = r#"
effect http_write:
    cost: 1.0

type NewCharge:
    amount: Int

type Charge:
    id: String

type ChargeError:
    | Declined

connector payments:
    base_url: "http://api.payments.example"
    timeout: 10s
    redirects: never
    published: no
    modes: [real, replay]
    operation charge(new: NewCharge) -> Result<Charge, ChargeError> uses http_write:
        POST "/v1/charges" body new
        on status 402 -> Declined

agent main(go: Bool) -> String:
    if go:
        return match charge(NewCharge(500)):
            Ok(c) -> c.id
            Err(Declined) -> "declined"
    return "skipped"
"#;

#[tokio::test]
async fn a_native_shadow_replay_of_a_program_that_stops_early_reports_what_it_said() {
    // The daemon in this test is started without a connector mode, as a
    // daemon that was not told one would be.
    assert!(std::env::var_os("CORVID_CONNECTOR_MODE").is_none(), "this test needs CORVID_CONNECTOR_MODE unset");

    let tmp = tempfile::tempdir().unwrap();
    let source_path = tmp.path().join("program.cor");
    std::fs::write(&source_path, PROGRAM).unwrap();
    let ir = compile_to_ir_with_config_at_path(PROGRAM, &source_path, None).unwrap_or_else(|d| panic!("{d:#?}"));
    let binary = build_or_get_cached_native(&source_path, PROGRAM, &ir, None).expect("native compile").path;

    // Recorded with the mode set, as `corvid run --mode replay` starts it.
    let recorded_trace = tmp.path().join("recorded-native.jsonl");
    let recorded = std::process::Command::new(&binary)
        .arg("false")
        .env("CORVID_TRACE_PATH", &recorded_trace)
        .env("CORVID_CONNECTOR_MODE", "replay")
        .envs(prepare_built_program(&source_path, &ir, &binary, BuiltProgramStart::Live).unwrap())
        .output()
        .expect("run native recording");
    assert!(
        recorded.status.success(),
        "recording failed\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&recorded.stdout),
        String::from_utf8_lossy(&recorded.stderr)
    );

    let executor = NativeShadowExecutor::from_program_path(&source_path).unwrap();
    let result = executor.execute(&recorded_trace, ShadowExecutionMode::Replay).await;

    let error = match result {
        Err(error) => error,
        Ok(outcome) => panic!(
            "a program that stopped before its run began is a failed replay, not an outcome; ok={} error={:?}",
            outcome.ok, outcome.error
        ),
    };
    let ShadowExecutorError::ProgramStopped { status, said, cut } = &error else {
        panic!("expected the program's own reason, got: {error}");
    };
    assert_eq!(status, "exit status 1");
    assert!(said.contains("this program calls connectors, so it needs a mode"), "{said}");
    assert!(!cut, "a one-line message is kept whole");
    let report = error.to_string();
    assert!(report.contains("stopped before its run began (exit status 1)"), "{report}");
    assert!(report.contains("set CORVID_CONNECTOR_MODE"), "{report}");
    assert!(!report.contains("failed to load"), "{report}");
}
