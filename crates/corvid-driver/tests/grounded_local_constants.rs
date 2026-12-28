//! A local constant contributes exactly what the same literal contributes.
use corvid_driver::{compile_to_ir, run_ir_with_runtime, Runtime, Value};
use corvid_runtime::MockAdapter;
use serde_json::{json, Value as Json};
use std::process::Command;
use std::sync::Arc;

const PROGRAM: &str = r#"
effect retrieval:
    data: grounded

prompt find(topic: String) -> Grounded<String> uses retrieval:
    """Find {topic}"""

type Report:
    inline: Grounded<String>
    title: Grounded<String>
    edited: Grounded<String>
    filled: Grounded<String>

agent main() -> String:
    doc = find("refunds")
    head = "Summary: "
    suffix = "days."
    template = "Read NAME"
    title = head + doc
    edited = doc.replace("days", suffix)
    filled = template.replace("NAME", doc)
    return Report("Summary: " + doc, title, edited, filled).to_json()
"#;

fn report(text: &str) -> Json {
    let mut report: Json = serde_json::from_str(text).unwrap();
    for field in report.as_object_mut().unwrap().values_mut() {
        let sources = field["sources"].as_array_mut().unwrap();
        for entry in sources.iter_mut() {
            entry.as_object_mut().unwrap().remove("timestamp_ms");
        }
        assert!(!sources.is_empty());
    }
    assert_eq!(report["title"], report["inline"]);
    for key in ["edited", "filled"] {
        assert_eq!(report[key]["sources"], json!([{"kind":"retrieval","name":"find"}]));
    }
    report
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn constants_keep_the_document_source_on_both_tiers() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("main.cor");
    std::fs::write(&source, PROGRAM).unwrap();
    let ir = compile_to_ir(PROGRAM).expect("a named literal keeps the source");
    let adapter = MockAdapter::new("mock-1").reply("find", json!("30 days"));
    let runtime = Runtime::builder()
        .llm(Arc::new(adapter))
        .default_model("mock-1")
        .build();
    let Value::String(text) = run_ir_with_runtime(&ir, None, vec![], &runtime)
        .await
        .unwrap()
    else {
        panic!("expected a report")
    };
    let expected = report(&text);
    assert_eq!(expected["title"]["value"], "Summary: 30 days");
    assert_eq!(expected["edited"]["value"], "30 days.");
    assert_eq!(expected["filled"]["value"], "Read 30 days");

    corvid_test_paths::linked_test_tools_staticlib();
    let built = corvid_driver::build_native_to_disk_with(&source, &[], &corvid_driver::NativeBuildOptions::for_tests()).unwrap();
    assert!(built.diagnostics.is_empty(), "{:?}", built.diagnostics);
    let out = Command::new(built.output_path.unwrap())
        .env("CORVID_MODEL", "mock-1")
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", r#"{"find":["30 days"]}"#)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(report(&String::from_utf8_lossy(&out.stdout)), expected);
}

#[test]
fn a_write_anywhere_in_the_body_rules_out_a_constant() {
    for body in [
        "head = \"A\"\n    head = \"B\"\n    return head + doc",
        "head = \"A\"\n    if edit:\n        head = note\n    return doc.replace(\"x\", head)",
        "head = \"A\"\n    title = head + doc\n    head = note\n    return title",
        "if edit:\n        head = \"A\"\n        return head + doc\n    return doc",
        "head = \"A\"\n    head += note\n    return head + doc",
        "note = \"A\"\n    return note + doc",
        "for head in [note]:\n        return head + doc\n    head = \"A\"\n    return head + doc",
        "head = note\n    return head + doc",
    ] {
        let program = format!("agent title(doc: Grounded<String>, note: String, edit: Bool) -> Grounded<String>:\n    {body}\n");
        let errors = compile_to_ir(&program).expect_err(&program);
        assert!(
            errors
                .iter()
                .any(|d| d.code == "E0267" || d.code == "E0207"),
            "{program} {errors:?}"
        );
    }
}

#[test]
fn lists_and_aliases_follow_the_same_rule() {
    let source = r#"agent tags(doc: Grounded<List<String>>) -> Grounded<List<String>>:
    label = "bird"
    names = [label]
    return names + doc
"#;
    compile_to_ir(source).unwrap();
    let changed = source.replace("    return", "    names[0] = \"finch\"\n    return");
    let errors = compile_to_ir(&changed).unwrap_err();
    assert!(errors.iter().any(|d| d.code == "E0267"), "{errors:?}");
}
