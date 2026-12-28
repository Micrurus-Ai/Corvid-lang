//! A name a `match` pattern binds belongs to its arm, on the interpreter
//! and in native code alike.
//!
//! Before, a pattern's name could be read after the `match`. The
//! interpreter ran `return v + 1` after `Ok(v) -> v` and `Err(v) -> v`; a
//! built program refused it with "no variable for local `v` — compiler
//! bug". Where the name was also bound before the `match`, the interpreter
//! read the pattern's value after it and a built program the earlier one:
//! one program, two answers. Both reads are now refused before either
//! engine runs, with the same words whichever engine was asked for, and a
//! program whose arms each use names of their own gives one answer on both.

use std::path::Path;
use std::process::{Command, Output};

fn corvid(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_corvid"))
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .output()
        .expect("run corvid")
}

fn said(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

fn project(source: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("main.cor"), source).expect("write");
    dir
}

/// The lines that carry `code`'s message and its help, as a person reads
/// them, with the box drawing left out.
fn refusal(text: &str, code: &str) -> (String, String) {
    let message = text
        .lines()
        .find(|line| line.contains(&format!("[{code}]")))
        .unwrap_or_else(|| panic!("the refusal is {code}:\n{text}"))
        .trim()
        .to_string();
    let help = text
        .lines()
        .find_map(|line| line.split_once("Help: ").map(|(_, help)| help.trim().to_string()))
        .unwrap_or_else(|| panic!("the refusal says what to write:\n{text}"));
    (message, help)
}

/// `source` is refused by `corvid check` and by `corvid run` on each
/// engine, once, with the same message and help.
fn refused_alike(source: &str, code: &str, message: &str, help: &str) {
    let dir = project(source);
    for args in [
        &["check", "main.cor"][..],
        &["run", "main.cor", "--target", "interp"],
        &["run", "main.cor", "--target", "native"],
    ] {
        let output = corvid(dir.path(), args);
        let text = said(&output);
        assert!(!output.status.success(), "`corvid {}` refuses it:\n{text}", args.join(" "));
        assert_eq!(text.matches("] error:").count(), 1, "one fault, said once, by `corvid {}`:\n{text}", args.join(" "));
        let (found_message, found_help) = refusal(&text, code);
        assert_eq!(found_message, format!("[{code}] error: {message}"), "`corvid {}`", args.join(" "));
        assert_eq!(found_help, help, "`corvid {}`", args.join(" "));
    }
}

/// Readiness 557: the interpreter printed 5 and a build failed with "no
/// variable for local `v` — compiler bug".
#[test]
fn a_pattern_name_read_after_the_match_is_refused_alike() {
    refused_alike(
        "agent main() -> Int:\n    r: Result<Int, Int> = Ok(4)\n    match r:\n        Ok(v) -> v\n        Err(v) -> v\n    return v + 1\n",
        "E0346",
        "`v` is read outside the match arm that binds it: the pattern on line 5 gives `v` a value for its own arm only, so here it holds nothing",
        "give the `match` a name and read that: `result = match ...:` with each arm ending in the value wanted, as in `Ok(v) -> v`",
    );
}

/// A later arm is another arm.
#[test]
fn a_pattern_name_read_in_another_arm_is_refused_alike() {
    refused_alike(
        "agent pick(r: Result<Int, String>) -> Int:\n    return match r:\n        Ok(v) if v > 10 -> 1\n        Err(e) -> e.length()\n        Ok(_) -> v + 100\n\nagent main() -> Int:\n    return pick(Ok(3))\n",
        "E0346",
        "`v` is read outside the match arm that binds it: the pattern on line 3 gives `v` a value for its own arm only, so here it holds nothing",
        "give the `match` a name and read that: `result = match ...:` with each arm ending in the value wanted, as in `Ok(v) -> v`",
    );
}

/// Readiness 555: the interpreter printed 5 (the pattern's 4, plus 1) and
/// a built program 101 (the 100 from before the `match`, plus 1).
#[test]
fn a_pattern_that_takes_a_name_of_the_body_is_refused_alike() {
    refused_alike(
        "agent main() -> Int:\n    r: Result<Int, Int> = Ok(4)\n    v = 100\n    match r:\n        Ok(v) -> v\n        Err(_) -> 0\n    return v + 1\n",
        "E0347",
        "this pattern binds `v`, and `v` already has a value here, given on line 3. A name a pattern binds is new and belongs to its match arm; it cannot take a name that is already in use",
        "give the pattern another name, and read that name inside the arm: for example `inner_v`",
    );
}

