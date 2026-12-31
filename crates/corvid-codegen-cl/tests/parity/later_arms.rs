//! A later `match` arm after an earlier arm's guard failed. A name a
//! pattern binds belongs to its arm (`arm_names.rs` in `corvid-resolve`),
//! so the later arm binds the value again in its own pattern; a read of
//! the earlier arm's name there is refused before either engine runs
//! (`E0346`). These programs once read the earlier arm's name in the later
//! arm; each is written here with the later arm's own name and gives the
//! answer it gave then, on both engines.

use super::scalar_harness::assert_parity_text;

/// One name with two types in three arms: the last arm's `v` is its own
/// `Int`, not the `String` the unguarded `Err(v)` binds.
#[test]
fn a_later_arm_binds_the_number_a_failed_guard_passed_on() {
    let out = assert_parity_text(
        "agent pick(r: Result<Int, String>) -> Int:\n    return match r:\n        Ok(v) if v > 10 -> 1\n        Err(v) -> v.length()\n        Ok(v) -> v + 100\n\nagent main() -> String:\n    return pick(Ok(3)).to_string() + \" \" + pick(Ok(30)).to_string() + \" \" + pick(Err(\"four\")).to_string()\n",
    );
    assert_eq!(out, "103 1 4");
}

/// A text bound by the guarded arm and again by the later one is read
/// and released once in each: the leak check runs on the built program.
#[test]
fn a_later_arm_binds_the_text_a_failed_guard_passed_on() {
    let out = assert_parity_text(
        "agent pick(r: Result<String, Int>) -> String:\n    return match r:\n        Ok(t) if t.length() > 5 -> \"long\"\n        Err(t) -> t.to_string()\n        Ok(t) -> \"short \" + t\n\nagent main() -> String:\n    return pick(Ok(\"a\" + \"b\")) + \", \" + pick(Ok(\"abcdef\" + \"g\")) + \", \" + pick(Err(9))\n",
    );
    assert_eq!(out, "short ab, long, 9");
}

/// Two guarded arms bind one name, and each later arm binds it again.
#[test]
fn later_arms_bind_the_value_of_whichever_pattern_matched() {
    let out = assert_parity_text(
        "agent pick(r: Result<Int, Int>) -> Int:\n    return match r:\n        Ok(n) if n > 10 -> 1\n        Err(n) if n > 10 -> 2\n        Ok(n) -> n\n        Err(n) -> n\n\nagent main() -> String:\n    return pick(Ok(3)).to_string() + \" \" + pick(Err(4)).to_string() + \" \" + pick(Ok(11)).to_string() + \" \" + pick(Err(12)).to_string()\n",
    );
    assert_eq!(out, "3 4 1 2");
}

/// A name bound before the `match` is read in an arm as it was: no
/// pattern takes its name, so nothing a pattern binds is read for it.
#[test]
fn an_arm_reads_a_name_from_before_the_match_beside_its_own() {
    let out = assert_parity_text(
        "agent pick(r: Result<Int, Int>) -> Int:\n    n = 7\n    return match r:\n        Ok(m) if m > 10 -> 1\n        Ok(m) -> m\n        Err(_) -> n\n\nagent main() -> String:\n    return pick(Err(4)).to_string() + \" \" + pick(Ok(3)).to_string() + \" \" + pick(Ok(11)).to_string()\n",
    );
    assert_eq!(out, "7 3 1");
}
