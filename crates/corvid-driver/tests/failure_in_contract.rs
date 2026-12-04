//! Failure values FV-3: a caught `Failure` has a JSON form a route or a
//! reply can send, and the application contract publishes `Failure` and
//! `FailureKind`, so every client and SDK reads one shape and renders a
//! notice for each kind.

use corvid_driver::{compile_to_ir, run_ir_with_runtime};
use corvid_runtime::RuntimeError;
use corvid_vm::Value;

const PROGRAM: &str = "\
tool lookup(term: String) -> String

agent looked_up(term: String) -> Option<Failure>:
    found = lookup(term)
    return None

public agent search(term: String) -> Option<Failure>:
    return try looked_up(term) else failure -> Some(failure)

agent main() -> String:
    return try lookup(\"x\") else failure -> failure.to_json()
";

#[tokio::test]
async fn a_failure_crosses_json_as_the_contract_states_it() {
    let ir = compile_to_ir(PROGRAM).unwrap_or_else(|errors| panic!("{errors:#?}"));
    let runtime = corvid_runtime::Runtime::builder()
        .tool("lookup", |_| async move {
            Err(RuntimeError::ToolFailed { tool: "lookup".into(), message: "the index is down".into() })
        })
        .build();
    let Value::String(text) = run_ir_with_runtime(&ir, Some("main"), vec![], &runtime).await.expect("run") else {
        panic!("text expected")
    };
    let json: serde_json::Value = serde_json::from_str(&text).expect("JSON text");
    assert_eq!(
        json,
        serde_json::json!({
            "call": "lookup",
            "kind": { "tag": "variant", "type": "FailureKind", "variant": "Tool", "fields": [] },
            "message": "tool `lookup` failed: the index is down",
        })
    );
}

#[test]
fn the_contract_publishes_failure_and_every_kind() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("main.cor");
    std::fs::write(&file, PROGRAM).unwrap();
    let contract = corvid_driver::compile_to_application_contract_with_config(PROGRAM, file.to_str().unwrap(), "test", None)
        .unwrap_or_else(|d| panic!("{d:#?}"));
    let failure = contract.types.iter().find(|ty| ty.name == "Failure").expect("the contract declares Failure");
    let fields: Vec<(&str, &str)> = failure.fields.iter().map(|f| (f.name.as_str(), f.type_name.as_str())).collect();
    assert_eq!(fields, [("kind", "FailureKind"), ("call", "String"), ("message", "String")]);
    let kind = contract.types.iter().find(|ty| ty.name == "FailureKind").expect("the contract declares FailureKind");
    let variants: Vec<&str> = kind.variants.iter().map(|v| v.name.as_str()).collect();
    assert_eq!(variants, ["Tool", "Model", "Database", "Timeout", "Unusable"]);

    // A program that never writes either type publishes neither.
    let plain = "agent main() -> Int:\n    return 1\n";
    std::fs::write(&file, plain).unwrap();
    let contract = corvid_driver::compile_to_application_contract_with_config(plain, file.to_str().unwrap(), "test", None)
        .unwrap_or_else(|d| panic!("{d:#?}"));
    assert!(!contract.types.iter().any(|ty| ty.name == "Failure" || ty.name == "FailureKind"));
}

#[test]
fn a_failure_is_not_read_from_json() {
    let source = "type Saved:\n    failure: Failure\n\nagent read(text: String) -> Int:\n    saved = Saved.from_json(text)\n    return 0\n";
    let errors = compile_to_ir(source).expect_err("a Failure cannot be decoded");
    assert!(format!("{errors:?}").contains("caught outage"), "{errors:?}");
}
