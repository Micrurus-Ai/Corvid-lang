//! When the code generator refuses a `match`, it says which `match`, which
//! arm and why, in the words `corvid check --native` gives for the same
//! program. The check refuses such a program first, so these words reach
//! a person only when the two disagree, which is a bug in Corvid; even
//! then they name what to change.

use corvid_codegen_cl::{compile_to_object, result_match};
use corvid_ir::{lower, IrExprKind, IrFile, IrStmt};
use corvid_resolve::resolve;
use corvid_syntax::{lex, parse_file};
use corvid_types::typecheck;

fn ir_of(src: &str) -> IrFile {
    let tokens = lex(src).expect("lex");
    let (file, parse_errors) = parse_file(&tokens);
    assert!(parse_errors.is_empty(), "parse errors: {parse_errors:?}");
    let resolved = resolve(&file);
    assert!(resolved.errors.is_empty(), "resolve errors: {:?}", resolved.errors);
    let checked = typecheck(&file, &resolved);
    assert!(checked.errors.is_empty(), "type errors: {:?}", checked.errors);
    lower(&file, &resolved, &checked)
}

/// The code generator's refusal of `src`, built as a program's object
/// without the driver's check in front of it. A library lifts every arm
/// that can fail into a function of its own, so it is built as the
/// program `corvid check --native` checks.
fn refusal_of(src: &str) -> String {
    let ir = ir_of(src);
    let dir = tempfile::tempdir().expect("tempdir");
    let object = dir.path().join("refused.o");
    let error = compile_to_object(&ir, "refused", &object, None, None, None, false).expect_err("the code generator refuses this match");
    error.to_string()
}

/// The words the check gives for the first `match` an agent returns.
fn check_words(src: &str) -> String {
    let ir = ir_of(src);
    let agent = ir.agents.iter().find(|agent| agent.name == "pick").expect("pick is an agent");
    let found = agent.body.stmts.iter().find_map(|stmt| match stmt {
        IrStmt::Return { value: Some(value), .. } => match &value.kind {
            IrExprKind::Match { scrutinee, arms } => Some(result_match::match_refusal(&scrutinee.ty, &scrutinee.ty.display_name(), arms)),
            _ => None,
        },
        _ => None,
    });
    found.expect("pick returns a match")
}

const MATCH_ON_A_LIST: &str = r#"
agent pick(xs: List<Int>) -> Int:
    return match xs:
        _ -> 1
"#;

#[test]
fn a_refused_match_names_what_it_matches_as_the_check_does() {
    let refusal = refusal_of(MATCH_ON_A_LIST);
    assert!(!refusal.contains("this match requires the interpreter"), "the refusal says which match and why: {refusal}");
    assert!(refusal.contains("a `match` on `List<Int>`"), "the refusal names what is matched: {refusal}");
    assert!(refusal.contains(&check_words(MATCH_ON_A_LIST)), "the code generator and the check give the same words: {refusal}");
}

/// `a if condition else b` is a `match` on a `Bool` once parsed, and the
/// refusal says what is true of both forms: a choice between two values,
/// naming the side by when it is chosen, not by its pattern.
const CHOICE: &str = r#"
agent parsed(text: String) -> Result<Int, String>:
    return Ok(text.length())

agent pick(text: String, wide: Bool) -> Result<Int, String>:
    return Ok(parsed(text)? + 1) if wide else Ok(0)
"#;

const MATCH_ON_A_BOOL: &str = r#"
agent parsed(text: String) -> Result<Int, String>:
    return Ok(text.length())

agent pick(text: String, wide: Bool) -> Result<Int, String>:
    return match wide:
        true -> Ok(0)
        _ -> Ok(parsed(text)? + 1)
"#;

#[test]
fn a_refused_choice_between_two_values_is_named_as_either_form_is_written() {
    let chosen = check_words(CHOICE);
    assert_eq!(
        chosen,
        "a choice between two values (`a if condition else b`, or a `match` on a `Bool`) where the value when it is true passes a failure on with `?`, which native code does not run there yet"
    );
    assert!(refusal_of(CHOICE).contains(&chosen), "the code generator and the check give the same words");
    assert_eq!(check_words(MATCH_ON_A_BOOL), chosen.replace("when it is true", "when it is false"), "`_` is the side no other arm names");
}

/// `?` in an arm passes a failure on from the agent that wrote it. A
/// library lifts an arm that can fail into an agent of its own, where
/// that `?` would return from the lifted agent: the arm would take the
/// failure as its value and `named` would go on to return `Ok(7)`, where
/// the interpreter returns the failure. Such an arm is not lifted, so a
/// library refuses it by name as a program does.
const A_FAILURE_PASSED_ON_IN_AN_ARM: &str = r#"
agent parsed(text: String) -> Result<Int, String>:
    if text == "":
        return Err("empty")
    return Ok(text.length())

agent named(text: String) -> Result<Int, String>:
    found = Some(text)
    r = match found:
        Some(t) -> Ok(parsed(t)? * 2)
        None -> Ok(0)
    return Ok(7)
"#;

#[test]
fn a_library_refuses_a_failure_passed_on_in_an_arm_and_does_not_swallow_it() {
    let ir = ir_of(A_FAILURE_PASSED_ON_IN_AN_ARM);
    let dir = tempfile::tempdir().expect("tempdir");
    let object = dir.path().join("library.o");
    let refusal = compile_to_object(&ir, "library", &object, None, None, None, true)
        .expect_err("a library refuses `?` in an arm, which would otherwise end only the arm")
        .to_string();
    assert!(refusal.contains("passes a failure on with `?`"), "the refusal names the `?`: {refusal}");
}
