//! `map.remove(key)` in native code. Each program runs on both engines
//! with the binary's allocations counted: the entry leaves the map, the
//! rest keep their order, and the removed value is the answer.

use super::{assert_parity, assert_parity_bool};

/// A present key answers its value, a missing key answers nothing, and the
/// entries left are in the order they were set.
#[test]
fn a_removed_entry_leaves_the_rest_in_order() {
    assert_parity_bool(
        "agent main() -> Bool:\n    seen = {\"a\": 1, \"b\": 2, \"c\": 3, \"d\": 4}\n    taken = seen.remove(\"b\").unwrap_or(0)\n    missing = seen.remove(\"z\").unwrap_or(-1)\n    last = seen.remove(\"d\").unwrap_or(0)\n    return taken == 2 and missing == -1 and last == 4 and seen.keys() == [\"a\", \"c\"] and seen.values() == [1, 3] and seen.length() == 2\n",
        true,
    );
}

/// Text values and keys: the removed text is the answer's and is let go
/// with it; the key is let go by the map.
#[test]
fn a_removed_text_is_handed_back() {
    assert_parity_bool(
        "agent main() -> Bool:\n    names = {\"x\" + \"\": \"ana\" + \"\", \"y\": \"bo\"}\n    gone = names.remove(\"x\").unwrap_or(\"none\")\n    again = names.remove(\"x\").unwrap_or(\"none\")\n    names[\"x\"] = \"cy\"\n    return gone == \"ana\" and again == \"none\" and names.keys() == [\"y\", \"x\"]\n",
        true,
    );
}

/// Whole-number keys, and a second name for the map sees the entry gone.
#[test]
fn a_second_name_for_the_map_sees_the_entry_gone() {
    assert_parity(
        "agent main() -> Int:\n    counts: Map<Int, Int> = {1: 10, 2: 20, 3: 30}\n    same = counts\n    counts.remove(2)\n    return same.length() * 100 + same.get(3).unwrap_or(0)\n",
        230,
    );
}
