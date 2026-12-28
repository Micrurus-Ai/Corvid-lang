//! A built-in method's result is grounded only when everything that goes
//! into it has a source (market readiness, item 8a). A method's result
//! used to be grounded when its receiver or any argument was, so
//! `doc.replace("limited", note)` left as `Grounded<String>` with `note`
//! unsourced. The rule is the operator's: the receiver and every argument
//! that goes into the result are grounded or written in the program. An
//! argument that only chooses (a position, a length, a key, a test) does
//! not count.

use std::process::Command;
use std::sync::Arc;

use corvid_driver::{build_or_get_cached_native_for_tests, compile_to_ir, compile_to_ir_with_config_at_path, run_ir_with_runtime, Runtime, Value};
use corvid_runtime::MockAdapter;

const SOURCES: &str = r#"
effect retrieval:
    data: grounded

prompt find(topic: String) -> Grounded<String> uses retrieval:
    """Find {topic}"""

prompt tags(topic: String) -> Grounded<List<String>> uses retrieval:
    """Tags for {topic}"""

prompt invent(topic: String) -> String:
    """Say something about {topic}"""
"#;

fn errors(body: &str) -> Vec<String> {
    match compile_to_ir(&format!("{SOURCES}\n{body}")) {
        Ok(_) => Vec::new(),
        Err(diagnostics) => diagnostics.into_iter().map(|d| format!("[{}] {}", d.code, d.message)).collect(),
    }
}

fn refused_for_its_value(body: &str) {
    let found = errors(body);
    assert_eq!(found.len(), 1, "{body}\n{found:#?}");
    assert!(found[0].starts_with("[E0267]") && found[0].contains("this value has no source"), "{body}\n{found:#?}");
}

/// The report's two programs, and the same through other methods: each
/// compiled, and the unsourced text left as grounded.
#[test]
fn a_value_with_no_source_does_not_leave_a_method_as_grounded() {
    // Text with no source put into a grounded document.
    refused_for_its_value("agent main(note: String) -> Grounded<String>:\n    return find(\"refunds\").replace(\"limited\", note)\n");
    // A model's answer with no source, in the same place.
    refused_for_its_value("agent main() -> Grounded<String>:\n    return find(\"refunds\").replace(\"limited\", invent(\"refunds\"))\n");
    // A separator with no source joins grounded parts.
    refused_for_its_value("agent main(note: String) -> Grounded<String>:\n    return tags(\"birds\").join(note)\n");
    // A plain receiver with a grounded argument: the receiver is the text.
    refused_for_its_value("agent main(note: String) -> Grounded<String>:\n    return note.replace(\"NAME\", find(\"refunds\"))\n");
}

/// What only chooses, and what is written in the program or has a source,
/// keeps the result grounded.
#[test]
fn choosing_arguments_and_sourced_values_keep_a_method_grounded() {
    for body in [
        "agent main() -> Grounded<String>:\n    return find(\"refunds\").replace(\"draft\", \"final\")\n",
        "agent main(n: Int) -> Grounded<String>:\n    return find(\"refunds\").substring(0, n)\n",
        "agent main() -> Grounded<String>:\n    return tags(\"birds\").join(\", \")\n",
        "agent main(n: Int) -> Grounded<List<String>>:\n    return tags(\"birds\").filter(t -> t.length() > n)\n",
        "agent main(word: String) -> Grounded<Bool>:\n    return find(\"refunds\").contains(word)\n",
        "agent main() -> Grounded<String>:\n    return \"was NAME\".replace(\"NAME\", find(\"refunds\"))\n",
        "agent main() -> Grounded<String>:\n    return find(\"refunds\").replace(\"30\", find(\"returns\"))\n",
    ] {
        assert_eq!(errors(body), Vec::<String>::new(), "{body}");
    }
}

/// Where the result is not claimed as grounded, the same line is ordinary
/// code, and inside `@grounded_pure` it is where the sources end.
#[test]
fn a_mixed_method_is_plain_and_grounded_pure_refuses_it() {
    assert_eq!(errors("agent main(note: String) -> String:\n    return find(\"refunds\").replace(\"limited\", note)\n"), Vec::<String>::new());
    let found = errors("@grounded_pure\nagent main(note: String) -> Grounded<String>:\n    text = find(\"refunds\").replace(\"limited\", note)\n    return find(\"returns\")\n");
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(found[0].starts_with("[E0114]"), "{found:#?}");
}

const MIXED: &str = r#"
effect retrieval:
    data: grounded

prompt find(topic: String) -> Grounded<String> uses retrieval:
    """Find {topic}"""

prompt invent(topic: String) -> String:
    """Say something about {topic}"""

agent main() -> String:
    mixed = find("refunds").replace("30", invent("refunds"))
    kept = find("refunds").replace("days", "days.")
    return mixed + " | " + kept
"#;

/// The same program on the interpreter and as a built binary: the mixed
/// call runs on the plain text and the other keeps its sources, and both
/// give the same text.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_mixed_method_runs_alike_on_both_tiers() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("main.cor");
    std::fs::write(&source, MIXED).unwrap();
    let ir = compile_to_ir_with_config_at_path(MIXED, &source, None).expect("the program compiles");
    assert_eq!(corvid_driver::native_ability(&ir), Ok(()), "the program runs natively");

    let adapter = MockAdapter::new("mock-1")
        .reply("find", serde_json::json!("Refunds within 30 days"))
        .reply("invent", serde_json::json!("90"));
    let runtime = Runtime::builder().llm(Arc::new(adapter)).default_model("mock-1").build();
    let interpreted = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("the interpreter runs it");
    let Value::String(interpreted) = interpreted else { panic!("a plain String, got {interpreted:?}") };
    assert_eq!(interpreted.as_ref(), "Refunds within 90 days | Refunds within 30 days.");

    corvid_test_paths::linked_test_tools_staticlib();
    let binary = build_or_get_cached_native_for_tests(&source, MIXED, &ir, None).expect("native build").path;
    let output = Command::new(&binary)
        .env("CORVID_MODEL", "mock-1")
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", r#"{"find": ["Refunds within 30 days", "Refunds within 30 days"], "invent": ["90"]}"#)
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim_end(), interpreted.as_ref(), "both tiers give the same text");
}

/// What runs agrees with the types: the mixed call is a plain value, and
/// the call with a literal keeps the document's sources.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_value_that_runs_is_grounded_only_when_the_type_is() {
    let run = |body: &'static str| async move {
        let ir = compile_to_ir(&format!("{SOURCES}\n{body}")).expect("the program compiles");
        let adapter = MockAdapter::new("mock-1")
            .reply("find", serde_json::json!("Refunds within 30 days"))
            .reply("invent", serde_json::json!("90"));
        let runtime = Runtime::builder().llm(Arc::new(adapter)).default_model("mock-1").build();
        run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("the program runs")
    };
    match run("agent main() -> String:\n    return find(\"refunds\").replace(\"30\", invent(\"refunds\"))\n").await {
        Value::String(text) => assert_eq!(text.as_ref(), "Refunds within 90 days"),
        other => panic!("a plain String, got {other:?}"),
    }
    let Value::Grounded(grounded) = run("agent main() -> Grounded<String>:\n    return find(\"refunds\").replace(\"days\", \"days.\")\n").await else {
        panic!("a grounded value")
    };
    assert!(matches!(grounded.inner.get(), Value::String(text) if text.as_ref() == "Refunds within 30 days."));
    assert!(!grounded.sources().is_empty(), "the document's sources are kept");
}
