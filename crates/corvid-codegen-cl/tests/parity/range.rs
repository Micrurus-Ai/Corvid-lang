//! `range(start, end)` in native code: the whole numbers from `start` up
//! to, not including, `end`. Each program runs on both engines.

use super::{assert_parity, assert_parity_bool};

/// A loop over a range, the way most programs use one.
#[test]
fn a_loop_over_a_range_adds_the_same_numbers() {
    assert_parity(
        "agent main() -> Int:\n    total = 0\n    for i in range(0, 5):\n        total = total + i\n    for i in range(-3, 3):\n        total = total * 10 + i\n    return total\n",
        9679012,
    );
}

/// The list a range is: its length, ends, and the empty ranges.
#[test]
fn a_range_is_the_same_list() {
    assert_parity_bool(
        "agent main() -> Bool:\n    n = 4\n    numbers = range(1, n + 1)\n    numbers.append(9)\n    empty = range(5, 5)\n    backwards = range(5, 2)\n    return numbers.length() == 5 and numbers[0] == 1 and numbers[3] == 4 and numbers[4] == 9 and empty.length() == 0 and backwards.length() == 0 and range(-2, 1) == [-2, -1, 0]\n",
        true,
    );
}
