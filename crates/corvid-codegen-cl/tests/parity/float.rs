use super::assert_parity_bool;
use super::scalar_harness::{assert_parity_stop, assert_parity_text};

#[test]
fn float_addition_eq_check() {
    assert_parity_bool(
        "agent f() -> Bool:\n    return 1.5 + 2.5 == 4.0\n",
        true,
    );
}

#[test]
fn float_subtraction_and_multiplication() {
    assert_parity_bool(
        "agent f() -> Bool:\n    return (5.0 - 1.5) * 2.0 == 7.0\n",
        true,
    );
}

#[test]
fn float_division_exact() {
    assert_parity_bool(
        "agent f() -> Bool:\n    return 9.0 / 3.0 == 3.0\n",
        true,
    );
}

#[test]
fn mixed_int_float_promotes_to_float() {
    assert_parity_bool(
        "agent f() -> Bool:\n    return 3 + 0.5 == 3.5\n",
        true,
    );
    assert_parity_bool(
        "agent f() -> Bool:\n    return 0.5 + 3 == 3.5\n",
        true,
    );
}

#[test]
fn float_ordering() {
    assert_parity_bool("agent f() -> Bool:\n    return 1.5 < 2.0\n", true);
    assert_parity_bool("agent f() -> Bool:\n    return 2.0 <= 2.0\n", true);
    assert_parity_bool("agent f() -> Bool:\n    return 3.14 > 3.0\n", true);
    assert_parity_bool("agent f() -> Bool:\n    return 3.0 >= 3.0\n", true);
}

#[test]
fn float_unary_negation() {
    assert_parity_bool(
        "agent f() -> Bool:\n    return -2.5 == 0.0 - 2.5\n",
        true,
    );
}

/// Division by zero stops both tiers, as it does for an `Int`; it was an
/// infinity, and `0.0 / 0.0` a NaN that compared false with everything
/// (`docs/proposals/float-arithmetic-stops-on-nan-or-infinity.md`).
#[test]
fn float_division_by_zero_stops_both_tiers() {
    assert_parity_stop("agent f() -> Bool:\n    zero = 0.0\n    return 1.0 / zero > 1.0\n", "division by zero: `1.0 / 0.0`");
    assert_parity_stop("agent f() -> Bool:\n    zero = 0.0\n    return (zero / zero) != (zero / zero)\n", "division by zero: `0.0 / 0.0`");
}

#[test]
fn float_in_local_binding() {
    assert_parity_bool(
        "\
agent f() -> Bool:
    pi = 3.14
    tau = pi * 2.0
    return tau > 6.0
",
        true,
    );
}

/// A Float result prints as `corvid run` prints it on the interpreter,
/// always with its decimal point. Native code used `%.17g`, which printed
/// `0.1` as `0.10000000000000001`; both tiers once printed `2.0` as `2`.
#[test]
fn float_results_print_alike() {
    for (src, expected) in [
        ("agent f() -> Float:\n    return 0.1\n", "0.1"),
        ("agent f() -> Float:\n    return 2.0\n", "2.0"),
        ("agent f() -> Float:\n    return 0.1 + 0.2\n", "0.30000000000000004"),
        ("agent f() -> Float:\n    return 1.0 / 3.0\n", "0.3333333333333333"),
    ] {
        assert_eq!(assert_parity_text(src), expected, "{src}");
    }
}

/// `to_string()` on Int, Float and Bool compiles natively and writes the
/// interpreter's text: a Float always shows its decimal point.
#[test]
fn scalars_to_string_alike() {
    let text = assert_parity_text(
        "agent f() -> String:\n    return 0.1.to_string() + \" \" + 2.0.to_string() + \" \" + (0 - 7).to_string() + \" \" + true.to_string() + \" \" + (1 < 0).to_string() + \" \" + (-1.5).to_string()\n",
    );
    assert_eq!(text, "0.1 2.0 -7 true false -1.5");
}

/// An integer literal where a `Float` is meant is a `Float` on both
/// tiers: as a binding, an argument, a field and a list element. Native
/// code used to stop with a Cranelift verifier error, and the interpreter
/// kept an `Int` that `to_string()` then refused.
#[test]
fn integer_literals_in_float_slots_are_floats_on_both_tiers() {
    let src = "type Point:\n    x: Float\n    y: Float\n\nagent half(x: Float) -> Float:\n    return x / 2.0\n\nagent main() -> Float:\n    ratio: Float = 3\n    p = Point(1, -2)\n    xs: List<Float> = [1, 2.5]\n    return ratio + half(3) + p.y + xs[0]\n";
    assert_eq!(assert_parity_text(src), "3.5");
}

/// A float literal with an exponent has the same value on both tiers.
#[test]
fn float_literals_with_exponents() {
    assert_parity_bool(
        "agent main() -> Bool:\n    return 2.5e2 == 250.0 and 3e-1 < 0.31 and 1E3 * 2.0 == 2000.0\n",
        true,
    );
}

/// `%` on two `Float`s is the exact remainder on both tiers. Native code
/// computed `a - trunc(a / b) * b`, which rounds the quotient first: it
/// gave `0.0` for `1e17 % 3.0` (the exact answer is `1.0`), lost the sign
/// of `-0.0`, and overflowed in the division for `1e308 % 1e-10`.
#[test]
fn float_remainder_is_exact_on_both_tiers() {
    let text = assert_parity_text(
        "agent f() -> String:\n    big = 1e17 % 3.0\n    a = (-7.5) % 2.0\n    b = 7.5 % (-2.0)\n    c = (-7.5) % (-2.0)\n    d = 5.5 % 2.5\n    e = (-0.0) % 1.0\n    g = 1e308 % 1e-10\n    return big.to_string() + \" \" + a.to_string() + \" \" + b.to_string() + \" \" + c.to_string() + \" \" + d.to_string() + \" \" + e.to_string() + \" \" + g.to_string()\n",
    );
    let words: Vec<&str> = text.split(' ').collect();
    assert_eq!(&words[..6], ["1.0", "-1.5", "1.5", "-1.5", "0.5", "-0.0"], "{text}");
    let tiny: f64 = words[6].parse().expect("a number");
    assert!(tiny.is_finite() && (0.0..1e-10).contains(&tiny), "1e308 % 1e-10 is a finite remainder below the divisor, got {text}");
}

/// A `Float` is written the same way on both tiers, always with a point:
/// a very large or very small one with an exponent (`1.0e300`), where
/// `1e300` was 301 digits, and every value reads back as itself. Values
/// between `0.0001` and `1e16` are written out, as before.
#[test]
fn a_large_or_small_float_is_written_short_and_reads_back_on_both_tiers() {
    let text = assert_parity_text(
        "agent f() -> String:\n    big = 1e300\n    tiny = 0.00000025\n    edge = 1e16\n    under_edge = 1e15\n    written = big.to_string() + \" \" + (0.0 - big).to_string() + \" \" + tiny.to_string() + \" \" + edge.to_string() + \" \" + under_edge.to_string() + \" \" + 1.5.to_string() + \" \" + 0.0001.to_string()\n    back = written.split(\" \")\n    same = back[0].parse_float().unwrap_or(0.0) == big and back[2].parse_float().unwrap_or(0.0) == tiny\n    if same:\n        return written + \" true\"\n    return written + \" false\"\n",
    );
    assert_eq!(text, "1.0e300 -1.0e300 2.5e-7 1.0e16 1000000000000000.0 1.5 0.0001 true");
}
