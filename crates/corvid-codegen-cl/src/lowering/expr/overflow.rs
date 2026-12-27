//! Overflow / divide-by-zero trap synthesis.
//!
//! `with_overflow_trap` wraps a Cranelift overflow-producing
//! arithmetic op (`sadd_overflow`, `ssub_overflow`,
//! `smul_overflow`) and conditionally jumps to a runtime overflow
//! handler when the flag is set, then traps with
//! `INTEGER_OVERFLOW`. `trap_if` routes invalid integer division and
//! remainder operands through the same handler. Both keep the happy-path block flat so calling
//! sites get a plain `ClValue` back.

use super::*;

pub(super) fn convert_number(
    builder: &mut FunctionBuilder, module: &mut ObjectModule, runtime: &RuntimeFuncs,
    kind: corvid_types::BuiltinMethodKind, input: ClValue, span: Span,
) -> Result<ClValue, CodegenError> {
    let held = runtime.arith_held.replace(false);
    use corvid_types::BuiltinMethodKind::*;
    let rounded = match kind {
        IntToFloat => return Ok(builder.ins().fcvt_from_sint(F64, input)),
        FloatToIntTruncated => input,
        FloatFloor => builder.ins().floor(input),
        FloatCeil => builder.ins().ceil(input),
        FloatRound => {
            // Comparing the fraction first preserves the float immediately below 0.5.
            let whole = builder.ins().trunc(input);
            let remainder = builder.ins().fsub(input, whole);
            let magnitude = builder.ins().fabs(remainder);
            let half = builder.ins().f64const(0.5);
            let adjust = builder.ins().fcmp(FloatCC::GreaterThanOrEqual, magnitude, half);
            let one = builder.ins().f64const(1.0);
            let step = builder.ins().fcopysign(one, input);
            let next = builder.ins().fadd(whole, step);
            builder.ins().select(adjust, next, whole)
        }
        _ => unreachable!(),
    };
    // 2^63 is representable as a Float, while i64::MAX rounds up to it.
    // Ordered bounds reject NaN and both infinities as well.
    let min = builder.ins().f64const(i64::MIN as f64);
    let end = builder.ins().f64const(-(i64::MIN as f64));
    let above_min = builder.ins().fcmp(FloatCC::GreaterThanOrEqual, rounded, min);
    let below_end = builder.ins().fcmp(FloatCC::LessThan, rounded, end);
    let valid = builder.ins().band(above_min, below_end);
    let success = builder.create_block();
    let failure = builder.create_block();
    builder.ins().brif(valid, success, &[], failure, &[]);
    builder.switch_to_block(failure);
    builder.seal_block(failure);
    // The failure names the call and the value it was made on, in the
    // interpreter's words (`number_methods::float_to_int_failure`).
    let method = match kind {
        FloatToIntTruncated => corvid_runtime::number_methods::FloatToInt::Truncated,
        FloatFloor => corvid_runtime::number_methods::FloatToInt::Floor,
        FloatCeil => corvid_runtime::number_methods::FloatToInt::Ceil,
        FloatRound => corvid_runtime::number_methods::FloatToInt::Round,
        _ => unreachable!(),
    };
    let failed = module.declare_func_in_func(runtime.float_to_int_failed, builder.func);
    let method = builder.ins().iconst(I64, method.code());
    let line = source_line(builder, span, runtime);
    let held_flag = builder.ins().iconst(I64, i64::from(held));
    builder.ins().call(failed, &[method, input, line, held_flag]);
    if held {
        // A conversion the expansion hoisted in a library (library failures
        // LF-3c): the failure is held and 0.0 converted instead, since the
        // conversion itself traps on a value outside Int range; the slot
        // test after the statement unwinds before the result is used.
        builder.ins().jump(success, &[]);
        builder.switch_to_block(success);
        builder.seal_block(success);
        let zero = builder.ins().f64const(0.0);
        let safe = builder.ins().select(valid, rounded, zero);
        return Ok(builder.ins().fcvt_to_sint(I64, safe));
    }
    builder.ins().trap(cranelift_codegen::ir::TrapCode::INTEGER_OVERFLOW);
    builder.switch_to_block(success);
    builder.seal_block(success);
    Ok(builder.ins().fcvt_to_sint(I64, rounded))
}

