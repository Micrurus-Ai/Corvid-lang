//! `?` in a `match` arm and in either branch of `a if condition else b`
//! passes a failure on from the agent that wrote it: native code gives
//! the interpreter's answer and leaves nothing unreleased.

use super::scalar_harness::assert_parity_text;

/// A failure passed on from an arm ends the agent, which does not go on
/// to what follows the `match`; a success is the arm's value. Text made
/// at run time is held around the `?` so a leak would show.
#[test]
fn a_failure_passed_on_in_an_arm_ends_its_agent() {
    let out = assert_parity_text(
        "agent parsed(text: String) -> Result<Int, String>:\n    if text == \"\":\n        return Err(\"empty\" + \"\")\n    return Ok(text.length())\n\nagent named(found: Option<String>, tag: String) -> Result<String, String>:\n    r = match found:\n        Some(t) -> Ok(tag + (parsed(t)? * 2).to_string())\n        None -> Ok(tag)\n    v = match r:\n        Ok(s) -> s\n        Err(e) -> e\n    return Ok(v + \"!\")\n\nagent shown(r: Result<String, String>) -> String:\n    return match r:\n        Ok(s) -> \"ok \" + s\n        Err(e) -> \"err \" + e\n\nagent main() -> String:\n    tag = \"n\" + \"\"\n    return shown(named(Some(\"ab\" + \"\"), tag)) + \"; \" + shown(named(Some(\"\"), tag)) + \"; \" + shown(named(None, tag))\n",
    );
    assert_eq!(out, "ok n4!; err empty; ok n!");
}

/// `?` in either branch of a choice written inside a larger expression.
#[test]
fn a_failure_passed_on_in_a_branch_ends_its_agent() {
    let out = assert_parity_text(
        "agent parsed(text: String) -> Result<Int, String>:\n    if text == \"\":\n        return Err(\"empty\" + \"\")\n    return Ok(text.length())\n\nagent chosen(wide: Bool, t: String, tag: String) -> Result<String, String>:\n    v = tag + ((parsed(t)? * 10).to_string() if wide else (parsed(t)? + 1).to_string())\n    return Ok(v)\n\nagent shown(r: Result<String, String>) -> String:\n    return match r:\n        Ok(s) -> s\n        Err(e) -> \"err \" + e\n\nagent main() -> String:\n    w = \"ab\" + \"\"\n    tag = \"n\" + \"\"\n    return shown(chosen(true, w, tag)) + \", \" + shown(chosen(false, w, tag)) + \", \" + shown(chosen(true, \"\", tag)) + \", \" + shown(chosen(false, \"\", tag))\n",
    );
    assert_eq!(out, "n20, n3, err empty, err empty");
}

/// `?` on an `Option` in an arm of an agent returning an `Option`.
#[test]
fn a_missing_value_passed_on_in_an_arm_ends_its_agent() {
    let out = assert_parity_text(
        "agent lookup(t: String) -> Option<String>:\n    if t == \"\":\n        return None\n    return Some(t + \"?\")\n\nagent found(o: Option<String>, tag: String) -> Option<String>:\n    r = match o:\n        Some(t) -> tag + lookup(t)? + \"!\"\n        None -> \"none\"\n    return Some(r + \".\")\n\nagent shown(o: Option<String>) -> String:\n    return match o:\n        Some(s) -> s\n        None -> \"nothing\"\n\nagent main() -> String:\n    tag = \"n\" + \"\"\n    return shown(found(Some(\"ab\" + \"\"), tag)) + \", \" + shown(found(Some(\"\"), tag)) + \", \" + shown(found(None, tag))\n",
    );
    assert_eq!(out, "nab?!., nothing, none.");
}

/// `?` in an arm of a `match` written in an arm.
#[test]
fn a_failure_passed_on_in_a_nested_arm_ends_its_agent() {
    let out = assert_parity_text(
        "agent parsed(text: String) -> Result<Int, String>:\n    if text == \"\":\n        return Err(\"empty\" + \"\")\n    return Ok(text.length())\n\nagent nested(a: Option<String>, b: Option<String>) -> Result<String, String>:\n    r = match a:\n        Some(x) -> match b:\n            Some(y) -> x + (parsed(y)? * 2).to_string()\n            None -> x\n        None -> \"-\"\n    return Ok(\"<\" + r + \">\")\n\nagent shown(r: Result<String, String>) -> String:\n    return match r:\n        Ok(s) -> s\n        Err(e) -> \"err \" + e\n\nagent main() -> String:\n    x = \"x\" + \"\"\n    return shown(nested(Some(x), Some(\"ab\" + \"\"))) + \", \" + shown(nested(Some(x), Some(\"\"))) + \", \" + shown(nested(Some(x), None)) + \", \" + shown(nested(None, Some(\"\")))\n",
    );
    assert_eq!(out, "<x4>, err empty, <x>, <->");
}

