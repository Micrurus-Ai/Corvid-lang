//! One expression evaluated with a step budget, as the compiler will
//! evaluate a constant expression that calls a calc.

use super::*;
use corvid_ir::{IrExpr, IrFile, IrStmt};

const CALCS: &str = "
calc double(n: Int) -> Int:
    return n * 2

calc share(total: Int, people: Int) -> Int:
    return total / people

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

/// The expression `main` returns, in a program of [`CALCS`].
fn returned(expression: &str) -> (IrFile, IrExpr) {
    let ir = ir_of(&format!("{CALCS}\nagent main() -> Int:\n    return {expression}\n"));
    let main = ir.agents.iter().find(|agent| agent.name == "main").expect("main");
    let Some(IrStmt::Return { value: Some(expr), .. }) = main.body.stmts.last() else { panic!("main returns an expression") };
    let expr = expr.clone();
    (ir, expr)
}

fn evaluate(expression: &str, steps: u64) -> (Result<Value, InterpError>, u64) {
    let (ir, expr) = returned(expression);
    evaluate_constant(&ir, &expr, &empty_runtime(), steps)
}

#[test]
fn an_expression_is_evaluated_as_the_program_would_evaluate_it() {
    let (value, used) = evaluate("double(share(100, 4)) + 1", 1_000);
    assert_eq!(value.unwrap(), Value::Int(51));
    assert!(used > 0 && used < 1_000, "{used}");

    // A certain failure is the error a run would stop with.
    let (stopped, _) = evaluate("share(100, 0)", 1_000);
    assert!(matches!(stopped.unwrap_err().kind, InterpErrorKind::Arithmetic(ref said) if said == "division by zero"));
}

#[test]
fn a_calc_that_needs_more_steps_than_the_budget_is_stopped_and_named_so() {
    // Within the budget it finishes.
    let (value, used) = evaluate("count_to(100)", 10_000);
    assert_eq!(value.unwrap(), Value::Int(100));
    assert!(used < 10_000, "{used}");

    // Over it: stopped with the budget's own error, having used all of it.
    let (stopped, used) = evaluate("count_to(100000)", 10_000);
    assert!(matches!(stopped.unwrap_err().kind, InterpErrorKind::StepLimit));
    assert_eq!(used, 10_000);

    // One that never ends is stopped the same way.
    let (stopped, used) = evaluate("forever()", 5_000);
    assert!(matches!(stopped.unwrap_err().kind, InterpErrorKind::StepLimit));
    assert_eq!(used, 5_000);
}

/// The budget is shared with every calc the expression calls, and deep
/// recursion is stopped by a count of its own before it can overflow the
/// interpreter's stack, which a step budget alone would not prevent.
#[test]
fn recursion_is_stopped_by_depth_before_the_stack() {
    let (value, _) = evaluate("deep(150)", 1_000_000);
    assert_eq!(value.unwrap(), Value::Int(150));
    // Far more steps than it could use: the depth is what stops it.
    let (stopped, used) = evaluate("deep(1000000)", 1_000_000_000);
    assert!(matches!(stopped.unwrap_err().kind, InterpErrorKind::StepLimit));
    assert!(used < 100_000, "{used}");
    // A shallow recursion that runs out of steps is stopped by the steps.
    let (stopped, used) = evaluate("deep(150)", 300);
    assert!(matches!(stopped.unwrap_err().kind, InterpErrorKind::StepLimit));
    assert_eq!(used, 300);
}

/// Steps are counted, not timed: the same expression uses the same
/// number every time, so a compiler's answer does not depend on the
/// machine.
#[test]
fn the_same_expression_uses_the_same_steps_every_time() {
    let (_, first) = evaluate("count_to(250) + double(7)", 100_000);
    for _ in 0..3 {
        let (value, used) = evaluate("count_to(250) + double(7)", 100_000);
        assert_eq!(value.unwrap(), Value::Int(264));
        assert_eq!(used, first);
    }
    // The budget decides at an exact step: one fewer than needed stops it.
    assert!(evaluate("count_to(250) + double(7)", first).0.is_ok());
    assert!(matches!(evaluate("count_to(250) + double(7)", first - 1).0.unwrap_err().kind, InterpErrorKind::StepLimit));
}

/// A run of a program has no budget: nothing is counted and nothing
/// stops it.
#[tokio::test]
async fn a_run_has_no_step_limit() {
    let ir = ir_of(&format!("{CALCS}\nagent main() -> Int:\n    return count_to(200000)\n"));
    let value = run_agent(&ir, "main", vec![], &empty_runtime()).await.unwrap();
    assert_eq!(value, Value::Int(200_000));
}

/// It may be called where the compiler is: inside an async runtime, on a
/// thread with an ordinary stack.
#[tokio::test]
async fn it_runs_from_inside_an_async_runtime() {
    let (value, _) = evaluate("deep(150)", 1_000_000);
    assert_eq!(value.unwrap(), Value::Int(150));
}
