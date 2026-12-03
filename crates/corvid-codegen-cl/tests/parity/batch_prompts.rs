//! `with batch` prompts on the native tier (batch requests BR-5a). A
//! native batch call takes the runtime's batch path, so its refusals are
//! the interpreter's own; a program whose batch prompt is reached only
//! from a durable job builds natively for everything else.

use super::{ir_of, test_tools_lib_path};
use corvid_codegen_cl::build_native_to_disk;
use corvid_runtime::{ProgrammaticApprover, Runtime};
use std::sync::Arc;

const SRC: &str = r#"
prompt classify(text: String) -> String:
    with batch
    "Classify {text}"

agent overnight(text: String) -> String:
    return classify(text)

agent main() -> Int:
    return 7
"#;

const REACHED: &str = r#"
prompt classify(text: String) -> String:
    with batch
    "Classify {text}"

agent main() -> String:
    return classify("tickets")
"#;

fn native(src: &str) -> std::process::Output {
    let ir = ir_of(src);
    let tmp = tempfile::tempdir().expect("tempdir");
    let produced = build_native_to_disk(&ir, "corvid_batch_parity", &tmp.path().join("prog"), &[test_tools_lib_path().as_path()])
        .expect("a program with a `with batch` prompt builds natively");
    crate::native_command(&produced)
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_RESPONSE", "billing")
        .env("CORVID_MODEL", "mock-1")
        .output()
        .expect("run compiled binary")
}

/// A native program that never reaches its batch prompt runs natively.
#[test]
fn a_program_with_a_batch_prompt_builds_and_runs_natively() {
    let output = native(SRC);
    assert!(output.status.success(), "stderr={}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "7");
}

/// Reached outside a durable job, a batch prompt stops both tiers with the
/// same refusal, naming `corvid jobs enqueue`; it is never sent as an
/// ordinary call.
#[test]
fn a_batch_prompt_outside_a_job_is_refused_on_both_tiers_alike() {
    let ir = ir_of(REACHED);
    let mock = corvid_runtime::MockAdapter::new("mock-1").reply("classify", serde_json::json!("billing"));
    let runtime = Runtime::builder()
        .approver(Arc::new(ProgrammaticApprover::always_yes()))
        .llm(Arc::new(mock))
        .default_model("mock-1")
        .build();
    let interpreted = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(corvid_vm::run_agent(&ir, "main", vec![], &runtime))
        .expect_err("the interpreter refuses a batch call outside a job");
    let refusal = "is sent `with batch`, which answers within hours, so it runs only in a durable job: enqueue the agent with `corvid jobs enqueue`";
    assert!(interpreted.to_string().contains(refusal), "{interpreted}");

    let output = native(REACHED);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "the native run must stop; stdout={}", String::from_utf8_lossy(&output.stdout));
    assert!(stderr.contains(refusal), "{stderr}");
    assert!(!String::from_utf8_lossy(&output.stdout).contains("billing"), "the call must not be answered as an ordinary one");
}