/// Run an overflow-producing Cranelift op, branch to an overflow handler
/// block on the flag, and return the sum/diff/product value. In a library,
/// an operation the expansion hoisted holds the failure and goes on instead
/// of trapping; the slot test after it unwinds before the value is used
/// (library failures LF-3).
pub fn with_overflow_trap<F>(
    builder: &mut FunctionBuilder,
    _l: ClValue,
    _r: ClValue,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    span: Span,
    op: F,
) -> Result<ClValue, CodegenError>
where
    F: FnOnce(&mut FunctionBuilder) -> (ClValue, ClValue),
{
    let (result, overflow) = op(builder);
    let kind = builder.ins().iconst(I64, 1);
    fail_if(builder, overflow, kind, module, runtime, span);
    Ok(result)
}

/// After a `Float` operation: its answer must be a finite number. Inside a
/// tree of `Float` arithmetic over literals and locals, `a - a` is added
/// to the tree's running sum and nothing else is kept: the root tests the
/// sum once, and only if it fails works the tree out again, testing each
/// operation (`lower_float_tree_test`). Anywhere else the answer is tested
/// now.
#[allow(clippy::too_many_arguments)]
pub fn record_float_answer(
    builder: &mut FunctionBuilder,
    op: BinaryOp,
    left: ClValue,
    right: ClValue,
    answer: ClValue,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    span: Span,
) {
    let in_tree = runtime.float_tree_sum.borrow().is_some();
    if in_tree {
        let difference = builder.ins().fsub(answer, answer);
        let mut slot = runtime.float_tree_sum.borrow_mut();
        let sum = match slot.take().flatten() {
            None => difference,
            Some(total) => builder.ins().fadd(total, difference),
        };
        *slot = Some(Some(sum));
        return;
    }
    let pending = PendingFloat { op, left, right, answer, span, held: runtime.arith_held.replace(false) };
    flush_float_checks(builder, vec![pending], module, runtime);
}

/// Test the answers of `pending`, in the order they ran, with one branch:
/// `a - a` is `0.0` for a finite `a` and NaN for NaN or an infinity, so the
/// sum of those differences is NaN exactly when one answer is not finite.
/// Only then, on a cold path, find the first such operation and call
/// `corvid_float_arith_failed(op, left, right, line, held)` for it, which
/// says the interpreter's sentence and stops, or, for an operation the
/// expansion hoisted in a library, holds it so the slot test after the
/// statement unwinds before the answer is read. Everything the call needs
/// is set up on the cold path.
pub fn flush_float_checks(builder: &mut FunctionBuilder, pending: Vec<PendingFloat>, module: &mut ObjectModule, runtime: &RuntimeFuncs) {
    let mut sum: Option<ClValue> = None;
    for item in &pending {
        let difference = builder.ins().fsub(item.answer, item.answer);
        sum = Some(match sum {
            None => difference,
            Some(total) => builder.ins().fadd(total, difference),
        });
    }
    let Some(sum) = sum else { return };
    let not_finite = builder.ins().fcmp(FloatCC::Unordered, sum, sum);
    let failure = builder.create_block();
    let success = builder.create_block();
    builder.ins().brif(not_finite, failure, &[], success, &[]);
    builder.set_cold_block(failure);
    builder.switch_to_block(failure);
    builder.seal_block(failure);
    let failed = module.declare_func_in_func(runtime.float_arith_failed, builder.func);
    for item in &pending {
        let magnitude = builder.ins().fabs(item.answer);
        let infinity = builder.ins().f64const(f64::INFINITY);
        let finite = builder.ins().fcmp(FloatCC::LessThan, magnitude, infinity);
        let report = builder.create_block();
        let next = builder.create_block();
        builder.set_cold_block(report);
        builder.set_cold_block(next);
        builder.ins().brif(finite, next, &[], report, &[]);
        builder.switch_to_block(report);
        builder.seal_block(report);
        let line = if runtime.line_known.get() { corvid_ir::line_of(&runtime.line_starts, item.span.start) } else { 0 };
        let code = builder.ins().iconst(I64, corvid_ast::float_arith::op_code(item.op));
        let line = builder.ins().iconst(I64, i64::from(line));
        let held = builder.ins().iconst(I64, i64::from(item.held));
        builder.ins().call(failed, &[code, item.left, item.right, line, held]);
        if item.held {
            // A held failure returns, and the slot test after the
            // statement unwinds before the answer is read.
            builder.ins().jump(success, &[]);
        } else {
            // The call stops the program and never returns. Saying so
            // keeps every value the code after the test uses from being
            // live across the call, which would push it out of registers
            // on the hot path too.
            builder.ins().trap(cranelift_codegen::ir::TrapCode::INTEGER_OVERFLOW);
        }
        builder.switch_to_block(next);
        builder.seal_block(next);
    }
    // Not reached: the sum said one answer is not finite.
    builder.ins().jump(success, &[]);
    builder.switch_to_block(success);
    builder.seal_block(success);
}

