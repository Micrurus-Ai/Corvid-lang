//! `totals["ana"] *= boxes` does what `total *= boxes` does. The map's
//! rule was a list of its own, which took only another amount on the right
//! and had no `%=`, so an amount kept in a map could not be scaled by a
//! whole number a name holds.
//!
//! Each operator is run on an amount in a map, in a list and in a name, by
//! the interpreter and as a built program.

use corvid_driver::{build_or_get_cached_native_for_tests, compile_to_ir_with_config_at_path, run_ir_with_runtime, Runtime, Value};
use std::process::Command;

fn program() -> String {
    let mut body = String::new();
    for op in ["+=", "-=", "*=", "%="] {
        for right in ["boxes", "rate", "3", "0.25"] {
            body.push_str(&format!(
                "    in_a_map = {{\"ana\": start}}\n    in_a_map[\"ana\"] {op} {right}\n    in_a_list = [start]\n    in_a_list[0] {op} {right}\n    in_a_name = start\n    in_a_name {op} {right}\n    \
                 said = said + in_a_map[\"ana\"].unwrap_or(0.0).to_string() + \" \" + in_a_list[0].to_string() + \" \" + in_a_name.to_string() + \"|\"\n"
            ));
        }
    }
    format!("agent main() -> String:\n    said = \"\"\n    start: Decimal = 19.90\n    rate: Decimal = 1.50\n    boxes = 12\n{body}    return said\n")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_amount_is_updated_alike_in_a_map_a_list_and_a_name_on_both_engines() {
    let program = program();
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("main.cor");
    std::fs::write(&source, &program).unwrap();
    let ir = compile_to_ir_with_config_at_path(&program, &source, None).unwrap_or_else(|errors| panic!("{program}\n{errors:#?}"));

    let answered = run_ir_with_runtime(&ir, None, vec![], &Runtime::builder().build()).await.expect("the interpreter answers");
    let Value::String(answered) = answered else { panic!("a text, got {answered:?}") };
    let updates: Vec<&str> = answered.split_terminator('|').collect();
    assert_eq!(updates.len(), 16, "{answered}");
    for update in &updates {
        let places: Vec<&str> = update.split(' ').collect();
        assert!(places.iter().all(|place| place == &places[0]), "in a map, a list and a name: {update}");
    }
    assert!(updates[8].starts_with("238.8"), "19.90 for each of 12 boxes: {}", updates[8]);

    corvid_test_paths::linked_test_tools_staticlib();
    let binary = build_or_get_cached_native_for_tests(&source, &program, &ir, None).expect("native build").path;
    let output = Command::new(&binary).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim_end(), answered.as_ref(), "as a built program");
}

/// A `Float` beside an amount is refused in a map as elsewhere, and so is
/// a division with no rounding.
#[test]
fn what_an_amount_does_not_take_is_refused_in_a_map_too() {
    for (update, code) in [("m[\"ana\"] *= share", "E0208"), ("m[\"ana\"] /= 3", "E0507")] {
        let program = format!("agent main() -> String:\n    share: Float = 0.5\n    m: Map<String, Decimal> = {{\"ana\": 19.90}}\n    {update}\n    return \"done\"\n");
        let errors = compile_to_ir_with_config_at_path(&program, std::path::Path::new("main.cor"), None).expect_err(update);
        assert_eq!(errors.iter().map(|e| e.code).collect::<Vec<_>>(), [code], "{errors:#?}");
    }
}
