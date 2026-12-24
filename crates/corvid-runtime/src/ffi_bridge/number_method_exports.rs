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

#[no_mangle]
pub extern "C" fn corvid_float_pow(base: f64, exponent: f64) -> f64 {
    crate::number_methods::float_pow(base, exponent)
}

/// `a % b` on two `Float`s, the exact remainder the interpreter computes.
#[no_mangle]
pub extern "C" fn corvid_float_rem(dividend: f64, divisor: f64) -> f64 {
    crate::number_methods::float_rem(dividend, divisor)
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

/// `range(start, end)`'s count, before the list is built: a range more
/// than a list can hold stops the program with the sentence the
/// interpreter gives (`crate::list_size`), then the line.
#[no_mangle]
pub extern "C" fn corvid_range_length(start: i64, end: i64, line: i64) -> i64 {
    crate::list_size::range_length(start, end).unwrap_or_else(|sentence| failed(sentence, line))
}

/// `range(start, end)` a list could hold but memory could not supply:
/// called by `corvid_list_range` in the C runtime when the system refuses
/// the list's memory, it stops the program with the interpreter's sentence
/// (`crate::list_size::range_out_of_memory`), then the line.
#[no_mangle]
pub extern "C" fn corvid_range_out_of_memory(start: i64, end: i64, line: i64) {
    failed(crate::list_size::range_out_of_memory(start, end), line)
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
pub extern "C" fn corvid_float_sqrt(x: f64, line: i64) -> f64 {
    match crate::number_methods::float_sqrt(x) {
        Ok(answer) => answer,
        Err(sentence) if held(&sentence, line) => 0.0,
        Err(sentence) => failed(sentence, line),
    }
}