/// Inside a lambda the rule is the same: its parameter, and a name of the
/// body around it that it captures, are names already in use.
#[test]
fn a_pattern_inside_a_lambda_is_held_to_the_rule_alike() {
    refused_alike(
        "agent main() -> List<Int>:\n    pick = (x: Option<Int>) -> match x:\n        Some(x) -> x\n        None -> 0\n    return [Some(1), None].map(pick)\n",
        "E0347",
        "this pattern binds `x`, and `x` already has a value here, given on line 2. A name a pattern binds is new and belongs to its match arm; it cannot take a name that is already in use",
        "give the pattern another name, and read that name inside the arm: for example `inner_x`",
    );
    refused_alike(
        "agent main() -> List<Int>:\n    base = 10\n    pick = (x: Option<Int>) -> match x:\n        Some(base) -> base\n        None -> base\n    return [Some(1), None].map(pick)\n",
        "E0347",
        "this pattern binds `base`, and `base` already has a value here, given on line 2. A name a pattern binds is new and belongs to its match arm; it cannot take a name that is already in use",
        "give the pattern another name, and read that name inside the arm: for example `inner_base`",
    );
}

/// Arms that each bind names of their own: one name with two types in two
/// arms, beside a guarded arm, in a loop, in an arm of another `match`,
/// and inside a lambda that captures a name of the body around it,
/// whose own body native code lifts to an agent of its own. And the fix each refusal gives: the `match` has the name.
const ARM_NAMES: &str = r#"choice Shape:
    Circle(radius: Int)
    Box(width: Int, height: Int)

agent measure(r: Result<Int, String>) -> Int:
    return match r:
        Ok(v) if v > 10 -> v * 2
        Err(v) -> v.length()
        Ok(v) -> v + 100

agent area(s: Option<Shape>) -> Int:
    return match s:
        Some(Circle(n)) -> n * n * 3
        Some(Box(n, m)) -> n * m
        None -> 0

agent total(items: List<Result<Int, String>>) -> Int:
    sum = 0
    for item in items:
        sum = sum + match item:
            Ok(v) -> v
            Err(v) -> v.length()
    return sum

agent nested(r: Result<Option<Int>, String>) -> String:
    return match r:
        Ok(found) -> match found:
            Some(v) -> "found " + v.to_string()
            None -> "nothing"
        Err(v) -> "failed: " + v

agent stepped(r: Option<Int>, base: Int) -> List<Int>:
    tenfold = (x: Option<Int>) -> match x:
        Some(step) -> step * 10 + base
        None -> base
    return match r:
        Some(step) -> [1, 2].map(x -> x + step)
        None -> [Some(1), None, Some(2)].map(tenfold)

agent after(r: Result<Int, Int>) -> Int:
    v = match r:
        Ok(inner) -> inner
        Err(inner) -> 0 - inner
    return v + 1

agent sum_of(items: List<Int>) -> Int:
    sum = 0
    for item in items:
        sum = sum + item
    return sum

agent main() -> String:
    measured = measure(Ok(40)) + measure(Err("four")) + measure(Ok(3))
    areas = area(Some(Circle(2))) + area(Some(Box(3, 4))) + area(None)
    summed = total([Ok(5), Err("ab"), Ok(1)])
    nests = nested(Ok(Some(7))) + ", " + nested(Ok(None)) + ", " + nested(Err("no"))
    steps = sum_of(stepped(Some(5), 1)) + sum_of(stepped(None, 1))
    afters = after(Ok(4)) + after(Err(4))
    return measured.to_string() + "; " + areas.to_string() + "; " + summed.to_string() + "; " + nests + "; " + steps.to_string() + "; " + afters.to_string()
"#;

#[test]
fn arms_with_names_of_their_own_give_one_answer_on_both_engines() {
    let dir = project(ARM_NAMES);
    let interpreted = corvid(dir.path(), &["run", "main.cor", "--target", "interp"]);
    let native = corvid(dir.path(), &["run", "main.cor", "--target", "native"]);
    assert!(interpreted.status.success(), "the interpreter runs it:\n{}", said(&interpreted));
    assert!(native.status.success(), "native code runs it:\n{}", said(&native));
    // measure: 80 + 4 + 103; area: 12 + 12 + 0; total: 5 + 2 + 1;
    // stepped: (6 + 7) + (11 + 1 + 21); after: 5 + (-4 + 1).
    let expected = "187; 24; 8; found 7, nothing, failed: no; 46; 2";
    assert_eq!(String::from_utf8_lossy(&interpreted.stdout).trim(), expected);
    assert_eq!(String::from_utf8_lossy(&native.stdout).trim(), expected);
}
