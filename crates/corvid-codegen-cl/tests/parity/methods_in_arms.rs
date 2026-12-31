//! A method runs in a `match` arm, in its guard and in either branch of
//! `a if condition else b` as it runs anywhere: native code gives the
//! interpreter's answer and leaves nothing unreleased. An arm's read of a
//! name takes its own reference, so each method here is given names and
//! text made at run time, which are counted by the leak detector.

use super::scalar_harness::assert_parity_text;

/// `a if xs.contains(x) else b`, the line the tester wrote, on text and
/// on numbers.
#[test]
fn contains_chooses_a_branch() {
    let out = assert_parity_text(
        "agent seen(names: List<String>, name: String) -> String:\n    return \"in\" if names.contains(name) else \"out\"\n\nagent counted(ns: List<Int>, n: Int) -> String:\n    return \"yes \" + n.to_string() if ns.contains(n) else \"no\"\n\nagent main() -> String:\n    names = [\"a\" + \"b\", \"c\"]\n    return seen(names, \"a\" + \"b\") + \" \" + seen(names, \"d\") + \" \" + counted([1, 2, 3], 2) + \" \" + counted([1], 5)\n",
    );
    assert_eq!(out, "in out yes 2 no");
}

/// A list's own methods in an arm's body: a slice, a join and a length,
/// each of a list the arm reads by name.
#[test]
fn list_methods_run_in_an_arm() {
    let out = assert_parity_text(
        "agent pick(found: Option<Int>, words: List<String>) -> String:\n    return match found:\n        Some(0) -> words.slice(1, 3).join(\"-\")\n        Some(1) -> words.length().to_string() + words.join(\"+\")\n        Some(n) -> words.slice(0, n).join(\",\")\n        None -> words.join(\"\")\n\nagent main() -> String:\n    words = [\"c\" + \"\", \"a\", \"b\"]\n    return pick(Some(0), words) + \" \" + pick(Some(1), words) + \" \" + pick(Some(2), words) + \" \" + pick(None, words)\n",
    );
    assert_eq!(out, "a-b 3c+a+b c,a cab");
}

/// A method in a guard, on a name the pattern bound and one from before
/// the `match`; a guard that fails lets the next arm be tried.
#[test]
fn a_method_in_a_guard() {
    let out = assert_parity_text(
        "agent judge(found: Option<String>, known: List<String>) -> String:\n    return match found:\n        Some(name) if known.contains(name) -> \"known \" + name\n        Some(name) if name.starts_with(\"x\") -> \"x-name\"\n        Some(name) -> \"new \" + name.trim()\n        None -> \"nobody\"\n\nagent main() -> String:\n    known = [\"ann\" + \"\", \"bo\"]\n    return judge(Some(\"ann\"), known) + \", \" + judge(Some(\"xy\"), known) + \", \" + judge(Some(\" cy \"), known) + \", \" + judge(None, known)\n",
    );
    assert_eq!(out, "known ann, x-name, new cy, nobody");
}

/// An `Option`'s and a `Result`'s methods, and reading a number from text,
/// in both branches of a choice and in an arm.
#[test]
fn option_result_and_parse_methods_run_in_an_arm() {
    let out = assert_parity_text(
        "agent read(text: String, fallback: Option<Int>) -> String:\n    parsed = text.parse_int()\n    first = (\"ok \" + parsed.is_ok().to_string()) if parsed.is_ok() else (\"err \" + parsed.is_err().to_string())\n    second = match fallback:\n        Some(n) -> fallback.unwrap_or(0) + n\n        None -> fallback.unwrap_or(text.length())\n    return first + \" \" + second.to_string()\n\nagent main() -> String:\n    return read(\"4\" + \"2\", Some(3)) + \"; \" + read(\"x\", None)\n",
    );
    assert_eq!(out, "ok true 6; err true 1");
}

/// Text's methods on text made at run time, in an arm's body.
#[test]
fn text_methods_run_in_an_arm() {
    let out = assert_parity_text(
        "agent shape(kind: Int, text: String) -> String:\n    return match kind:\n        0 -> text.split(\",\").length().to_string()\n        1 -> text.to_upper()\n        2 -> \"has b\" if text.contains(\"b\") else \"no b\"\n        _ -> text.to_lower().trim()\n\nagent main() -> String:\n    text = \" A,b,C \" + \"\"\n    return shape(0, text) + \"|\" + shape(1, text) + \"|\" + shape(2, text) + \"|\" + shape(3, text)\n",
    );
    assert_eq!(out, "3| A,B,C |has b|a,b,c");
}

/// A map's methods, `ok_or` and a value's JSON, in arms and a guard.
#[test]
fn map_option_and_json_methods_run_in_an_arm() {
    let out = assert_parity_text(
        "agent look(stock: Map<String, Int>, item: Option<String>) -> String:\n    return match item:\n        Some(name) if stock.contains_key(name) -> name + \" \" + stock.keys().length().to_string()\n        Some(name) -> match item.ok_or(\"none\"):\n            Ok(_) -> \"missing \" + name\n            Err(why) -> why\n        None -> [1, 2].to_json()\n\nagent main() -> String:\n    stock = {\"pen\" + \"\": 3, \"ink\": 0}\n    return look(stock, Some(\"pen\")) + \"; \" + look(stock, Some(\"cap\")) + \"; \" + look(stock, None)\n",
    );
    assert_eq!(out, "pen 2; missing cap; [1,2]");
}
