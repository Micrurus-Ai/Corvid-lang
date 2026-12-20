//! Reading a number from text, in native code: `parse_float` and
//! `parse_int`. Both engines call one reader (`corvid_runtime::string`),
//! and each program runs on both, so the texts each accepts and the error
//! each gives are compared.

use super::assert_parity_bool;

/// The texts read as a `Float`, written back so every digit is compared.
/// The shared reader accepts each of these, `nan` and `inf` included: the
/// rule is Rust's reading of an `f64`, decided once for both engines.
#[test]
fn parse_float_reads_the_same_numbers() {
    assert_parity_bool(
        "agent main() -> Bool:\n    texts = [\" 2.5 \", \"1e3\", \"  -1e3 \", \".5\", \"7\", \"1.\", \"inf\", \"-inf\", \"-0.0\", \"0.1\", \"nan\"]\n    written = \"\"\n    for text in texts:\n        written = written + text.parse_float().unwrap_or(99.0).to_string() + \" \"\n    return written == \"2.5 1000.0 -1000.0 0.5 7.0 1.0 inf -inf -0.0 0.1 NaN \"\n",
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

/// `parse_int` reads through the same module, with its own sentence.
#[test]
fn parse_int_reads_through_the_same_reader() {
    assert_parity_bool(
        "agent main() -> Bool:\n    said = match \"2.5\".parse_int():\n        Ok(n) -> \"read\"\n        Err(e) -> e\n    return said == \"not an integer: `2.5`\" and \" 42 \".parse_int().unwrap_or(0) == 42\n",
        true,
    );
}
