//! Binary and unary operator lowering — strict and wrapping
//! arithmetic, comparison, the `Int` / `Float` arithmetic
//! promotion rule shared with the interpreter, plus the
//! short-circuit lowering for `and` / `or` and unary `-` / `!`.
//!
//! Strict ops trap on `Int` overflow / div-zero (via
//! `with_overflow_trap` from `expr::overflow`). Wrapping ops
//! follow Rust's `wrapping_*` semantics. A `Float` operation gives the
//! IEEE answer when it is a finite number and stops otherwise, naming the
//! operation and its values, as the interpreter does.

use super::*;

/// Strict (eager) binary operator lowering: arithmetic and comparison
/// for both `Int` and `Float`. Mixed `Int + Float` operands are
/// promoted to `F64` first (matches the interpreter's widening rule).
/// `Int` arithmetic traps on overflow / div-zero; `Float` arithmetic
/// stops on an answer that is not a finite number.
pub fn lower_binop_strict(
    builder: &mut FunctionBuilder,
    op: BinaryOp,
    l: ClValue,
    r: ClValue,
    span: Span,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
) -> Result<ClValue, CodegenError> {
    // Promote mixed Int + Float operands to F64 — same widening the
    // interpreter applies in `eval_arithmetic`.
    let (l, r, dom) = promote_arith(builder, l, r, span)?;

    match (op, dom) {
        // ---- Int arithmetic, overflow-trapping ------------------------
        (BinaryOp::Add, ArithDomain::Int) => {
            with_overflow_trap(builder, l, r, module, runtime, span, |b| {
                b.ins().sadd_overflow(l, r)
            })
        }
        (BinaryOp::Sub, ArithDomain::Int) => {
            with_overflow_trap(builder, l, r, module, runtime, span, |b| {
                b.ins().ssub_overflow(l, r)
            })
        }
        (BinaryOp::Mul, ArithDomain::Int) => {
            with_overflow_trap(builder, l, r, module, runtime, span, |b| {
                b.ins().smul_overflow(l, r)
            })
        }
        (BinaryOp::Div, ArithDomain::Int) => {
            let zero = builder.ins().icmp_imm(IntCC::Equal, r, 0);
            let min = builder.ins().icmp_imm(IntCC::Equal, l, i64::MIN);
            let minus_one = builder.ins().icmp_imm(IntCC::Equal, r, -1);
            let overflow = builder.ins().band(min, minus_one);
            let invalid = builder.ins().bor(zero, overflow);
            // A held failure goes on to the unwind, so divide by 1 rather
            // than let the hardware fault on the invalid divisor.
            // Kind 2 is a zero divisor; kind 1 is the overflow of the
            // smallest Int divided by -1.
            let by_zero = builder.ins().iconst(I64, 2);
            let overflowed = builder.ins().iconst(I64, 1);
            let kind = builder.ins().select(zero, by_zero, overflowed);
            let r = if trap_if_kind(builder, invalid, kind, module, runtime, span) {
                let one = builder.ins().iconst(I64, 1);
                builder.ins().select(invalid, one, r)
            } else {
                r
            };
            Ok(builder.ins().sdiv(l, r))
        }
        (BinaryOp::Mod, ArithDomain::Int) => {
            let zero = builder.ins().icmp_imm(IntCC::Equal, r, 0);
            let r = if trap_if(builder, zero, 3, module, runtime, span) {
                let one = builder.ins().iconst(I64, 1);
                builder.ins().select(zero, one, r)
            } else {
                r
            };
            Ok(builder.ins().srem(l, r))
        }

        // ---- Float arithmetic: the IEEE answer, checked finite ----------
        (BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div | BinaryOp::Mod, ArithDomain::Float) => {
            let answer = match op {
                BinaryOp::Add => builder.ins().fadd(l, r),
                BinaryOp::Sub => builder.ins().fsub(l, r),
                BinaryOp::Mul => builder.ins().fmul(l, r),
                BinaryOp::Div => builder.ins().fdiv(l, r),
                _ => {
                    // Cranelift has no `frem`, and `a - trunc(a / b) * b`
                    // rounds the quotient first (it gave `0.0` for
                    // `1e17 % 3.0`), so call the runtime's exact remainder.
                    let rem = module.declare_func_in_func(runtime.float_rem, builder.func);
                    let call = builder.ins().call(rem, &[l, r]);
                    builder.inst_results(call)[0]
                }
            };
            record_float_answer(builder, op, l, r, answer, module, runtime, span);
            Ok(answer)
        }

        // ---- Comparisons -----------------------------------------------
        (BinaryOp::Eq, ArithDomain::Int) => Ok(builder.ins().icmp(IntCC::Equal, l, r)),
        (BinaryOp::NotEq, ArithDomain::Int) => Ok(builder.ins().icmp(IntCC::NotEqual, l, r)),
        (BinaryOp::Lt, ArithDomain::Int) => Ok(builder.ins().icmp(IntCC::SignedLessThan, l, r)),
        (BinaryOp::LtEq, ArithDomain::Int) => {
            Ok(builder.ins().icmp(IntCC::SignedLessThanOrEqual, l, r))
        }
        (BinaryOp::Gt, ArithDomain::Int) => Ok(builder.ins().icmp(IntCC::SignedGreaterThan, l, r)),
        (BinaryOp::GtEq, ArithDomain::Int) => {
            Ok(builder.ins().icmp(IntCC::SignedGreaterThanOrEqual, l, r))
        }
        // Float comparisons: IEEE-correct NaN handling. Rust's `==`
        // returns false when either side is NaN; `!=` returns true.
        // FloatCC::Equal matches `==`; UnorderedOrNotEqual matches `!=`.
        // The ordered LessThan / LessThanOrEqual / GreaterThan /
        // GreaterThanOrEqual variants all return false on NaN, matching
        // Rust's lt/le/gt/ge.
        (BinaryOp::Eq, ArithDomain::Float) => Ok(builder.ins().fcmp(FloatCC::Equal, l, r)),
        (BinaryOp::NotEq, ArithDomain::Float) => Ok(builder.ins().fcmp(FloatCC::NotEqual, l, r)),
        (BinaryOp::Lt, ArithDomain::Float) => Ok(builder.ins().fcmp(FloatCC::LessThan, l, r)),
        (BinaryOp::LtEq, ArithDomain::Float) => {
            Ok(builder.ins().fcmp(FloatCC::LessThanOrEqual, l, r))
        }
        (BinaryOp::Gt, ArithDomain::Float) => Ok(builder.ins().fcmp(FloatCC::GreaterThan, l, r)),
        (BinaryOp::GtEq, ArithDomain::Float) => {
            Ok(builder.ins().fcmp(FloatCC::GreaterThanOrEqual, l, r))
        }

        (BinaryOp::And | BinaryOp::Or, _) => {
            let _ = span;
            unreachable!("and/or is short-circuited upstream and never reaches lower_binop_strict")
        }
    }
}

