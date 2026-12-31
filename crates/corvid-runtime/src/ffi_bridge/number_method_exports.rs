//! The number methods a built program calls into the runtime for, by
//! [`crate::number_methods`], what the interpreter computes and says.

#![deny(clippy::undocumented_unsafe_blocks)]

use super::stop_place::StopPlace;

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
/// failures), as an overflowing `Int` operation's is.
///
/// # Safety
/// `place` is 0 or a record code generation wrote (`StopPlace::at`).
#[no_mangle]
pub unsafe extern "C" fn corvid_float_arith_failed(op: i64, left: f64, right: f64, place: i64, held: i64) {
    // SAFETY: `place` is 0 or a record code generation wrote, as this
    // function requires.
    let place = unsafe { StopPlace::at(place) };
    let Some(op) = corvid_ast::float_arith::op_of_code(op) else {
        place.stop_arithmetic(&format!("Float arithmetic failed (operator {op})"))
    };
    let sentence = corvid_ast::FloatArithFault::of(op, left, right).sentence(op, left, right);
    if held == 1 {
        super::outage::hold_arithmetic_failure(&sentence, place);
        return;
    }
    place.stop_arithmetic(&sentence)
}

/// A `Float` in a built program that `to_int_truncated()`, `floor()`,
/// `ceil()` or `round()` (`method`, a
/// [`crate::number_methods::FloatToInt::code`]) cannot make an `Int`: say
/// the interpreter's sentence, naming the call and `value`, and the line,
/// and stop. When `held` is 1 the conversion was hoisted in a library and
/// the failure is held for the host instead, as an arithmetic failure is.
///
/// # Safety
/// `place` is 0 or a record code generation wrote (`StopPlace::at`).
#[no_mangle]
pub unsafe extern "C" fn corvid_float_to_int_failed(method: i64, value: f64, place: i64, held: i64) {
    use crate::number_methods::{float_to_int_failure, FloatToInt};
    // SAFETY: `place` is 0 or a record code generation wrote, as this
    // function requires.
    let place = unsafe { StopPlace::at(place) };
    let Some(method) = FloatToInt::of_code(method) else {
        place.stop_arithmetic(&format!("a Float cannot become an Int (method {method})"))
    };
    let sentence = float_to_int_failure(method, value);
    if held == 1 {
        super::outage::hold_arithmetic_failure(&sentence, place);
        return;
    }
    place.stop_arithmetic(&sentence)
}

/// A tree of `Float` arithmetic in a built program, tested once at its
/// root, had an answer that is not a finite number. `program` is the tree
/// in the order it runs, written `l<n>` for its `n`th leaf (read from
/// `leaves`) and `<operator>:<n>` for an operation, whose place is the
/// `n`th of `places` (a [`StopPlace`] record's address, or 0); it is
/// worked out again here with the interpreter's arithmetic, and the run
/// stops with the sentence for the first operation that fails, at its
/// place, as it would have had each been tested where it was made. The
/// code generator writes the program, the leaves and the places from the
/// same tree.
///
/// # Safety
/// `program` must be a live Corvid string, `leaves` must point at `count`
/// `f64`s, and `places` at one `i64` for each operation, each 0 or a
/// record code generation wrote.
#[no_mangle]
pub unsafe extern "C" fn corvid_float_tree_failed(program: crate::abi::CorvidString, leaves: *const f64, count: i64, places: *const i64) {
    // SAFETY: the caller promises `program` is a live Corvid string.
    let program = unsafe { super::strings::read_corvid_string(program) };
    // SAFETY: the caller promises `count` `f64`s at `leaves`, a stack slot
    // in its frame, so never null.
    let leaves = unsafe { std::slice::from_raw_parts(leaves, usize::try_from(count).unwrap_or(0)) };
    if let Some((sentence, operation)) = first_float_fault(&program, leaves) {
        // SAFETY: `operation` is an operation's index, which the code
        // generator wrote from the same tree as `places`, one `i64` each.
        let place = if places.is_null() || operation < 0 { 0 } else { unsafe { *places.add(operation as usize) } };
        // SAFETY: each of `places` is 0 or a record code generation wrote.
        unsafe { StopPlace::at(place) }.stop_arithmetic(&sentence)
    }
}

/// The sentence of the first operation of `program` (as
/// [`corvid_float_tree_failed`] reads it) whose answer is not a finite
/// number, with the number written after its operator, or `None` when
/// none fails.
fn first_float_fault(program: &str, leaves: &[f64]) -> Option<(String, i64)> {
    let mut stack: Vec<f64> = Vec::new();
    for token in program.split_whitespace() {
        if let Some(index) = token.strip_prefix('l') {
            stack.push(leaves.get(index.parse::<usize>().ok()?).copied()?);
            continue;
        }
        let (symbol, line) = token.split_once(':')?;
        let op = [corvid_ast::BinaryOp::Add, corvid_ast::BinaryOp::Sub, corvid_ast::BinaryOp::Mul, corvid_ast::BinaryOp::Div, corvid_ast::BinaryOp::Mod]
            .into_iter()
            .find(|op| corvid_ast::float_arith::symbol(*op) == symbol)?;
        let right = stack.pop()?;
        let left = stack.pop()?;
        match corvid_ast::checked_float_arith(op, left, right)? {
            Ok(answer) => stack.push(answer),
            Err(fault) => return Some((fault.sentence(op, left, right), line.parse().unwrap_or(-1))),
        }
    }
    None
}

