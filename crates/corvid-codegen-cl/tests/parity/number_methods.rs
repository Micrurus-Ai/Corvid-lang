//! The number methods that cannot fail, in native code: `min` and `max` on
//! an `Int`, and `abs`, `min`, `max` and `pow` on a `Float`. Each program
//! runs on both engines, and decimals are written out so every digit is
//! compared.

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
