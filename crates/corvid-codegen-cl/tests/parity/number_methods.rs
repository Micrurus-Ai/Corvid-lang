//! The number methods in native code: `abs`, `min`, `max` and `pow` on an
//! `Int` or a `Float`, and `sqrt`. Each program runs on both engines;
//! decimals are written out so every digit is compared, and each method
//! that can stop stops both engines with the same sentence.

use super::scalar_harness::assert_parity_stop;
use super::{assert_parity, assert_parity_bool};

#[test]
fn whole_number_min_and_max() {
    assert_parity(
        "agent main() -> Int:\n    a = -7\n    b = 12\n    return a.min(b) * 1000 + a.max(b) * 10 + b.min(b)\n",
        -6868,
    );
}

/// Every answer written out: a root by `pow`, a large power, negatives,
/// the two zeros and a power too large to hold.
#[test]
fn decimal_abs_min_max_and_pow_write_the_same_digits() {
    assert_parity_bool(
        "agent main() -> Bool:\n    x = -2.5\n    root = 2.0.pow(0.5)\n    big = 10.0.pow(400.0)\n    written = x.abs().to_string() + \" \" + x.min(1.25).to_string() + \" \" + x.max(1.25).to_string() + \" \" + root.to_string() + \" \" + 1.5.pow(3.0).to_string() + \" \" + (-0.0).abs().to_string() + \" \" + 0.0.min(-0.0).to_string() + \" \" + big.to_string()\n    return written == \"2.5 -2.5 1.25 1.4142135623730951 3.375 0.0 -0.0 inf\"\n",
        true,
    );
}

/// The answers of the methods that can stop, where they do not.
#[test]
fn whole_number_abs_and_pow_and_sqrt_answer_as_the_interpreter() {
    assert_parity_bool(
        "agent main() -> Bool:\n    n = -9\n    root = 2.25.sqrt()\n    return n.abs() == 9 and 3.pow(4) == 81 and (-2).pow(3) == -8 and 7.pow(0) == 1 and 2.pow(62) == 4611686018427387904 and root.to_string() == \"1.5\" and 0.0.sqrt().to_string() == \"0.0\"\n",
        true,
    );
}

/// Each stop, with the interpreter's sentence and its values.
#[test]
fn each_method_that_can_stop_stops_both_engines_with_one_sentence() {
    assert_parity_stop(
        "agent main() -> Int:\n    smallest = -9223372036854775807 - 1\n    return smallest.abs()\n",
        "abs() overflows on the minimum Int",
    );
    assert_parity_stop("agent main() -> Int:\n    k = 0 - 1\n    return 2.pow(k)\n", "pow() with a negative exponent — use to_float().pow(...) for roots");
    assert_parity_stop("agent main() -> Int:\n    base = 2\n    return base.pow(64)\n", "pow() overflows: 2^64 does not fit in Int");
    assert_parity_stop(
        "agent main() -> Float:\n    x = 0.0 - 4.0\n    return x.sqrt()\n",
        "sqrt() of a negative number (-4) — a silent NaN would poison downstream arithmetic",
    );
}