pub fn lower_binop_wrapping(
    builder: &mut FunctionBuilder,
    op: BinaryOp,
    l: ClValue,
    r: ClValue,
    span: Span,
) -> Result<ClValue, CodegenError> {
    match op {
        BinaryOp::Add => Ok(builder.ins().iadd(l, r)),
        BinaryOp::Sub => Ok(builder.ins().isub(l, r)),
        BinaryOp::Mul => Ok(builder.ins().imul(l, r)),
        _ => Err(CodegenError::cranelift(
            format!("unsupported wrapping binary op `{op:?}`"),
            span,
        )),
    }
}

/// Which arithmetic family this binop operates in after operand
/// promotion. `Bool == Bool` lands in `Int` because `I8` is integer
/// from Cranelift's perspective.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ArithDomain {
    Int,
    Float,
}

/// Layout (single allocation):
/// ```text
///   offset 0:  refcount (8) = i64::MIN  (immortal sentinel)
///   offset 8:  reserved (8) = 0
///   offset 16: bytes_ptr (8) = self + 32 (relocated)
///   offset 24: length (8)
///   offset 32: bytes (length bytes)
/// ```
/// The compiled value is `symbol_value(self) + 16`, pointing at the
/// descriptor (matching what `corvid_alloc` returns for heap strings).

/// Implicit-promote mixed `Int + Float` operands to `Float`. Same rule
/// as the interpreter's `eval_arithmetic`. Returns the (possibly
/// promoted) operands and the resulting arithmetic domain.
fn promote_arith(
    builder: &mut FunctionBuilder,
    l: ClValue,
    r: ClValue,
    span: Span,
) -> Result<(ClValue, ClValue, ArithDomain), CodegenError> {
    let lt = builder.func.dfg.value_type(l);
    let rt = builder.func.dfg.value_type(r);
    if lt == F64 && rt == F64 {
        return Ok((l, r, ArithDomain::Float));
    }
    if lt == I64 && rt == I64 {
        return Ok((l, r, ArithDomain::Int));
    }
    // Bool == Bool is Int domain — both sides are I8.
    if lt == I8 && rt == I8 {
        return Ok((l, r, ArithDomain::Int));
    }
    if lt == I64 && rt == F64 {
        let l_promoted = builder.ins().fcvt_from_sint(F64, l);
        return Ok((l_promoted, r, ArithDomain::Float));
    }
    if lt == F64 && rt == I64 {
        let r_promoted = builder.ins().fcvt_from_sint(F64, r);
        return Ok((l, r_promoted, ArithDomain::Float));
    }
    Err(CodegenError::cranelift(
        format!(
            "unsupported operand width combination for binop: {lt:?} and {rt:?} — typecheck should have caught this"
        ),
        span,
    ))
}

