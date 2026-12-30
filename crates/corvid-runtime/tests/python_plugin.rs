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

/// Every Python call runs on one long-lived thread, whatever thread makes
/// it. Python 3.14 tears a caller thread's Python state down in a
/// thread-exit destructor, which crashed short-lived callers on exit, as a
/// `cargo test` thread is. Python's own thread id shows where each call ran.
#[test]
fn calls_from_short_lived_threads_all_run_on_one_python_thread() {
    let ids: Vec<serde_json::Value> = (0..8)
        .map(|_| std::thread::spawn(|| PythonRuntime::new().call_function("threading", "get_ident", &[]).expect("python call")))
        .collect::<Vec<_>>()
        .into_iter()
        .map(|thread| thread.join().expect("the caller thread ended cleanly"))
        .collect();
    assert!(ids.windows(2).all(|pair| pair[0] == pair[1]), "Python calls ran on more than one thread: {ids:?}");
}

/// The spec of one imported function, as `python_calls_from_ir` builds it.
fn spec(module: &str, member: &str, file: Option<&std::path::Path>, returns: corvid_runtime::PythonReturns) -> corvid_runtime::python_calls::PythonCallSpec {
    corvid_runtime::python_calls::PythonCallSpec {
        module: module.into(),
        member: member.into(),
        file: file.map(|path| corvid_runtime::python_calls::ProjectFile { path: path.to_path_buf(), sha256: None }),
        effects: vec!["pure".into()],
        returns,
        exact: Vec::new(),
    }
}

fn calls(specs: Vec<corvid_runtime::python_calls::PythonCallSpec>) -> corvid_runtime::python_calls::PythonCalls {
    specs.into_iter().map(|spec| (spec.tool_name(), spec)).collect()
}

/// `call_tool` reaches an imported function through its installed spec,
/// the one path both engines take: a value, an exception a
/// `Result<T, String>` holds as its `Err`, and a fault the declared type
/// cannot hold.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn call_tool_reaches_python_through_the_shared_spec() {
    use corvid_runtime::PythonReturns;
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("forecast.py");
    std::fs::write(&file, "def next_week(sales):\n    if len(sales) < 7:\n        raise ValueError(f'need at least 7 days of sales, got {len(sales)}')\n    return {'loaves': 7}\n").unwrap();
    let runtime = corvid_runtime::Runtime::builder()
        .python_calls(calls(vec![
            spec("math", "sqrt", None, PythonReturns::Value),
            spec("./forecast", "next_week", Some(&file), PythonReturns::ResultWithText),
            spec("math", "isqrt", None, PythonReturns::Value),
        ]))
        .build();
    assert_eq!(runtime.call_tool("python:math.sqrt", vec![json!(16.0)]).await.unwrap(), json!(4.0));
    assert_eq!(
        runtime.call_tool("python:./forecast.next_week", vec![json!([1.0, 2.0, 3.0])]).await.unwrap(),
        json!({"tag": "err", "err": "ValueError: need at least 7 days of sales, got 3"})
    );
    assert_eq!(
        runtime.call_tool("python:./forecast.next_week", vec![json!(vec![1.0; 7])]).await.unwrap(),
        json!({"tag": "ok", "ok": {"loaves": 7}})
    );
    match runtime.call_tool("python:math.isqrt", vec![json!(-1)]).await {
        Err(RuntimeError::PythonFailed { traceback, .. }) => assert!(traceback.contains("ValueError"), "{traceback}"),
        other => panic!("a fault, not {other:?}"),
    }
    // A call nothing installed is a fault of whatever built the runtime.
    let refused = runtime.call_tool("python:math.floor", vec![json!(1.5)]).await.unwrap_err();
    assert!(refused.to_string().contains("was not set up before the program ran"), "{refused}");
}

/// Everything present passes; a missing module, or one a project file
/// imports at its top level, is named with what imports it. An import
/// inside `try` is the file's own fallback and is not asked for.
#[test]
fn the_start_check_passes_when_everything_is_present_and_names_what_is_not() {
    use corvid_runtime::PythonReturns;
    let dir = tempfile::tempdir().unwrap();
    let good = dir.path().join("good.py");
    std::fs::write(&good, "import statistics\nimport os.path\nfrom collections import abc\ntry:\n    import corvid_absent_fallback\nexcept ImportError:\n    pass\n\ndef f():\n    return 1\n").unwrap();
    let present = calls(vec![spec("math", "sqrt", None, PythonReturns::Value), spec("./good", "f", Some(&good), PythonReturns::Value)]);
    corvid_runtime::python_calls::start_check(&present).expect("everything is present");

    let bad = dir.path().join("bad.py");
    std::fs::write(&bad, "import corvid_absent_numpy\n\ndef f():\n    return 1\n").unwrap();
    let missing = calls(vec![spec("corvid_absent_yaml", "load", None, PythonReturns::Value), spec("./bad", "f", Some(&bad), PythonReturns::Value)]);
    let refused = corvid_runtime::python_calls::start_check(&missing).unwrap_err().to_string();
    assert!(refused.starts_with("this program calls Python, and the Python it uses ("), "{refused}");
    assert!(refused.contains("no module `corvid_absent_yaml`, which the program imports"), "{refused}");
    assert!(refused.contains(&format!("no module `corvid_absent_numpy`, which `{}` imports", bad.display())), "{refused}");

    // A file changed after a build recorded its checksum.
    let mut changed = calls(vec![spec("./good", "f", Some(&good), PythonReturns::Value)]);
    changed.values_mut().next().unwrap().file.as_mut().unwrap().sha256 = Some("0".repeat(64));
    let refused = corvid_runtime::python_calls::start_check(&changed).unwrap_err().to_string();
    assert!(refused.contains("changed after this program was built; build it again"), "{refused}");
}
