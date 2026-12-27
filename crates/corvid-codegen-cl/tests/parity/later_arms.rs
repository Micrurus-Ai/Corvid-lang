//! A later `match` arm reads a name an earlier arm's pattern bound before
//! that arm's guard failed. The interpreter keeps the binding, since a
//! name lives for the whole body; native code once gave each arm only the
//! names from before the `match`, so the build stopped with "no variable
//! for local", or read the value from before the `match`.

use super::scalar_harness::assert_parity_text;

/// The program readiness item 527 describes: the checker once refused it,
/// because the unguarded `Err(v)` binds a `String`, though only the
/// guarded `Ok(v)` can hand `v` to the last arm.
#[test]
fn a_later_arm_reads_the_number_a_failed_guard_left() {
    let out = assert_parity_text(
        "agent pick(r: Result<Int, String>) -> Int:\n    return match r:\n        Ok(v) if v > 10 -> 1\n        Err(v) -> v.length()\n        Ok(_) -> v + 100\n\nagent main() -> String:\n    return pick(Ok(3)).to_string() + \" \" + pick(Ok(30)).to_string() + \" \" + pick(Err(\"four\")).to_string()\n",
    );
    assert_eq!(out, "103 1 4");
}

/// A text handed on is read and released once: the leak check runs on
/// the built program.
#[test]
fn a_later_arm_reads_the_text_a_failed_guard_left() {
    let out = assert_parity_text(
        "agent pick(r: Result<String, Int>) -> String:\n    return match r:\n        Ok(t) if t.length() > 5 -> \"long\"\n        Err(t) -> t.to_string()\n        Ok(_) -> \"short \" + t\n\nagent main() -> String:\n    return pick(Ok(\"a\" + \"b\")) + \", \" + pick(Ok(\"abcdef\" + \"g\")) + \", \" + pick(Err(9))\n",
    );
    assert_eq!(out, "short ab, long, 9");
}

/// Two guarded arms bind one name: the last arm reads the value of the
/// one whose pattern matched, whichever it was.
#[test]
fn a_later_arm_reads_the_value_of_whichever_guarded_arm_matched() {
    let out = assert_parity_text(
        "agent pick(r: Result<Int, Int>) -> Int:\n    return match r:\n        Ok(n) if n > 10 -> 1\n        Err(n) if n > 10 -> 2\n        _ -> n\n\nagent main() -> String:\n    return pick(Ok(3)).to_string() + \" \" + pick(Err(4)).to_string() + \" \" + pick(Ok(11)).to_string() + \" \" + pick(Err(12)).to_string()\n",
    );
    assert_eq!(out, "3 4 1 2");
}

/// A name bound before the `match` holds that value in a later arm, until
/// a failed guard gives it the pattern's.
#[test]
fn a_later_arm_reads_the_value_from_before_the_match_or_the_failed_guard() {
    let out = assert_parity_text(
        "agent pick(r: Result<Int, Int>) -> Int:\n    n = 7\n    return match r:\n        Ok(n) if n > 10 -> 1\n        _ -> n\n\nagent main() -> String:\n    return pick(Err(4)).to_string() + \" \" + pick(Ok(3)).to_string() + \" \" + pick(Ok(11)).to_string()\n",
    );
    assert_eq!(out, "7 3 1");
}
