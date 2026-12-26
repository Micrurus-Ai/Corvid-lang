//! A `Float` operation whose answer is not a finite number stops both
//! tiers with one sentence naming the operation and its values, as `Int`
//! overflow does; every finite answer is the IEEE one, negative numbers
//! included (`docs/proposals/float-arithmetic-stops-on-nan-or-infinity.md`).
//! The values are bound first, so each operation runs; the checker warns of
//! one written entirely as constants.

use super::assert_parity_bool;
use super::scalar_harness::assert_parity_stop;

const LARGEST: &str = "(the largest is 1.7976931348623157e308)";

#[test]
fn division_and_modulo_by_zero_stop() {
    assert_parity_stop("agent main() -> Float:\n    zero = 0.0\n    return 1.0 / zero\n", "division by zero: `1.0 / 0.0`");
    assert_parity_stop("agent main() -> Float:\n    zero = 0.0\n    return zero / zero\n", "division by zero: `0.0 / 0.0`");
    assert_parity_stop("agent main() -> Float:\n    zero = 0.0 - 0.0\n    x = 0.0 - 3.0\n    return x / zero\n", "division by zero: `-3.0 / 0.0`");
    assert_parity_stop("agent main() -> Float:\n    zero = 0.0\n    return 5.5 % zero\n", "modulo by zero: `5.5 % 0.0`");
}

#[test]
fn an_answer_past_the_largest_float_stops() {
    assert_parity_stop("agent main() -> Float:\n    big = 1e308\n    return big * 10.0\n", &format!("Float overflow: `1.0e308 * 10.0` does not fit in a Float {LARGEST}"));
    assert_parity_stop("agent main() -> Float:\n    big = 0.0 - 1e308\n    return big - 1e308\n", &format!("Float overflow: `-1.0e308 - 1.0e308` does not fit in a Float {LARGEST}"));
    assert_parity_stop("agent main() -> Float:\n    big = 1e308\n    return big / 1e-10\n", &format!("Float overflow: `1.0e308 / 1.0e-10` does not fit in a Float {LARGEST}"));
    // An `Int` operand is shown as the `Float` it became.
    assert_parity_stop("agent main() -> Float:\n    n = 10\n    big = 1e308\n    return n * big\n", &format!("Float overflow: `10.0 * 1.0e308` does not fit in a Float {LARGEST}"));
    // A compound assignment is the same operation.
    assert_parity_stop("agent main() -> Float:\n    total = 1e308\n    total += 1e308\n    return total\n", &format!("Float overflow: `1.0e308 + 1.0e308` does not fit in a Float {LARGEST}"));
}

/// Each operation is checked, not the end of the expression: an infinity
/// that would turn finite, and a NaN that would vanish into a comparison,
/// stop where they are made.
#[test]
fn each_operation_is_checked_where_it_is_made() {
    assert_parity_stop("agent main() -> Float:\n    zero = 0.0\n    return 1.0 / (1.0 / zero)\n", "division by zero: `1.0 / 0.0`");
    assert_parity_stop("agent main() -> Bool:\n    zero = 0.0\n    return zero / zero > 1.0\n", "division by zero: `0.0 / 0.0`");
}

/// A built program tests a tree of `Float` operations once, at its root,
/// and finds the failing operation only when that test fails. The sentence
/// still names exactly the operation that failed, and the first one in the
/// order they run when more than one would; and anything in the tree that
/// could see a value (here a list read that would stop by itself) runs
/// only after the operations before it were tested, as on the interpreter.
#[test]
fn the_failing_operation_is_named_when_several_share_a_tree() {
    assert_parity_stop(
        "agent main() -> Float:\n    a = 2.0\n    b = 3.0\n    c = 1.0\n    d = 0.0\n    return a * b + c / d\n",
        "division by zero: `1.0 / 0.0`",
    );
    assert_parity_stop(
        "agent main() -> Float:\n    big = 1e308\n    zero = 0.0\n    return big * 10.0 + 1.0 / zero\n",
        &format!("Float overflow: `1.0e308 * 10.0` does not fit in a Float {LARGEST}"),
    );
    assert_parity_stop(
        "agent main() -> Float:\n    zero = 0.0\n    xs = [1.0, 2.0]\n    return (1.0 / zero) + xs[5] * 2.0\n",
        "division by zero: `1.0 / 0.0`",
    );
}

/// Negative numbers, rounding toward zero and `-0.0` are ordinary answers.
#[test]
fn finite_answers_are_unchanged_negative_numbers_included() {
    assert_parity_bool(
        "agent main() -> Bool:\n    a = 0.0 - 7.5\n    tiny = 1e-200\n    big = 1e308\n    return a * 2.0 == -15.0 and a / 2.5 == -3.0 and a % 2.0 == -1.5 and tiny * tiny == 0.0 and big + 1.0 == big and (0.0 - big) * 1.0 == 0.0 - big and 0.0 * a == 0.0\n",
        true,
    );
}
