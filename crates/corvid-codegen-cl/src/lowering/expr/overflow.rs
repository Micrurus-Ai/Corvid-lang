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
    if held {
        // A conversion the expansion hoisted in a library (library failures
        // LF-3c): hold the failure and convert 0.0 instead, since the
        // conversion itself traps on a value outside Int range; the slot
        // test after the statement unwinds before the result is used.
        let failed = module.declare_func_in_func(runtime.library_arithmetic_failed, builder.func);
        let kind = builder.ins().iconst(I64, 4);
        builder.ins().call(failed, &[kind]);
        builder.ins().jump(success, &[]);
        builder.switch_to_block(success);
        builder.seal_block(success);
        let zero = builder.ins().f64const(0.0);
        let safe = builder.ins().select(valid, rounded, zero);
        return Ok(builder.ins().fcvt_to_sint(I64, safe));
    }
    let kind = builder.ins().iconst(I64, 4);
    stop(builder, kind, span, module, runtime);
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

/// After a `Float` operation: when `answer` is not a finite number, call
/// `corvid_float_arith_failed(op, left, right, line, held)`, which says the
/// interpreter's sentence and stops, or, for an operation the expansion
/// hoisted in a library, holds it; the slot test after the statement
/// unwinds before `answer` is read. One ordered compare: `|answer| < inf`
/// is false for NaN and for both infinities.
#[allow(clippy::too_many_arguments)]
pub fn check_float_answer(
    builder: &mut FunctionBuilder,
    op: BinaryOp,
    left: ClValue,
    right: ClValue,
    answer: ClValue,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    span: Span,
) {
    let held = runtime.arith_held.replace(false);
    let magnitude = builder.ins().fabs(answer);
    let infinity = builder.ins().f64const(f64::INFINITY);
    let finite = builder.ins().fcmp(FloatCC::LessThan, magnitude, infinity);
    let failure = builder.create_block();
    let success = builder.create_block();
    builder.ins().brif(finite, success, &[], failure, &[]);
    builder.set_cold_block(failure);
    builder.switch_to_block(failure);
    builder.seal_block(failure);
    let line = if runtime.line_known.get() { corvid_ir::line_of(&runtime.line_starts, span.start) } else { 0 };
    let failed = module.declare_func_in_func(runtime.float_arith_failed, builder.func);
    let code = builder.ins().iconst(I64, corvid_ast::float_arith::op_code(op));
    let line = builder.ins().iconst(I64, i64::from(line));
    let held = builder.ins().iconst(I64, i64::from(held));
    builder.ins().call(failed, &[code, left, right, line, held]);
    builder.ins().jump(success, &[]);
    builder.switch_to_block(success);
    builder.seal_block(success);
}

/// Stop the program for a failure of `kind` at `span`: call
/// `corvid_runtime_fail(kind, line)`, which prints the cause and the
/// line and exits. The line is 0, and left out of the message, when the
/// agent's source is not the root file or no source was given.
fn stop(builder: &mut FunctionBuilder, kind: ClValue, span: Span, module: &mut ObjectModule, runtime: &RuntimeFuncs) {
    let line = if runtime.line_known.get() { corvid_ir::line_of(&runtime.line_starts, span.start) } else { 0 };
    let callee_ref = module.declare_func_in_func(runtime.overflow, builder.func);
    let line = builder.ins().iconst(I64, i64::from(line));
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
        builder.ins().call(failed, &[kind]);
        builder.ins().jump(cont_block, &[]);
    } else {
        stop(builder, kind, span, module, runtime);
    }
    builder.switch_to_block(cont_block);
    builder.seal_block(cont_block);
    held
}