/// `?` in a guard: the guard's failure ends the agent before any later
/// arm is tried; a guard that holds runs its arm, and one that does not
/// goes on to the later arms, a second guard that passes a failure on
/// among them. Text made at run time is held around the `?`.
#[test]
fn a_failure_passed_on_in_a_guard_ends_its_agent() {
    let out = assert_parity_text(
        "agent parsed(text: String) -> Result<Int, String>:\n    if text == \"\":\n        return Err(\"empty\" + \"\")\n    if text == \"x\":\n        return Err(\"an x\" + \"\")\n    return Ok(text.length())\n\nagent sized(found: Option<String>, tag: String) -> Result<String, String>:\n    r = match found:\n        Some(t) if parsed(t)? > 2 -> tag + \" long \" + t\n        Some(t) if parsed(t + \"x\")? > 2 -> tag + \" short \" + t\n        Some(t) -> tag + \" tiny \" + t\n        None -> tag + \" none\"\n    return Ok(r + \"!\")\n\nagent shown(r: Result<String, String>) -> String:\n    return match r:\n        Ok(s) -> s\n        Err(e) -> \"err \" + e\n\nagent main() -> String:\n    tag = \"n\" + \"\"\n    return shown(sized(Some(\"abc\" + \"\"), tag)) + \"; \" + shown(sized(Some(\"ab\" + \"\"), tag)) + \"; \" + shown(sized(Some(\"a\" + \"\"), tag)) + \"; \" + shown(sized(Some(\"\" + \"\"), tag)) + \"; \" + shown(sized(None, tag))\n",
    );
    assert_eq!(out, "n long abc!; n short ab!; n tiny a!; err empty; n none!");
}

/// `?` in a guard of a `match` on a call: the call runs once, and the
/// later arms are tried on its value when the guard does not hold.
#[test]
fn a_failure_passed_on_in_a_guard_of_a_match_on_a_call_ends_its_agent() {
    let out = assert_parity_text(
        "agent parsed(text: String) -> Result<Int, String>:\n    if text == \"\":\n        return Err(\"empty\" + \"\")\n    return Ok(text.length())\n\nagent looked_up(text: String) -> Option<String>:\n    if text == \"-\":\n        return None\n    return Some(text + \"\")\n\nagent sized(text: String, tag: String) -> Result<String, String>:\n    r = match looked_up(text):\n        Some(t) if parsed(t)? > 2 -> tag + \" long \" + t\n        Some(t) -> tag + \" short \" + t\n        None -> tag + \" none\"\n    return Ok(r + \"!\")\n\nagent shown(r: Result<String, String>) -> String:\n    return match r:\n        Ok(s) -> s\n        Err(e) -> \"err \" + e\n\nagent main() -> String:\n    tag = \"n\" + \"\"\n    return shown(sized(\"abc\" + \"\", tag)) + \"; \" + shown(sized(\"ab\" + \"\", tag)) + \"; \" + shown(sized(\"\" + \"\", tag)) + \"; \" + shown(sized(\"-\" + \"\", tag))\n",
    );
    assert_eq!(out, "n long abc!; n short ab!; err empty; n none!");
}

/// Twenty guards that pass a failure on, in one `match`, each after an
/// ordinary guarded arm: native code runs it with the interpreter's
/// answers. The arms are tried in order (`p7` meets the guard for length
/// 2 before its own arm), a guard's failure ends the agent before any
/// later arm, and a value no arm before the last takes reaches it. Before,
/// each such guard copied the arms after it, so native code refused more
/// than four.
#[test]
fn twenty_guards_passing_a_failure_on_run_in_order() {
    let mut arms = String::new();
    for k in 0..20 {
        arms.push_str(&format!("        Some(t) if t == \"p{k}\" -> tag + \" p{k}\"\n"));
        arms.push_str(&format!("        Some(t) if parsed(t)? == {k} -> tag + \" g{k}\"\n"));
    }
    let src = format!(
        "agent parsed(text: String) -> Result<Int, String>:\n    if text == \"x\":\n        return Err(\"an x\" + \"\")\n    return Ok(text.length())\n\n\
agent sized(found: Option<String>, tag: String) -> Result<String, String>:\n    r = match found:\n{arms}        Some(t) -> tag + \" other\"\n        None -> tag + \" none\"\n    return Ok(r + \"!\")\n\n\
agent shown(r: Result<String, String>) -> String:\n    return match r:\n        Ok(s) -> s\n        Err(e) -> \"err \" + e\n\n\
agent main() -> String:\n    tag = \"n\" + \"\"\n    long = \"aaaaaaaaaaaaaaaaaaaaaaaaa\" + \"\"\n    return shown(sized(Some(\"abc\" + \"\"), tag)) + \"; \" + shown(sized(Some(\"\" + \"\"), tag)) + \"; \" + shown(sized(Some(\"p1\" + \"\"), tag)) + \"; \" + shown(sized(Some(\"p7\" + \"\"), tag)) + \"; \" + shown(sized(Some(long), tag)) + \"; \" + shown(sized(Some(\"x\" + \"\"), tag)) + \"; \" + shown(sized(None, tag))\n"
    );
    let out = assert_parity_text(&src);
    assert_eq!(out, "n g3!; n g0!; n p1!; n g2!; n other!; err an x; n none!");
}
