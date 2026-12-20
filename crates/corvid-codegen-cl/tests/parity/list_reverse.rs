//! `list.reverse()` in native code. Each program runs on both engines
//! with the binary's allocations counted: the items change places where
//! the list is, and each is still released once.

use super::{assert_parity, assert_parity_bool};

/// Numbers of each kind, text, and lists of no item and of one.
#[test]
fn a_list_reversed_holds_its_items_the_other_way_round() {
    assert_parity_bool(
        "agent main() -> Bool:\n    numbers = [1, 2, 3, 4]\n    numbers.reverse()\n    odd = [1.5, 2.5, 3.5]\n    odd.reverse()\n    flags = [true, false, false]\n    flags.reverse()\n    words = [\"a\" + \"\", \"b\", \"c\"]\n    words.reverse()\n    none: List<Int> = []\n    none.reverse()\n    one = [\"only\"]\n    one.reverse()\n    return numbers == [4, 3, 2, 1] and odd == [3.5, 2.5, 1.5] and flags == [false, false, true] and words == [\"c\", \"b\", \"a\"] and none.length() == 0 and one == [\"only\"]\n",
        true,
    );
}

/// Records, reversed twice and read after each, then summed: every record
/// is kept once and let go once.
#[test]
fn records_reversed_are_each_kept_once() {
    assert_parity(
        "type Card:\n    title: String\n    points: Int\n\n\
         agent main() -> Int:\n    cards = [Card(\"a\", 1), Card(\"b\", 2), Card(\"c\", 3)]\n    cards.reverse()\n    first = cards[0].points\n    cards.reverse()\n    total = 0\n    for card in cards:\n        total = total * 10 + card.points\n    return total * 10 + first\n",
        1233,
    );
}

/// A name bound to the same list sees it reversed, on both engines.
#[test]
fn a_second_name_for_the_list_sees_it_reversed() {
    assert_parity(
        "agent main() -> Int:\n    numbers = [1, 2, 3]\n    same = numbers\n    numbers.reverse()\n    return same[0] * 100 + numbers[0]\n",
        303,
    );
}
