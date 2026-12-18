//! `list.contains(value)` in native code. Each program runs on both tiers
//! with the binary's allocations counted: the answer is the same, and the
//! list and the value asked about are each released once.

use super::{assert_parity, assert_parity_bool};

/// Text, found and missing, and an empty list.
#[test]
fn a_list_of_text_says_whether_it_holds_a_word() {
    assert_parity_bool(
        "agent main() -> Bool:\n    tags = [\"urgent\", \"bug\", \"ui\"]\n    empty: List<String> = []\n    word = \"b\" + \"ug\"\n    return tags.contains(word) and tags.contains(\"ui\") and not tags.contains(\"feature\") and not empty.contains(\"bug\")\n",
        true,
    );
}

/// Numbers, truth values and decimals: unboxed elements.
#[test]
fn lists_of_numbers_and_truth_values_compare_by_value() {
    assert_parity(
        "agent main() -> Int:\n    total = 0\n    if [1, 2, 3].contains(2):\n        total = total + 1\n    if not [1, 2, 3].contains(4):\n        total = total + 10\n    if [false, false].contains(false):\n        total = total + 100\n    if not [true].contains(false):\n        total = total + 1000\n    if [1.5, 2.5].contains(2.5):\n        total = total + 10000\n    return total\n",
        11111,
    );
}

/// Records compare by their fields, as `==` does.
#[test]
fn a_list_of_records_compares_each_field() {
    assert_parity_bool(
        "type Card:\n    title: String\n    points: Int\n\n\
         agent main() -> Bool:\n    cards = [Card(\"a\", 1), Card(\"b\", 2)]\n    return cards.contains(Card(\"b\", 2)) and not cards.contains(Card(\"b\", 3)) and not cards.contains(Card(\"c\", 2))\n",
        true,
    );
}

/// Asked inside a loop, with the list and the values made fresh each time.
#[test]
fn asking_in_a_loop_releases_what_each_call_made() {
    assert_parity(
        "calc seen(words: List<String>, word: String) -> Bool:\n    return words.contains(word)\n\n\
         agent main() -> Int:\n    found = 0\n    for word in [\"a\", \"b\", \"c\", \"d\"]:\n        if seen([\"b\", \"d\"], word + \"\"):\n            found = found + 1\n    return found\n",
        2,
    );
}
