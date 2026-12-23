//! `Int` arithmetic written as constants is evaluated while checking, and
//! arithmetic that can never succeed is a compile error (calc Phase 3,
//! first slice; market readiness item 24). `9223372036854775807 + 1` was
//! found only when the line ran.

use corvid_driver::{compile_to_ir, run_ir_with_runtime};
use corvid_runtime::Runtime;
use corvid_vm::Value;

fn errors(body: &str) -> Vec<String> {
    match compile_to_ir(body) {
        Ok(_) => Vec::new(),
        Err(errors) => errors.into_iter().map(|e| e.message).collect(),
    }
}

/// The one error `expression` gives as an agent's result.
fn refusal(expression: &str) -> String {
    let found = errors(&format!("agent main() -> Int:\n    return {expression}\n"));
    assert_eq!(found.len(), 1, "`{expression}`: {found:#?}");
    found.into_iter().next().unwrap()
}

#[test]
fn constant_arithmetic_that_cannot_succeed_is_refused_with_its_values() {
    let overflow = refusal("9223372036854775807 + 1");
    assert!(overflow.contains("`9223372036854775807 + 1` can never succeed") && overflow.contains("integer overflow"), "{overflow}");
    assert!(refusal("-9223372036854775807 - 2").contains("`-9223372036854775807 - 2` can never succeed"));
    assert!(refusal("4611686018427387904 * 2").contains("integer overflow"));
    assert!(refusal("10 / 0").contains("`10 / 0` can never succeed: it is division by zero"));
    assert!(refusal("10 % 0").contains("`10 % 0` can never succeed: it is modulo by zero"));
    // A constant built from constants: named by its value, at the
    // operator that fails, and said once.
    assert!(refusal("(9223372036854775800 + 7) + 1").contains("`9223372036854775807 + 1`"));
    assert!(refusal("1 + (10 / (5 - 5))").contains("`10 / 0`"));
    assert!(refusal("7 / (2 - 2) + 100 * 3").contains("`7 / 0`"));
    // `@wrapping` makes `+`, `-` and `*` wrap; division still faults.
    let wrapping = errors("@wrapping\nagent main() -> Int:\n    return 10 / 0\n");
    assert!(wrapping.len() == 1 && wrapping[0].contains("division by zero"), "{wrapping:#?}");
    // Refused wherever it is written, including where it would never run.
    let unreached = errors("agent main() -> Bool:\n    return false and (1 / 0 == 0)\n");
    assert!(unreached.len() == 1 && unreached[0].contains("`1 / 0`"), "{unreached:#?}");
}

#[test]
fn arithmetic_that_succeeds_or_is_not_constant_is_left_alone() {
    for body in [
        "agent main() -> Int:\n    return 9223372036854775806 + 1\n",
        "agent main() -> Int:\n    return -7 / 2 + 10 % 3 * (4 - 1)\n",
        // Known only when run: still checked there.
        "agent main(n: Int) -> Int:\n    return 9223372036854775807 + n\n",
        "agent main(n: Int) -> Int:\n    return 10 / n\n",
        // Constant `Float` arithmetic that always stops is a warning
        // (`W0215`), not an error: the stop is new in 0.2.7
        // (`float_arithmetic_always_stops.rs`).
        "agent main() -> Float:\n    return 1.0 / 0.0\n",
        // An agent that asks for wrapping arithmetic gets it.
        "@wrapping\nagent main() -> Int:\n    return 9223372036854775807 + 1\n",
    ] {
        assert!(errors(body).is_empty(), "{body}: {:#?}", errors(body));
    }
}

/// A refinement is checked against what the constant arithmetic gives.
#[test]
fn a_refinement_sees_the_value_of_constant_arithmetic() {
    let types = "type Search:\n    term: String\n    limit: Int where between(1, 50)\n\n";
    let over = errors(&format!("{types}agent main() -> Int:\n    return Search(\"dune\", 20 + 40).limit\n"));
    assert_eq!(over.len(), 1, "{over:#?}");
    assert!(over[0].contains("between(1, 50)") && over[0].contains("60"), "{}", over[0]);
    assert!(errors(&format!("{types}agent main() -> Int:\n    return Search(\"dune\", 20 + 20).limit\n")).is_empty());
}

/// What the compiler computes is what running computes: the checker and
/// the interpreter evaluate through one function.
#[tokio::test]
async fn the_interpreter_agrees_with_the_compiler() {
    let run = |body: &'static str, arg: i64| async move {
        let ir = compile_to_ir(body).unwrap_or_else(|e| panic!("{body}: {e:#?}"));
        run_ir_with_runtime(&ir, Some("main"), vec![Value::Int(arg)], &Runtime::builder().build()).await
    };
    let value = run("agent main(n: Int) -> Int:\n    return -7 / 2 + 10 % 3 * (4 - 1) + n\n", 0).await.unwrap();
    assert!(matches!(value, Value::Int(0)), "{value:?}");
    for (body, said) in [
        ("agent main(n: Int) -> Int:\n    return 9223372036854775807 + n\n", "integer overflow"),
        ("agent main(n: Int) -> Int:\n    return 10 / (n - 1)\n", "division by zero"),
        ("agent main(n: Int) -> Int:\n    return 10 % (n - 1)\n", "modulo by zero"),
    ] {
        let stopped = run(body, 1).await.unwrap_err().to_string();
        assert!(stopped.contains(said), "{body}: {stopped}");
    }
}
