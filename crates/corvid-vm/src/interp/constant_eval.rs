//! Evaluating one expression of a program with a step budget, for the
//! compiler (calcs at compile time; `docs/proposals/calcs-at-compile-time.md`).
//!
//! The compiler finds an expression made only of constants and calls to
//! calcs, and asks what it does. This runs it on the interpreter that
//! would run it in the program, so the answer is the program's own: the
//! same checked arithmetic, refinements and builtin methods. The budget
//! is what lets the compiler ask about a calc that loops.
//!
//! Nothing here decides what is constant, or that a calc is pure: the
//! caller chooses the expression, and passes a runtime with nothing
//! attached, so an expression that did reach a tool or a model would
//! fail by name instead of calling it.

use super::Interpreter;
use crate::errors::{InterpError, InterpErrorKind};
use crate::value::Value;
use corvid_ir::{IrExpr, IrFile};
use corvid_runtime::Runtime;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

/// The stack an evaluation runs on. Each nested call nests the
/// interpreter's own frames, which are large in an unoptimized build, so
/// the evaluation gets a thread of its own, sized for
/// [`BUDGETED_CALL_DEPTH`](super::BUDGETED_CALL_DEPTH) calls with room to
/// spare, whatever thread the compiler happens to be on. The memory is
/// reserved, and used only as deep as the evaluation goes.
const EVALUATION_STACK: usize = 512 * 1024 * 1024;

/// What `expr` gives, evaluating at most `steps` expressions, and how
/// many steps it used. An evaluation that needs more, or nests calls
/// deeper than the limit, ends with [`InterpErrorKind::StepLimit`], which
/// says nothing about the program: it is not known here. Any other error
/// is what the expression does every time it runs.
///
/// Steps and depth are counted, not timed, so the same source gives the
/// same answer on every machine.
///
/// It blocks until the evaluation ends, on a thread of its own, so it
/// may be called from inside an async runtime or outside one.
pub fn evaluate_constant(ir: &IrFile, expr: &IrExpr, runtime: &Runtime, steps: u64) -> (Result<Value, InterpError>, u64) {
    let cannot_start = |why: String| (Err(InterpError::new(InterpErrorKind::Other(format!("the constant evaluation could not start: {why}")), expr.span)), 0);
    std::thread::scope(|scope| {
        let evaluation = std::thread::Builder::new().name("corvid-constant-evaluation".into()).stack_size(EVALUATION_STACK).spawn_scoped(scope, || {
            let executor = tokio::runtime::Builder::new_current_thread().build().map_err(|e| e.to_string())?;
            Ok::<_, String>(executor.block_on(evaluate(ir, expr, runtime, steps)))
        });
        match evaluation.map(|thread| thread.join()) {
            Ok(Ok(Ok(outcome))) => outcome,
            Ok(Ok(Err(why))) => cannot_start(why),
            Ok(Err(_)) => cannot_start("it stopped unexpectedly".into()),
            Err(e) => cannot_start(e.to_string()),
        }
    })
}

async fn evaluate(ir: &IrFile, expr: &IrExpr, runtime: &Runtime, steps: u64) -> (Result<Value, InterpError>, u64) {
    let budget = Arc::new(AtomicU64::new(steps));
    let mut interp = Interpreter::new(ir, runtime);
    interp.step_budget = Some(Arc::clone(&budget));
    // A `?` at the top of the expression hands back the value it would
    // return from the enclosing body; either way it is the value.
    let outcome = interp.eval_expr(expr).await.map(|flow| flow.into_value().unwrap_or_else(|propagated| propagated));
    (outcome, steps - budget.load(Ordering::Relaxed))
}
