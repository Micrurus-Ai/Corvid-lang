//! A model's answer or a tool's answer whose type holds a calc rule
//! (`sku: String where valid_sku`) is refused alike by both engines: the
//! decoder cannot run the rule there yet, so it refuses every value of the
//! field, saying so, even one the rule would accept. The program builds for
//! native code, and each run is compared with the interpreter's.

use std::process::Command;
use std::sync::Arc;

use corvid_driver::{build_or_get_cached_native_for_tests, compile_to_ir_with_config_at_path, run_ir_with_runtime};
use corvid_runtime::{MockAdapter, Runtime};

/// What the interpreter said and what the built binary wrote on its error
/// stream, each without the prefix its engine gives a run's error.
fn compare(program: &str, runtime: Runtime, env: &[(&str, &str)], tools: bool) -> (String, String) {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("main.cor");
    std::fs::write(&source, program).unwrap();
    let ir = compile_to_ir_with_config_at_path(program, &source, None).expect("program compiles");
    // A program with a tool of its own builds with its tools library, which
    // the build below links; without one, it must be native as it stands.
    if !tools {
        assert_eq!(corvid_driver::native_ability(&ir), Ok(()), "the program builds for native code");
    }
    let interpreted = tokio::runtime::Runtime::new()
        .unwrap()
        .block_on(run_ir_with_runtime(&ir, None, vec![], &runtime))
        .expect_err("the interpreter refuses the answer")
        .to_string();
    corvid_test_paths::linked_test_tools_staticlib();
    let library = tools.then(corvid_test_paths::test_tools_staticlib);
    let binary = build_or_get_cached_native_for_tests(&source, program, &ir, library.as_deref()).expect("native build").path;
    let output = Command::new(&binary).envs(env.iter().copied()).output().unwrap();
    assert!(!output.status.success(), "the built binary refuses the answer too");
    let native = String::from_utf8_lossy(&output.stderr).trim().trim_start_matches("corvid: ").to_string();
    (interpreted, native)
}

const RULE: &str = "calc valid_sku(sku: String) -> Bool:
    return sku.starts_with(\"SKU-\") and sku.length() == 10

type Order:
    sku: String where valid_sku else \"Use the format SKU-123456\"
    quantity: Int
";

#[test]
fn a_models_answer_with_a_calc_rule_is_refused_alike() {
    let program = format!("{RULE}\nprompt pick(q: String) -> Order:\n    \"\"\"Pick {{q}}\"\"\"\n\nagent main() -> String:\n    return pick(\"x\").sku\n");
    let reply = serde_json::json!({ "sku": "SKU-123456", "quantity": 2 });
    let runtime = Runtime::builder().llm(Arc::new(MockAdapter::new("mock-1").reply("pick", reply.clone()))).default_model("mock-1").build();
    let replies = serde_json::json!({ "pick": reply }).to_string();
    let (interpreted, native) = compare(
        &program,
        runtime,
        &[("CORVID_MODEL", "mock-1"), ("CORVID_TEST_MOCK_LLM", "1"), ("CORVID_TEST_MOCK_LLM_REPLIES", &replies)],
        false,
    );
    let said = "unusable reply: prompt `pick`: at `sku`: expected a value the calc `valid_sku` accepts, which decoding cannot check yet, found \"SKU-123456\"";
    assert!(interpreted.contains(said), "the interpreter said: {interpreted}");
    assert!(native.contains(said), "the built binary said: {native}");
}

#[test]
fn a_tools_answer_with_a_calc_rule_is_refused_alike() {
    // `assign_ticket` in the test tools answers the ticket's title, owner
    // and severity with the budget it was given.
    let program = "calc short(title: String) -> Bool:
    return title.length() < 40

type Ticket:
    title: String
    owner: Option<String>
    severity: Int

type Assignment:
    owner: Option<String>
    severity: Int
    budget: Decimal
    title: String where short

tool assign_ticket(ticket: Ticket, budget: Decimal) -> Assignment

agent main() -> String:
    return assign_ticket(Ticket(\"Login fails\", None, 2), 12.50).title
";
    let runtime = Runtime::builder()
        .tool("assign_ticket", |args| async move {
            let ticket = &args[0];
            Ok(serde_json::json!({ "owner": ticket["owner"], "severity": ticket["severity"], "budget": args[1], "title": ticket["title"] }))
        })
        .build();
    let (interpreted, native) = compare(program, runtime, &[], true);
    let said = "expected a value the calc `short` accepts, which decoding cannot check yet, found \"Login fails\"";
    assert!(interpreted.contains(said), "the interpreter said: {interpreted}");
    assert!(native.contains(said), "the built binary said: {native}");
    // The same words around it: everything from the tool's name on.
    let from_tool = |text: &str| text[text.find("assign_ticket").unwrap_or(0)..].lines().next().unwrap_or("").to_string();
    assert_eq!(from_tool(&native), from_tool(&interpreted), "both engines word the refusal alike");
}
