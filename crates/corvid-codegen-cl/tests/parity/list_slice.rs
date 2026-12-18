//! `list.slice(start, end)` in native code. Each program runs on both
//! tiers with the binary's allocations counted: the bounds are clamped as
//! the interpreter clamps them, the new list is independent of the old,
//! and every entry kept is released once.

use super::{assert_parity, assert_parity_bool};

/// Text, inside the bounds, past them, and with bounds that cross.
#[test]
fn a_slice_of_text_keeps_the_entries_between_its_bounds() {
    assert_parity_bool(
        "agent main() -> Bool:\n    words = [\"a\" + \"\", \"b\", \"c\", \"d\"]\n    middle = words.slice(1, 3)\n    past = words.slice(2, 99)\n    before = words.slice(-5, 1)\n    crossed = words.slice(3, 1)\n    return middle == [\"b\", \"c\"] and past == [\"c\", \"d\"] and before == [\"a\"] and crossed.length() == 0 and words.slice(9, 12).length() == 0\n",
        true,
    );
}

/// Numbers, and a slice changed after it was taken leaves its source as
/// it was.
#[test]
fn a_slice_is_a_new_list() {
    assert_parity(
        "agent main() -> Int:\n    numbers = [1, 2, 3, 4, 5]\n    head = numbers.slice(0, 2)\n    head.append(100)\n    total = 0\n    for n in numbers:\n        total = total + n\n    for n in head:\n        total = total + n * 1000\n    return total\n",
        103015,
    );
}

/// Records, sliced from a list made for the call and from a name.
#[test]
fn a_slice_of_records_keeps_each_record_once() {
    assert_parity(
        "type Card:\n    title: String\n    points: Int\n\n\
         calc cards() -> List<Card>:\n    return [Card(\"a\", 1), Card(\"b\", 2), Card(\"c\", 3)]\n\n\
         agent main() -> Int:\n    kept = cards().slice(1, 3)\n    named = cards()\n    first = named.slice(0, 1)\n    total = 0\n    for card in kept:\n        total = total + card.points\n    return total * 10 + first[0].points\n",
        51,
    );
}

/// Taken in a loop, a page at a time, as a board shows a column.
#[test]
fn paging_through_a_list_in_a_loop() {
    assert_parity(
        "agent main() -> Int:\n    items = [\"a\", \"b\", \"c\", \"d\", \"e\"]\n    pages = 0\n    start = 0\n    while start < items.length():\n        page = items.slice(start, start + 2)\n        pages = pages * 10 + page.length()\n        start = start + 2\n    return pages\n",
        221,
    );
}