/// Stop the program for a failure of `kind` at `span`: call
/// `corvid_runtime_fail(kind, line)`, which prints the cause and the
/// line and exits. The line is 0, and left out of the message, when the
/// agent's source is not the root file or no source was given.
/// The source line of `span` as a value for a failure entry, or 0 when the
/// line is not known.
fn source_line(builder: &mut FunctionBuilder, span: Span, runtime: &RuntimeFuncs) -> ClValue {
    let line = if runtime.line_known.get() { corvid_ir::line_of(&runtime.line_starts, span.start) } else { 0 };
    builder.ins().iconst(I64, i64::from(line))
}

fn stop(builder: &mut FunctionBuilder, kind: ClValue, span: Span, module: &mut ObjectModule, runtime: &RuntimeFuncs) {
    let callee_ref = module.declare_func_in_func(runtime.overflow, builder.func);
    let line = source_line(builder, span, runtime);
    builder.ins().call(callee_ref, &[kind, line]);
    builder.ins().trap(cranelift_codegen::ir::TrapCode::INTEGER_OVERFLOW);
}

/// Stop the program when `invalid`, or, for a hoisted operation in a
/// library, hold the failure of kind `kind` and go on. Returns whether it
/// holds, so the caller can keep the operation itself from faulting.
pub fn trap_if(
    builder: &mut FunctionBuilder,
    invalid: ClValue,
    kind: i64,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    span: Span,
) -> bool {
    let kind = builder.ins().iconst(I64, kind);
    fail_if(builder, invalid, kind, module, runtime, span)
}

/// [`trap_if`] for a failure whose kind is known only when the program
/// runs: a division fails by a zero divisor or by overflowing, and the
/// message names the one that happened.
pub fn trap_if_kind(
    builder: &mut FunctionBuilder,
    invalid: ClValue,
    kind: ClValue,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    span: Span,
) -> bool {
    fail_if(builder, invalid, kind, module, runtime, span)
}

fn fail_if(
    builder: &mut FunctionBuilder,
    invalid: ClValue,
    kind: ClValue,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    span: Span,
) -> bool {
    let held = runtime.arith_held.replace(false);
    let fail_block = builder.create_block();
    let cont_block = builder.create_block();
    builder
        .ins()
        .brif(invalid, fail_block, &[], cont_block, &[]);
    builder.switch_to_block(fail_block);
    builder.seal_block(fail_block);
    if held {
        let failed = module.declare_func_in_func(runtime.library_arithmetic_failed, builder.func);
        let line = source_line(builder, span, runtime);
        builder.ins().call(failed, &[kind, line]);
        builder.ins().jump(cont_block, &[]);
    } else {
        stop(builder, kind, span, module, runtime);
    }
    builder.switch_to_block(cont_block);
    builder.seal_block(cont_block);
    held
}
