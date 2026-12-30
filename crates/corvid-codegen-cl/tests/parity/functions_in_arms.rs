//! A function written in place in a `match` arm, in its guard and in
//! either branch of `a if condition else b`: native code gives the
//! interpreter's answer and leaves nothing unreleased.

use super::scalar_harness::assert_parity_text;

/// A function written in an arm, holding a name the arm binds and text
/// made at run time, called by the agent it is given to.
#[test]
fn a_function_is_written_in_an_arm() {
    let out = assert_parity_text(
        "agent holds(check: (Int) -> Bool, n: Int) -> Bool:\n    return check(n)\n\nagent label(make: (String) -> String, name: String) -> String:\n    return make(name)\n\nagent pick(found: Option<Int>, word: String) -> String:\n    return match found:\n        Some(limit) if holds((n) -> n > limit, 5) -> label((s) -> s + word + \"!\", \"under\")\n        Some(limit) -> label((s) -> s + limit.to_string(), \"over\")\n        None -> label((s) -> word + s, \"none\")\n\nagent wide(open: Bool, word: String) -> String:\n    return label((s) -> s + word, \"a\") if open else label((s) -> word + s, \"b\")\n\nagent main() -> String:\n    w = \"x\" + \"y\"\n    return pick(Some(3), w) + \" \" + pick(Some(9), w) + \" \" + pick(None, w) + \" \" + wide(true, w) + wide(false, w)\n",
    );
    assert_eq!(out, "underxy! over9 xynone axyxyb");
}
