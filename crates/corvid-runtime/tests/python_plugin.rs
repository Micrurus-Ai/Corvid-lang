//! Python on demand: `import python` calls through the `corvid_python`
//! plugin, loaded on the first call against the machine's own Python 3.
//! These need the plugin built (`cargo build -p corvid-python`) and a
//! Python 3 shared library; the gate and CI build the plugin first.
#![cfg(feature = "python")]

use corvid_runtime::{PythonRuntime, PythonSandboxProfile, RuntimeError};
use serde_json::json;

#[test]
fn calls_python_function_and_marshals_scalars() {
    let value = PythonRuntime::new().call_function("math", "sqrt", &[json!(81.0)]).expect("python call");
    assert_eq!(value, json!(9.0));
}

#[test]
fn marshals_python_dicts_and_lists() {
    let value = PythonRuntime::new()
        .call_function("json", "loads", &[json!(r#"{"items":[1,true,"x"]}"#)])
        .expect("python call");
    assert_eq!(value, json!({"items": [1, true, "x"]}));
}

#[test]
fn preserves_python_exception_traceback() {
    let err = PythonRuntime::new().call_function("math", "sqrt", &[json!(-1.0)]).expect_err("python error");
    match err {
        RuntimeError::PythonFailed { traceback, .. } => assert!(traceback.contains("ValueError"), "{traceback}"),
        other => panic!("unexpected error: {other}"),
    }
}

/// The effect policy is checked before a request reaches Python.
#[test]
fn sandbox_denies_undeclared_filesystem_modules() {
    let err = PythonRuntime::new()
        .call_function_with_policy("os", "getcwd", &[], &PythonSandboxProfile::new(["network"]))
        .expect_err("policy denial");
    assert!(matches!(err, RuntimeError::PythonPolicyDenied { required_effect, .. } if required_effect == "filesystem"));
}

#[test]
fn sandbox_allows_declared_filesystem_modules() {
    let value = PythonRuntime::new()
        .call_function_with_policy("os", "getcwd", &[], &PythonSandboxProfile::new(["filesystem"]))
        .expect("policy allows call");
    assert!(value.as_str().is_some());
}
