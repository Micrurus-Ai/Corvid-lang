//! `unwrap_or` on an `Option` that holds a `Result`: native code answers
//! the `Result` itself, as the interpreter does, not a `Result` wrapped in
//! another `Ok` as `ok_or` would.

use super::scalar_harness::assert_parity_text;

/// The answer is matched on, so a second `Ok` around it would be read as
/// the number.
#[test]
fn unwrap_or_on_an_option_of_a_result_answers_the_result() {
    let out = assert_parity_text(
        "agent told(found: Option<Result<Int, String>>) -> String:\n    return match found.unwrap_or(Ok(0)):\n        Ok(n) -> \"ok \" + n.to_string()\n        Err(e) -> \"err \" + e\n\nagent main() -> String:\n    return told(Some(Ok(41))) + \"; \" + told(Some(Err(\"no\" + \"pe\"))) + \"; \" + told(None)\n",
    );
    assert_eq!(out, "ok 41; err nope; ok 0");
}
