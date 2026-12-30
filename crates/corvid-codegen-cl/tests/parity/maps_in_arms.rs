//! A map built in a `match` arm and in either branch of `a if condition else b`: native code gives the
//! interpreter's answer and leaves nothing unreleased.

use super::scalar_harness::assert_parity_text;

/// A map built in an arm, of text the arm reads by name and text made in
/// the arm, then read in the same arm and in a branch.
#[test]
fn a_map_is_built_in_an_arm() {
    let out = assert_parity_text(
        "agent stock(found: Option<String>, count: Int) -> String:\n    return match found:\n        Some(name) -> {name: count, \"spare\" + \"\": 1}.keys().length().to_string() + name\n        None -> {\"a\": count}.contains_key(\"a\").to_string()\n\nagent wide(open: Bool, name: String) -> Int:\n    return {name: 2}.length() if open else {\"x\" + name: 3, \"y\": 4}.length()\n\nagent main() -> String:\n    return stock(Some(\"pen\" + \"\"), 3) + \" \" + stock(None, 1) + \" \" + wide(true, \"n\").to_string() + wide(false, \"n\").to_string()\n",
    );
    assert_eq!(out, "2pen true 12");
}