#[cfg(test)]
mod tree_tests {
    use super::first_float_fault;

    #[test]
    fn the_first_operation_that_fails_is_named_in_the_order_the_tree_runs() {
        // a * b + c / d with only the division failing.
        assert_eq!(
            first_float_fault("l0 l1 *:3 l2 l3 /:3 +:3", &[2.0, 3.0, 1.0, 0.0]),
            Some(("division by zero: `1.0 / 0.0`".to_string(), 3))
        );
        // Both sides fail: the left one runs first.
        let said = first_float_fault("l0 l1 *:4 l2 l3 /:4 +:4", &[1e308, 10.0, 1.0, 0.0]).unwrap();
        assert!(said.0.starts_with("Float overflow: `1.0e308 * 10.0`"), "{said:?}");
        // An infinity made and then divided away is still found.
        assert_eq!(
            first_float_fault("l0 l1 l2 /:2 /:2", &[1.0, 1.0, 0.0]),
            Some(("division by zero: `1.0 / 0.0`".to_string(), 2))
        );
        assert_eq!(first_float_fault("l0 l1 +:1", &[1.0, 2.0]), None);
    }
}

/// What a number method that failed says in a built program: its sentence
/// from [`crate::number_methods`], at its place, as an overflowing `+`
/// says it. Held for the host inside a library call that tests next
/// (library failures), when the call answers 0; a stop anywhere else.
fn held(sentence: &str, place: &StopPlace) -> bool {
    super::outage::hold_arithmetic_error(&place.with_line(sentence), sentence)
}

/// `range(start, end)`'s count, before the list is built: a range more
/// than a list can hold stops the program with the sentence the
/// interpreter gives (`crate::list_size`), at its place.
///
/// # Safety
/// `place` is 0 or a record code generation wrote (`StopPlace::at`).
#[no_mangle]
pub unsafe extern "C" fn corvid_range_length(start: i64, end: i64, place: i64) -> i64 {
    // SAFETY: `place` is 0 or a record code generation wrote, as this
    // function requires.
    crate::list_size::range_length(start, end).unwrap_or_else(|sentence| unsafe { StopPlace::at(place) }.stop_arithmetic(&sentence))
}

/// `range(start, end)` a list could hold but memory could not supply:
/// called by `corvid_list_range` in the C runtime when the system refuses
/// the list's memory, it stops the program with the interpreter's sentence
/// (`crate::list_size::range_out_of_memory`), which the interpreter says
/// as it is, at its place.
///
/// # Safety
/// `place` is 0 or a record code generation wrote (`StopPlace::at`).
#[no_mangle]
pub unsafe extern "C" fn corvid_range_out_of_memory(start: i64, end: i64, place: i64) {
    let sentence = crate::list_size::range_out_of_memory(start, end);
    // SAFETY: `place` is 0 or a record code generation wrote, as this
    // function requires.
    unsafe { StopPlace::at(place) }.stop(&sentence, &sentence)
}

/// A number method's answer, or its failure held or stopped at `place`.
///
/// # Safety
/// `place` is 0 or a record code generation wrote (`StopPlace::at`).
unsafe fn answered<T: Default>(answer: Result<T, String>, place: i64) -> T {
    // SAFETY: `place` is 0 or a record code generation wrote, as this
    // function requires.
    let place = unsafe { StopPlace::at(place) };
    match answer {
        Ok(answer) => answer,
        Err(sentence) if held(&sentence, &place) => T::default(),
        Err(sentence) => place.stop_arithmetic(&sentence),
    }
}

/// # Safety
/// `place` is 0 or a record code generation wrote (`StopPlace::at`).
#[no_mangle]
pub unsafe extern "C" fn corvid_int_abs(n: i64, place: i64) -> i64 {
    // SAFETY: as this function requires.
    unsafe { answered(crate::number_methods::int_abs(n), place) }
}

/// # Safety
/// `place` is 0 or a record code generation wrote (`StopPlace::at`).
#[no_mangle]
pub unsafe extern "C" fn corvid_int_pow(base: i64, exponent: i64, place: i64) -> i64 {
    // SAFETY: as this function requires.
    unsafe { answered(crate::number_methods::int_pow(base, exponent), place) }
}

/// # Safety
/// `place` is 0 or a record code generation wrote (`StopPlace::at`).
#[no_mangle]
pub unsafe extern "C" fn corvid_float_pow(base: f64, exponent: f64, place: i64) -> f64 {
    // SAFETY: as this function requires.
    unsafe { answered(crate::number_methods::float_pow(base, exponent), place) }
}

/// # Safety
/// `place` is 0 or a record code generation wrote (`StopPlace::at`).
#[no_mangle]
pub unsafe extern "C" fn corvid_float_sqrt(x: f64, place: i64) -> f64 {
    // SAFETY: as this function requires.
    unsafe { answered(crate::number_methods::float_sqrt(x), place) }
}
