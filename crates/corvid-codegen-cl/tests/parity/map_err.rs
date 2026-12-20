//! `result.map_err(f)` in native code: an `Ok` passes through, and an
//! `Err`'s error is given to the function, whose answer is the new error.
//! Each program runs on both engines, with a lambda written in, a lambda
//! that reads a name from around it, and a named function.

use super::{assert_parity, assert_parity_bool};

#[test]
fn map_err_changes_only_the_error() {
    assert_parity_bool(
        "agent main() -> Bool:\n    good: Result<Int, String> = Ok(4)\n    bad: Result<Int, String> = Err(\"missing\")\n    kept = good.map_err(e -> e.length())\n    counted = bad.map_err(e -> e.length())\n    return kept.unwrap_or(0) == 4 and counted.is_err() and match counted:\n        Ok(n) -> false\n        Err(n) -> n == 7\n",
        true,
    );
}

/// A lambda that reads a name from around it, giving a new text.
#[test]
fn map_err_reads_a_name_from_around_it() {
    assert_parity(
        "agent main() -> Int:\n    prefix = \"lookup failed: \"\n    seen = {\"a\": 4}\n    found = seen.get(\"z\").ok_or(\"z\").map_err(e -> prefix + e)\n    return match found:\n        Ok(n) -> n\n        Err(message) -> message.length()\n",
        16,
    );
}

/// A named function passed as the value.
#[test]
fn map_err_calls_a_named_function() {
    assert_parity(
        "calc code(message: String) -> Int:\n    return message.length() * 100\n\nagent main() -> Int:\n    bad: Result<Int, String> = Err(\"gone\")\n    good: Result<Int, String> = Ok(3)\n    return bad.map_err(code).unwrap_or(0) + good.map_err(code).unwrap_or(0) + match bad.map_err(code):\n        Ok(n) -> n\n        Err(n) -> n\n",
        403,
    );
}
