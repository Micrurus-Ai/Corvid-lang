//! `list.sort()` in native code. Each program runs on both engines with
//! the binary's allocations counted: the items are put in the order the
//! interpreter puts them in, where the list is, and each is still
//! released once.

use super::{assert_parity, assert_parity_bool};

/// Whole numbers with negatives and repeats, and lists of none and one.
#[test]
fn whole_numbers_are_sorted_by_value() {
    assert_parity_bool(
        "agent main() -> Bool:\n    numbers = [3, -7, 0, 3, 12, -1]\n    numbers.sort()\n    none: List<Int> = []\n    none.sort()\n    one = [5]\n    one.sort()\n    return numbers == [-7, -1, 0, 3, 3, 12] and none.length() == 0 and one == [5]\n",
        true,
    );
}

/// Decimals by their total order: `-0.0` before `0.0`, as on the
/// interpreter. Each is written out, so the two zeros are told apart.
#[test]
fn decimals_are_sorted_by_their_total_order() {
    assert_parity(
        "agent main() -> Int:\n    numbers = [2.5, 0.0, -0.0, -3.25, 1.0]\n    numbers.sort()\n    written = \"\"\n    for n in numbers:\n        written = written + n.to_string() + \" \"\n    if written == \"-3.25 -0.0 0.0 1.0 2.5 \":\n        return 1\n    return 0\n",
        1,
    );
}

/// Text by its bytes: capitals before small letters, an accented letter
/// after both, and a word before the longer word it starts.
#[test]
fn text_is_sorted_by_its_bytes() {
    assert_parity_bool(
        "agent main() -> Bool:\n    words = [\"b\" + \"\", \"é\", \"B\", \"ab\", \"a\", \"Z\"]\n    words.sort()\n    return words == [\"B\", \"Z\", \"a\", \"ab\", \"b\", \"é\"]\n",
        true,
    );
}

/// A name bound to the same list sees it sorted, on both engines.
#[test]
fn a_second_name_for_the_list_sees_it_sorted() {
    assert_parity(
        "agent main() -> Int:\n    numbers = [3, 1, 2]\n    same = numbers\n    numbers.sort()\n    return same[0] * 100 + numbers[2]\n",
        103,
    );
}
