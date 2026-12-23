//! A refinement on a field or parameter whose type is an alias is held
//! to the type the alias stands for (market readiness, item 9). An alias
//! is its target everywhere, and `amount: Cents where between(0, 100)`
//! with `type Cents = Int` was refused: "requires an Int field, but the
//! field is `Cents`".

use corvid_driver::{compile_to_ir, compile_to_ir_with_config_at_path, run_ir_with_runtime};
use corvid_runtime::Runtime;
use corvid_vm::Value;

const TYPES: &str = "
type Cents = Int
type Pennies = Cents
type Label = String

type Price:
    amount: Cents where between(0, 100)
    change: Pennies where between(0, 9)
    label: Label where len_between(1, 12)
";

fn compile_errors(body: &str) -> Vec<String> {
    match compile_to_ir(&format!("{TYPES}\n{body}")) {
        Ok(_) => Vec::new(),
        Err(errors) => errors.into_iter().map(|e| e.message).collect(),
    }
}

/// The program of the report compiles, through one alias and through
/// two, and the refinement is the one the target type takes.
#[test]
fn a_refinement_on_an_aliased_field_is_accepted_and_held_at_compile_time() {
    let fine = compile_errors("agent main() -> Int:\n    return Price(50, 5, \"tea\").amount\n");
    assert!(fine.is_empty(), "{fine:#?}");
    let over = compile_errors("agent main() -> Int:\n    return Price(250, 5, \"tea\").amount\n");
    assert!(over.iter().any(|m| m == "`Price.amount`: Write a number between 0 and 100 (this value is 250, which `between(0, 100)` refuses)"), "{over:#?}");
    let twice = compile_errors("agent main() -> Int:\n    return Price(50, 10, \"tea\").amount\n");
    assert!(twice.iter().any(|m| m.contains("`Price.change`: Write a number between 0 and 9 (this value is 10, which `between(0, 9)` refuses)")), "{twice:#?}");
    let empty = compile_errors("agent main() -> Int:\n    return Price(50, 5, \"\").amount\n");
    assert!(empty.iter().any(|m| m.contains("`Price.label`: Write text of 1 to 12 characters (this value is \"\", which `len_between(1, 12)` refuses)")), "{empty:#?}");
}

/// A computed value is held to it where the record is built.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_computed_value_is_held_to_the_refinement_of_an_aliased_field() {
    let body = "agent main(n: Int) -> Int:\n    return Price(n, 5, \"tea\").amount\n";
    let ir = compile_to_ir(&format!("{TYPES}\n{body}")).unwrap_or_else(|errors| panic!("must compile: {errors:#?}"));
    let runtime = Runtime::builder().build();
    let run = |n: i64| run_ir_with_runtime(&ir, Some("main"), vec![Value::Int(n)], &runtime);
    assert!(matches!(run(100).await, Ok(Value::Int(100))));
    let stopped = run(101).await.map(|_| ()).map_err(|e| e.to_string()).unwrap_err();
    assert!(stopped.contains("`Price.amount`: Write a number between 0 and 100 (this value is 101, which `between(0, 100)` refuses)"), "{stopped}");
}

/// A parameter's refinement follows the same rule, and a refinement that
/// does not fit the alias's target is still refused.
#[test]
fn parameters_follow_the_rule_and_a_wrong_refinement_is_still_refused() {
    let param = compile_errors("calc tip(amount: Cents where between(0, 20)) -> Int:\n    return amount\n\nagent main() -> Int:\n    return tip(5)\n");
    assert!(param.is_empty(), "{param:#?}");
    let wrong = compile_errors("type Tag:\n    name: Label where between(1, 5)\n\nagent main() -> Int:\n    return 0\n");
    assert!(wrong.iter().any(|m| m.contains("requires an Int field")), "{wrong:#?}");
    let wrong = compile_errors("type Tag:\n    size: Cents where len_between(1, 5)\n\nagent main() -> Int:\n    return 0\n");
    assert!(wrong.iter().any(|m| m.contains("requires a String or List field")), "{wrong:#?}");
}

/// An alias declared in another file and imported with `use` is its
/// target here too.
#[test]
fn an_imported_alias_is_its_target() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("money.cor"), "public type Cents = Int\n").expect("write module");
    let main = "import \"./money\" use Cents\n\ntype Price:\n    amount: Cents where between(0, 100)\n\nagent main() -> Int:\n    return Price(7).amount\n";
    let path = dir.path().join("main.cor");
    std::fs::write(&path, main).expect("write main");
    let errors: Vec<String> = match compile_to_ir_with_config_at_path(main, &path, None) {
        Ok(_) => Vec::new(),
        Err(errors) => errors.into_iter().map(|e| e.message).collect(),
    };
    assert!(errors.is_empty(), "{errors:#?}");
}
