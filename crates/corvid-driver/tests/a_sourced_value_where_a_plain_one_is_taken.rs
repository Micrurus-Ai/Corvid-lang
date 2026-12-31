//! A value that carries a source or a confidence, given where a plain one is
//! taken: a `range`'s bound, a rule asked with `check`, the text `from_json`
//! reads, a record's or a case's field, a function value's argument and
//! answer, and a map's item added to. The checker accepts each and the source
//! or the confidence ends there. It was not taken off, so the plain place met
//! the wrapped value: most stopped the program with "expected `Int`, got
//! `Grounded<Int>`", and a blank text passed a `not_blank` rule.
//!
//! Each program runs on the interpreter and as a built one.

use corvid_driver::{build_or_get_cached_native_for_tests, compile_to_ir_with_config_at_path, run_ir_with_runtime, Runtime, Value};
use corvid_runtime::llm::mock::MockAdapter;
use std::process::Command;
use std::sync::Arc;

const DECLARATIONS: &str = r#"effect retrieval:
    data: grounded

effect guess:
    confidence: 0.4

prompt sourced_number() -> Grounded<Int> uses retrieval:
    "a number"

prompt sourced_text() -> Grounded<String> uses retrieval:
    "a text"

prompt sourced_blank() -> Grounded<String> uses retrieval:
    "a blank"

prompt unsure_number() -> Int uses guess:
    "a number"

prompt unsure_blank() -> String uses guess:
    "a blank"

type Slot:
    name: String where not_blank

type Pair:
    a: Int
    b: String

choice Shape:
    Small
    Big(size: Int)

calc rounds(most: Int) -> Int:
    total = 0
    for k in range(0, most):
        total += 1
    return total
"#;

/// Each agent, and what it answers when a number is 3.
const CASES: &[(&str, &str, &str)] = &[
    ("a_bound", "    total = 0\n    for k in range(0, NUMBER):\n        total += 1\n    return total.to_string()\n", "3"),
    ("a_list_of_a_range", "    return range(0, NUMBER).length().to_string()\n", "3"),
    ("a_records_field", "    p = Pair { a: NUMBER, b: \"x\" }\n    return rounds(p.a).to_string()\n", "3"),
    ("a_field_over_a_spread", "    p = Pair(1, \"x\")\n    q = Pair { a: NUMBER, ..p }\n    return rounds(q.a).to_string()\n", "3"),
    ("a_field_by_its_name_alone", "    a = NUMBER\n    b = \"x\"\n    p = Pair { a, b }\n    return rounds(p.a).to_string()\n", "3"),
    ("a_cases_field", "    s = Big(NUMBER)\n    return match s:\n        Big(size) -> rounds(size).to_string()\n        Small -> \"small\"\n", "3"),
    ("a_function_values_argument", "    f: (Int) -> Int = (k) -> rounds(k)\n    return f(NUMBER).to_string()\n", "3"),
    ("a_function_values_answer", "    f: (Int) -> Int = (k) -> NUMBER\n    return rounds(f(1)).to_string()\n", "3"),
    ("a_maps_item_added_to", "    m: Map<String, Int> = {\"x\": 1}\n    m[\"x\"] += NUMBER\n    return rounds(m[\"x\"].unwrap_or(0)).to_string()\n", "4"),
    ("a_rule", "    return match Slot.name.check(BLANK):\n        Ok(_) -> \"passed\"\n        Err(_) -> \"refused\"\n", "refused"),
];

/// `from_json` over a text a model gave, which is how a reply is read.
const FROM_JSON: &str = "agent the_text_of_json() -> String:\n    return match Pair.from_json(sourced_text()):\n        Ok(pair) -> pair.b\n        Err(_) -> \"not read\"\n";

fn program() -> (String, String) {
    let mut agents = String::new();
    let mut calls = vec!["the_text_of_json()".to_string()];
    let mut expected = vec!["read".to_string()];
    for (kind, number, blank) in [("sourced", "sourced_number()", "sourced_blank()"), ("unsure", "unsure_number()", "unsure_blank()")] {
        for (name, body, answer) in CASES {
            let body = body.replace("NUMBER", number).replace("BLANK", blank);
            agents.push_str(&format!("\nagent {name}_{kind}() -> String:\n{body}"));
            calls.push(format!("{name}_{kind}()"));
            expected.push(answer.to_string());
        }
    }
    let lines: String = calls.iter().map(|call| format!("    said = said + {call} + \"|\"\n")).collect();
    let main = format!("\nagent main() -> String:\n    said = \"\"\n{lines}    return said\n");
    (format!("{DECLARATIONS}\n{FROM_JSON}{agents}{main}"), expected.iter().map(|answer| format!("{answer}|")).collect())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn each_place_gets_the_plain_value_on_both_engines() {
    let (program, expected) = program();
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("main.cor");
    std::fs::write(&source, &program).unwrap();
    let ir = compile_to_ir_with_config_at_path(&program, &source, None).unwrap_or_else(|errors| panic!("{program}\n{errors:#?}"));

    let adapter = MockAdapter::new("m")
        .reply("sourced_number", serde_json::json!(3))
        .reply("sourced_text", serde_json::json!("{\"a\": 1, \"b\": \"read\"}"))
        .reply("sourced_blank", serde_json::json!("  "))
        .reply_with_confidence("unsure_number", serde_json::json!(3), Default::default(), 0.4)
        .reply_with_confidence("unsure_blank", serde_json::json!("  "), Default::default(), 0.4);
    let runtime = Runtime::builder().llm(Arc::new(adapter)).default_model("m").build();
    let answered = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("the interpreter answers");
    let Value::String(answered) = answered else { panic!("a plain text, got {answered:?}") };
    assert_eq!(answered.as_ref(), expected, "on the interpreter");

    corvid_test_paths::linked_test_tools_staticlib();
    let binary = build_or_get_cached_native_for_tests(&source, &program, &ir, None).expect("native build").path;
    // One answer for each time a prompt is asked.
    let each = |answer: serde_json::Value| serde_json::Value::Array(vec![answer; CASES.len()]);
    let replies = serde_json::json!({
        "sourced_number": each(3.into()),
        "sourced_text": each("{\"a\": 1, \"b\": \"read\"}".into()),
        "sourced_blank": each("  ".into()),
        "unsure_number": each(3.into()),
        "unsure_blank": each("  ".into()),
    });
    let output = Command::new(&binary)
        .env("CORVID_MODEL", "m")
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", replies.to_string())
        .env("CORVID_TEST_MOCK_LLM_CONFIDENCE", r#"{"unsure_number": 0.4, "unsure_blank": 0.4}"#)
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim_end(), expected, "as a built program");
}
