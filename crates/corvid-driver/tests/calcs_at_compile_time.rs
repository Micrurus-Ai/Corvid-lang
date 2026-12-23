//! A constant expression that calls a calc is evaluated while compiling
//! (`docs/proposals/calcs-at-compile-time.md`). One that can never
//! succeed is a compile error; one that needs more steps than the
//! compiler allows is left for run time with a note. Both used to be
//! found only when the line ran.

use corvid_driver::{analyze_with_config_at_path, compile_to_ir, run_ir_with_runtime};
use corvid_runtime::Runtime;
use corvid_vm::Value;

const CALCS: &str = "
type Order:
    sku: String where len_between(10, 10)
    count: Int where between(1, 99)

calc make_sku(n: Int) -> String:
    return \"SKU-\" + n.to_string()

calc share(total: Int, people: Int) -> Int:
    return total / people

calc percent(part: Int where between(0, 100)) -> Int:
    return part

calc nth(items: List<Int>, at: Int) -> Int:
    return items[at]

calc count_to(n: Int) -> Int:
    i = 0
    while i < n:
        i = i + 1
    return i

calc forever() -> Int:
    i = 0
    while true:
        i = i + 1
    return i

calc deep(n: Int) -> Int:
    if n == 0:
        return 0
    return 1 + deep(n - 1)
";

fn errors(body: &str) -> Vec<String> {
    match compile_to_ir(&format!("{CALCS}\n{body}")) {
        Ok(_) => Vec::new(),
        Err(errors) => errors.into_iter().map(|e| format!("[{}] {} {}", e.code, e.message, e.hint.unwrap_or_default())).collect(),
    }
}

/// The one error an agent returning `expression` gives.
fn refusal(returns: &str, expression: &str) -> String {
    let found = errors(&format!("agent main() -> {returns}:\n    return {expression}\n"));
    assert_eq!(found.len(), 1, "`{expression}`: {found:#?}");
    found.into_iter().next().unwrap()
}

/// What `corvid check` says of a file: its errors, and its warnings.
fn checked(body: &str) -> (Vec<String>, Vec<String>) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("main.cor");
    let source = format!("{CALCS}\n{body}");
    std::fs::write(&path, &source).unwrap();
    let result = analyze_with_config_at_path(&source, &path, None);
    let show = |found: &[corvid_driver::Diagnostic]| found.iter().map(|d| format!("[{}] {}", d.code, d.message)).collect::<Vec<_>>();
    (show(&result.diagnostics), show(&result.warnings))
}

#[test]
fn a_constant_call_that_can_never_succeed_is_a_compile_error() {
    // Arithmetic inside the calc, with the calc's own line.
    let divides = refusal("Int", "share(100, 0)");
    assert!(divides.starts_with("[E0269] `share(100, 0)` can never succeed: division by zero"), "{divides}");
    assert!(divides.contains("it stops at line") && divides.contains("`return total / people`"), "{divides}");

    // A record's refinement, broken by what a calc gives.
    let sku = refusal("Order", "Order(make_sku(5), 1)");
    assert!(sku.contains("`Order(make_sku(5), 1)` can never succeed") && sku.contains("`Order.sku`: Write text of exactly 10 characters (this value is "), "{sku}");

    // A parameter's refinement, through another calc.
    let over = refusal("Int", "percent(share(900, 3))");
    assert!(over.contains("can never succeed") && over.contains("between(0, 100)") && over.contains("300"), "{over}");

    // An index past the end.
    let index = refusal("Int", "nth([1, 2, 3], 7)");
    assert!(index.contains("`nth([1, 2, 3], 7)` can never succeed"), "{index}");

    // Inside a larger constant expression it is reported once, for the
    // whole expression.
    let nested = refusal("Int", "1 + share(10, 2 - 2) * 3");
    assert!(nested.contains("`1 + share(10, 2 - 2) * 3` can never succeed: division by zero"), "{nested}");
}

#[test]
fn a_constant_call_that_succeeds_or_depends_on_a_run_time_value_compiles() {
    for body in [
        "agent main() -> Int:\n    return share(100, 4) + percent(share(90, 3))\n",
        "agent main() -> Order:\n    return Order(make_sku(123456), share(10, 2))\n",
        "agent main() -> Int:\n    return nth([1, 2, 3], 2)\n",
        // Known only when run: checked then, as before.
        "agent main(people: Int) -> Int:\n    return share(100, people)\n",
        "agent main(n: Int) -> Order:\n    return Order(make_sku(n), 1)\n",
        // A name is not followed yet.
        "agent main() -> Int:\n    zero = 0\n    return share(100, zero)\n",
    ] {
        assert!(errors(body).is_empty(), "{body}: {:#?}", errors(body));
    }
}

/// A calc that loops for longer than the compiler allows, loops for
/// ever, or recurses very deep does not hang or crash the compiler, and
/// is not an error: it is left for run time, with a note.
#[test]
fn a_calc_over_the_step_limit_is_left_for_run_time_with_a_note() {
    for call in ["count_to(5000000)", "forever()", "deep(1000000)"] {
        let (errors, warnings) = checked(&format!("agent main() -> Int:\n    return {call}\n"));
        assert!(errors.is_empty(), "{call}: {errors:#?}");
        assert_eq!(warnings.len(), 1, "{call}: {warnings:#?}");
        assert!(warnings[0].starts_with(&format!("[W0213] `{call}` was not evaluated while compiling")) && warnings[0].contains("evaluated when run"), "{}", warnings[0]);
    }
    // Within the limit there is nothing to say.
    let (errors, warnings) = checked("agent main() -> Int:\n    return count_to(1000) + deep(50)\n");
    assert!(errors.is_empty() && warnings.is_empty(), "{errors:#?} {warnings:#?}");
}

/// Counted, not timed: the same file gives the same diagnostics each time.
#[test]
fn the_same_program_gives_the_same_diagnostics() {
    let body = "agent main() -> Int:\n    return count_to(5000000) + share(1, 0)\n\nagent other() -> Int:\n    return share(100, 0)\n";
    let first = checked(body);
    for _ in 0..2 {
        assert_eq!(checked(body), first);
    }
}

/// The compiler's answer is the program's own: what it refuses fails the
/// same way when the same call is made with a run-time value.
#[tokio::test]
async fn what_the_compiler_refuses_is_what_running_does() {
    let ir = compile_to_ir(&format!("{CALCS}\nagent main(people: Int) -> Int:\n    return share(100, people)\n")).unwrap();
    let stopped = run_ir_with_runtime(&ir, Some("main"), vec![Value::Int(0)], &Runtime::builder().build()).await.unwrap_err().to_string();
    assert!(stopped.contains("division by zero"), "{stopped}");
    assert!(refusal("Int", "share(100, 0)").contains("division by zero"));
}
