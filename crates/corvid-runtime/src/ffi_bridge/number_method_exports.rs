//! The number methods a built program calls into the runtime for, by
//! [`crate::number_methods`], what the interpreter computes and says.

#[no_mangle]
pub extern "C" fn corvid_float_min(left: f64, right: f64) -> f64 {
    crate::number_methods::float_min(left, right)
}

#[no_mangle]
pub extern "C" fn corvid_float_max(left: f64, right: f64) -> f64 {
    crate::number_methods::float_max(left, right)
}

/// `a % b` on two `Float`s, the exact remainder the interpreter computes.
/// The code after the call checks the answer as it checks every `Float`
/// operation's.
#[no_mangle]
pub extern "C" fn corvid_float_rem(dividend: f64, divisor: f64) -> f64 {
    crate::number_methods::float_rem(dividend, divisor)
}

/// A `Float` operation in a built program whose answer was not a finite
/// number: say the interpreter's sentence for it
/// ([`corvid_ast::FloatArithFault::sentence`]) and the line, and stop. When
/// `held` is 1 the operation was hoisted in a library and the code tests
/// the slot next, so the failure is held for the host instead (library
/// failures LF-3), as an overflowing `Int` operation's is.
#[no_mangle]
pub extern "C" fn corvid_float_arith_failed(op: i64, left: f64, right: f64, line: i64, held: i64) {
    let Some(op) = corvid_ast::float_arith::op_of_code(op) else {
        failed(format!("Float arithmetic failed (operator {op})"), line)
    };
    let sentence = corvid_ast::FloatArithFault::of(op, left, right).sentence(op, left, right);
    if held == 1 {
        super::outage::hold_arithmetic_failure(&sentence);
        return;
    }
    failed(sentence, line)
}

/// What a number method that failed says in a built program: its sentence
/// from [`crate::number_methods`], then the line, as an overflowing `+`
/// says it. Held for the host inside a library call that tests next
/// (library failures LF-3c), when the call answers 0; a stop anywhere else.
fn failed(sentence: String, line: i64) -> ! {
    let message = if line > 0 { format!("{sentence}, at line {line}") } else { sentence };
    super::native_scalar::runtime_trap(&message)
}

fn held(sentence: &str, line: i64) -> bool {
    let message = if line > 0 { format!("{sentence}, at line {line}") } else { sentence.to_owned() };
    super::outage::hold_runtime_error(&message)
}

#[no_mangle]
pub extern "C" fn corvid_int_abs(n: i64, line: i64) -> i64 {
    match crate::number_methods::int_abs(n) {
        Ok(answer) => answer,
        Err(sentence) if held(&sentence, line) => 0,
        Err(sentence) => failed(sentence, line),
    }
}

#[no_mangle]
pub extern "C" fn corvid_int_pow(base: i64, exponent: i64, line: i64) -> i64 {
    match crate::number_methods::int_pow(base, exponent) {
        Ok(answer) => answer,
        Err(sentence) if held(&sentence, line) => 0,
        Err(sentence) => failed(sentence, line),
    }
}

#[no_mangle]
pub extern "C" fn corvid_float_pow(base: f64, exponent: f64, line: i64) -> f64 {
    match crate::number_methods::float_pow(base, exponent) {
        Ok(answer) => answer,
        Err(sentence) if held(&sentence, line) => 0.0,
        Err(sentence) => failed(sentence, line),
    }
}

#[no_mangle]
pub extern "C" fn corvid_float_sqrt(x: f64, line: i64) -> f64 {
    match crate::number_methods::float_sqrt(x) {
        Ok(answer) => answer,
        Err(sentence) if held(&sentence, line) => 0.0,
        Err(sentence) => failed(sentence, line),
    }
}
