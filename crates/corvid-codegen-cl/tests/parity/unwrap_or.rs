//! `unwrap_or` on an `Option` and on a `Result`, in native code. Each
//! program runs on both tiers with the binary's allocations counted: the
//! payload or the fallback is kept, and whichever is not kept is released
//! once.

use super::{assert_parity, assert_parity_bool};

/// A map lookup with a fallback, found and missing: the `Option` of a
/// counted value, which is the value itself or nothing.
#[test]
fn a_missing_key_gives_the_fallback_and_a_found_one_its_value() {
    assert_parity(
        "agent main() -> Int:\n    rows = {\"a\": [1, 2, 3]}\n    found = rows[\"a\"].unwrap_or([])\n    missing = rows[\"b\"].unwrap_or([7])\n    return found.length() * 10 + missing.length()\n",
        31,
    );
}

/// The receiver and the fallback as names the program goes on using, and
/// as values made for the call.
#[test]
fn names_and_made_values_are_each_released_once() {
    assert_parity_bool(
        "calc pick(found: Option<String>, fallback: String) -> String:\n    first = found.unwrap_or(fallback)\n    second = found.unwrap_or(fallback + \"!\")\n    return first + second + fallback\n\n\
         calc some(text: String) -> Option<String>:\n    return Some(text + \"s\")\n\n\
         calc none() -> Option<String>:\n    return None\n\n\
         agent main() -> Bool:\n    word = \"a\" + \"b\"\n    return pick(some(word), word) == \"absabsab\" and pick(none(), word) == \"abab!ab\" and some(word).unwrap_or(\"x\") == \"abs\" and none().unwrap_or(word + \"?\") == \"ab?\"\n",
        true,
    );
}

/// An `Option` of a number, which is a boxed value.
#[test]
fn an_option_of_a_number_gives_its_number_or_the_fallback() {
    assert_parity(
        "calc half(n: Int) -> Option<Int>:\n    if n % 2 == 0:\n        return Some(n / 2)\n    return None\n\n\
         agent main() -> Int:\n    even = half(8)\n    return even.unwrap_or(100) + half(7).unwrap_or(100) + even.unwrap_or(0)\n",
        108,
    );
}

/// A `Result`, `Ok` and `Err`, of a number and of text.
#[test]
fn a_result_gives_its_ok_value_or_the_fallback() {
    assert_parity_bool(
        "calc read(text: String) -> Result<String, String>:\n    if text.length() > 1:\n        return Ok(text + \"!\")\n    return Err(\"too short: \" + text)\n\n\
         agent main() -> Bool:\n    long = read(\"ab\")\n    short = read(\"a\")\n    word = \"z\" + \"z\"\n    return long.unwrap_or(word) == \"ab!\" and short.unwrap_or(word) == \"zz\" and \"12\".parse_int().unwrap_or(0) + \"x\".parse_int().unwrap_or(5) == 17 and read(\"a\").unwrap_or(word + \"?\") == \"zz?\"\n",
        true,
    );
}

/// The shape `std:ui`'s record helpers have: inside a loop over a map's
/// keys, a lookup with an empty-list fallback, and numbers read from text
/// with a fallback.
#[test]
fn a_loop_over_keys_reads_each_row_with_a_fallback() {
    assert_parity(
        "calc total(rows: Map<String, List<String>>) -> Int:\n    sum = 0\n    for name in rows.keys():\n        row = rows[name].unwrap_or([])\n        sum = sum + row[0].parse_int().unwrap_or(0) + row[1].parse_int().unwrap_or(100)\n    return sum\n\n\
         agent main() -> Int:\n    return total({\"a\": [\"1\", \"2\"], \"b\": [\"3\", \"x\"]})\n",
        106,
    );
}
