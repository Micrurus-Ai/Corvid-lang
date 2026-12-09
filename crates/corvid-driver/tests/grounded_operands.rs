//! An operator's result is grounded only when every operand is grounded
//! or written in the program as a literal (market readiness, item 8;
//! proposal "An operator's result is grounded only when its operands
//! are sourced"). One grounded operand used to be enough, so text with
//! no source joined to a retrieved document left as `Grounded<String>`.

use corvid_driver::{compile_to_ir, run_ir_with_runtime, Runtime, Value};

const SOURCES: &str = r#"
effect retrieval:
    data: grounded

prompt find(topic: String) -> Grounded<String> uses retrieval:
    """Find {topic}"""

prompt count(topic: String) -> Grounded<Int> uses retrieval:
    """Count {topic}"""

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

fn refused_for_its_operand(body: &str) {
    let found = errors(body);
    assert_eq!(found.len(), 1, "{body}\n{found:#?}");
    assert!(found[0].starts_with("[E0267]") && found[0].contains("has no source"), "{body}\n{found:#?}");
}

/// The program of the report, with model text in place of the literal:
/// it compiled, and the invented text left as grounded.
#[test]
fn text_with_no_source_does_not_leave_as_grounded() {
    // A model's text with no source.
    refused_for_its_operand("agent main() -> Grounded<String>:\n    return find(\"refunds\") + invent(\"refunds\")\n");
    // On either side of the operator.
    refused_for_its_operand("agent main() -> Grounded<String>:\n    return invent(\"refunds\") + find(\"refunds\")\n");
    // A parameter: whatever the caller sent.
    refused_for_its_operand("agent main(note: String) -> Grounded<String>:\n    return find(\"refunds\") + note\n");
    // An answer of unknown confidence.
    refused_for_its_operand("agent main(note: Uncertain<String>) -> Grounded<String>:\n    return find(\"refunds\") + note\n");
    // Arithmetic and comparison follow the same rule.
    refused_for_its_operand("agent main(quantity: Int) -> Grounded<Int>:\n    return count(\"price\") * quantity\n");
    refused_for_its_operand("agent main(limit: Int) -> Grounded<Bool>:\n    return count(\"price\") > limit\n");
    // So does joining lists.
    refused_for_its_operand("agent main(more: List<String>) -> Grounded<List<String>>:\n    return tags(\"birds\") + more\n");
}

/// A result bound to a name first is plain, and the ordinary mismatch
/// says so where it is returned as grounded.
#[test]
fn a_mixed_result_is_plain_wherever_it_goes() {
    let found = errors("agent main(note: String) -> Grounded<String>:\n    text = find(\"refunds\") + note\n    return text\n");
    assert!(found.iter().any(|e| e.starts_with("[E0207]") && e.contains("returns `String`")), "{found:#?}");
    // Where no grounded result is claimed, the same line is ordinary code.
    assert_eq!(errors("agent main(quantity: Int) -> Int:\n    return count(\"price\") * quantity\n"), Vec::<String>::new());
}

/// The program's own text is no outside input, and an operand with a
/// source keeps the result grounded.
#[test]
fn literals_and_sourced_operands_keep_the_result_grounded() {
    for body in [
        "agent main() -> Grounded<String>:\n    return \"Policy: \" + find(\"refunds\") + \".\"\n",
        "agent main() -> Grounded<String>:\n    return find(\"refunds\") + find(\"returns\")\n",
        "agent main() -> Grounded<Int>:\n    return count(\"price\") * 2 + count(\"fee\") - -1\n",
        "agent main() -> Grounded<Bool>:\n    return count(\"price\") > 100\n",
        "agent main() -> Grounded<List<String>>:\n    return [\"first\"] + tags(\"birds\") + tags(\"fish\")\n",
    ] {
        assert_eq!(errors(body), Vec::<String>::new(), "{body}");
    }
}

/// Inside `@grounded_pure` the sources may not end anywhere, and an
/// operand with no source is where they end.
#[test]
fn grounded_pure_refuses_an_operand_with_no_source() {
    // The result is not returned, so nothing but the operator drops them.
    let found = errors("@grounded_pure\nagent main(note: String) -> Grounded<String>:\n    text = find(\"refunds\") + note\n    return find(\"returns\")\n");
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(found[0].starts_with("[E0114]"), "{found:#?}");
    assert_eq!(errors("@grounded_pure\nagent main() -> Grounded<String>:\n    return find(\"refunds\") + \" (policy)\"\n"), Vec::<String>::new());
}

/// What runs agrees with the types: a mixed join is a plain value with
/// no sources, and a join with a literal keeps them.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_value_that_runs_is_grounded_only_when_the_type_is() {
    let run = |body: &'static str| async move {
        let ir = compile_to_ir(&format!("{SOURCES}\n{body}")).expect("the program compiles");
        let adapter = corvid_runtime::MockAdapter::new("mock-1")
            .reply("find", serde_json::json!("Refunds within 30 days"))
            .reply("invent", serde_json::json!(", and unlimited for everyone"));
        let runtime = Runtime::builder().llm(std::sync::Arc::new(adapter)).default_model("mock-1").build();
        run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("the program runs")
    };
    match run("agent main() -> String:\n    return find(\"refunds\") + invent(\"refunds\")\n").await {
        Value::String(text) => assert_eq!(text.as_ref(), "Refunds within 30 days, and unlimited for everyone"),
        other => panic!("a plain String, got {other:?}"),
    }
    let Value::Grounded(grounded) = run("agent main() -> Grounded<String>:\n    return find(\"refunds\") + \".\"\n").await else {
        panic!("a grounded value")
    };
    match grounded.inner.get() {
        Value::String(text) => assert_eq!(text.as_ref(), "Refunds within 30 days."),
        other => panic!("a String, got {other:?}"),
    }
    assert!(!grounded.sources().is_empty(), "the document's sources are kept");
}
