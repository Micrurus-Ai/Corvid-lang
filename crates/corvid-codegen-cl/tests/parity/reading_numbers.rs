//! Reading a number from text, in native code: `parse_float` and
//! `parse_int`. Both engines call one reader (`corvid_runtime::string`),
//! and each program runs on both, so the texts each accepts and the error
//! each gives are compared.

use super::assert_parity_bool;

/// The texts read as a `Float`, written back so every digit is compared.
/// Text never reads as NaN, an infinity, or zero from a number that is
/// not zero: `parse_float` reads through `number_text::float`, the reading
/// a query and a form use, so each of those falls back to `99.0` here
/// (docs/proposals/text-never-reads-as-nan-or-infinity.md). A leading `+`
/// is a number.
#[test]
fn parse_float_reads_the_same_numbers() {
    assert_parity_bool(
        r#"agent main() -> Bool:
    texts = [" 2.5 ", "1e3", "  -1e3 ", ".5", "7", "1.", "inf", "-inf", "-0.0", "0.1", "nan", "1e400", "1e-500", "Infinity", "+INF", "-nan", "+5", " +2.5 "]
    written = ""
    for text in texts:
        written = written + text.parse_float().unwrap_or(99.0).to_string() + " "
    return written == "2.5 1000.0 -1000.0 0.5 7.0 1.0 99.0 99.0 -0.0 0.1 99.0 99.0 99.0 99.0 99.0 99.0 5.0 2.5 "
"#,
        true,
    );
}

/// A text that is not a number is an `Err` with the same sentence on both.
#[test]
fn parse_float_says_the_same_error() {
    assert_parity_bool(
        "agent main() -> Bool:\n    bad = \"2,5\"\n    empty = \"\"\n    said = match bad.parse_float():\n        Ok(n) -> \"read\"\n        Err(e) -> e\n    return said == \"not a number: `2,5`\" and empty.parse_float().is_err() and \"abc\".parse_float().is_err() and \"1.5\".parse_float().is_ok()\n",
        true,
    );
}

/// NaN and the infinities are told they are not numbers, as `abc` is; a
/// number too large or too near zero is told what to write, in the
/// sentence a query's or a form's `Float` is told.
#[test]
fn parse_float_refuses_nan_infinities_and_numbers_it_cannot_hold() {
    assert_parity_bool(
        r#"agent said(text: String) -> String:
    return match text.parse_float():
        Ok(n) -> "read"
        Err(e) -> e

agent main() -> Bool:
    nan = said("nan") == "not a number: `nan`"
    inf = said(" -Infinity ") == "not a number: ` -Infinity `"
    large = said("1e400") == "too large for a Float: `1e400`. Write a number between -1.7976931348623157e308 and 1.7976931348623157e308."
    near = said("1e-500") == "too near zero for a Float: `1e-500`. Write 0, or a number no nearer to zero than 5e-324."
    return nan and inf and large and near
"#,
        true,
    );
}

/// `parse_int` reads through the same module, with its own sentence.
#[test]
fn parse_int_reads_through_the_same_reader() {
    assert_parity_bool(
        "agent main() -> Bool:\n    said = match \"2.5\".parse_int():\n        Ok(n) -> \"read\"\n        Err(e) -> e\n    return said == \"not an integer: `2.5`\" and \" 42 \".parse_int().unwrap_or(0) == 42\n",
        true,
    );
}