/// Lower unary operators.
///
/// - `Not` flips a Bool via `icmp_eq(v, 0)` — 0→1, 1→0 — and produces `I8`.
/// - `Neg` on `Int` is `0 - x` with overflow trap, matching the
///   interpreter's `checked_neg` semantics for `i64::MIN`.
pub fn lower_unop(
    builder: &mut FunctionBuilder,
    op: UnaryOp,
    v: ClValue,
    span: Span,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
) -> Result<ClValue, CodegenError> {
    let vt = builder.func.dfg.value_type(v);
    match op {
        UnaryOp::Not => {
            let zero = builder.ins().iconst(I8, 0);
            Ok(builder.ins().icmp(IntCC::Equal, v, zero))
        }
        UnaryOp::Neg if vt == F64 => {
            // Float negation is IEEE — flips the sign bit, no trap. NaN
            // negation produces NaN with the sign flipped, also fine.
            Ok(builder.ins().fneg(v))
        }
        UnaryOp::Neg if vt == I64 => {
            // Int `-x` ≡ `0 - x`, trap on overflow (only at i64::MIN).
            let zero = builder.ins().iconst(I64, 0);
            with_overflow_trap(builder, zero, v, module, runtime, span, |b| {
                b.ins().ssub_overflow(zero, v)
            })
        }
        // Elided at IR lowering (numeric identity).
        UnaryOp::Pos => Ok(v),
        UnaryOp::Neg => Err(CodegenError::cranelift(
            format!("unary `-` applied to value of width {vt:?} — typecheck should have caught this"),
            span,
        )),
    }
}

pub fn lower_unop_wrapping(
    builder: &mut FunctionBuilder,
    op: UnaryOp,
    v: ClValue,
    span: Span,
) -> Result<ClValue, CodegenError> {
    match op {
        UnaryOp::Neg => {
            let zero = builder.ins().iconst(I64, 0);
            Ok(builder.ins().isub(zero, v))
        }
        UnaryOp::Pos => Ok(v),
        UnaryOp::Not => Err(CodegenError::cranelift(
            "`not` has no wrapping arithmetic form",
            span,
        )),
    }
}

/// Short-circuit `and`/`or`.
///
/// Implementation: evaluate the left operand; branch on it. The "short
/// path" skips the right operand entirely and jumps to the merge block
/// with a constant (0 for `and`, 1 for `or`). The "evaluate path"
/// executes the right operand and forwards its value. Merge block
/// receives an `I8` block parameter carrying the chosen result.
pub fn lower_short_circuit(
    builder: &mut FunctionBuilder,
    op: BinaryOp,
    left: &IrExpr,
    right: &IrExpr,
    current_return_ty: &Type,
    env: &HashMap<LocalId, (Variable, clir::Type)>,
    func_ids_by_def: &HashMap<DefId, FuncId>,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
) -> Result<ClValue, CodegenError> {
    let l = lower_expr(
        builder,
        left,
        current_return_ty,
        env,
        func_ids_by_def,
        module,
        runtime,
    )?;

    let right_block = builder.create_block();
    let merge_block = builder.create_block();
    let result = builder.append_block_param(merge_block, I8);

    let skipped = builder.create_block();
    match op {
        BinaryOp::And => builder.ins().brif(l, right_block, &[], skipped, &[]),
        BinaryOp::Or => builder.ins().brif(l, skipped, &[], right_block, &[]),
        _ => unreachable!("lower_short_circuit only handles And/Or"),
    };
    builder.switch_to_block(skipped);
    builder.seal_block(skipped);
    // The ownership pass reserves each consuming use before the condition.
    // Match arms retain at each executed read and have no reservation to retire.
    if !runtime.in_match_operand.get() {
        for read in crate::dataflow::collect_reads(right, true) {
            if read.kind == crate::dataflow::ReadKind::Owned {
                if let Some((var, _)) = env.get(&read.local_id) {
                    let value = builder.use_var(*var);
                    emit_release(builder, module, runtime, value);
                }
            }
        }
    }
    builder.ins().jump(merge_block, &[l.into()]);

    builder.switch_to_block(right_block);
    builder.seal_block(right_block);
    let r = lower_expr(
        builder,
        right,
        current_return_ty,
        env,
        func_ids_by_def,
        module,
        runtime,
    )?;
    builder.ins().jump(merge_block, &[r.into()]);

    builder.switch_to_block(merge_block);
    builder.seal_block(merge_block);
    Ok(result)
}
