//! A `match` inside a `match` arm compiles natively, with the
//! interpreter's answer and nothing left unreleased: a chained
//! `if ... else`, which is a `match` on a `Bool` in another's arm, and a
//! `match` written in an arm.

use super::scalar_harness::assert_parity_text;

/// `a if c else b if d else e` picks the first true condition's value.
#[test]
fn a_chained_if_else_picks_as_the_interpreter_does() {
    let out = assert_parity_text(
        "agent size(n: Int) -> String:\n    return \"small\" if n < 10 else \"medium\" if n < 100 else \"large\"\n\nagent main() -> String:\n    return size(5) + \" \" + size(50) + \" \" + size(500) + \" \" + size(10) + \" \" + size(100)\n",
    );
    assert_eq!(out, "small medium large medium large");
}

/// A `match` written in an arm, on a value the outer arm bound, with a
/// text made in the inner arm: each made text is released once.
#[test]
fn a_match_in_an_arm_matches_as_the_interpreter_does() {
    let out = assert_parity_text(
        "agent describe(found: Option<Int>) -> String:\n    return match found:\n        Some(n) -> match n:\n            0 -> \"zero\"\n            _ -> \"count \" + n.to_string()\n        None -> \"none\"\n\nagent main() -> String:\n    return describe(Some(0)) + \", \" + describe(Some(7)) + \", \" + describe(None)\n",
    );
    assert_eq!(out, "zero, count 7, none");
}
