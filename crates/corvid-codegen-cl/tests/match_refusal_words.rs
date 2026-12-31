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
/// naming the side by when it is chosen, not by its pattern. Nothing a
/// branch of `a if condition else b` can hold on its line is refused any
/// more, so the `match` on a `Bool` it is parsed as holds the test, with a
/// `match` on a list, which native code does not run, as one side.
const TRUE_SIDE: &str = r#"
agent pick(xs: List<Int>, wide: Bool) -> Int:
    return match wide:
        true -> match xs:
            _ -> 1
        _ -> 0
"#;

const FALSE_SIDE: &str = r#"
agent pick(xs: List<Int>, wide: Bool) -> Int:
    return match wide:
        true -> 0
        _ -> match xs:
            _ -> 1
"#;

#[test]
fn a_refused_choice_between_two_values_names_the_side_by_when_it_is_chosen() {
    let chosen = check_words(TRUE_SIDE);
    assert_eq!(
        chosen,
        "a choice between two values (`a if condition else b`, or a `match` on a `Bool`) where the value when it is true holds another `match`, which native code does not run there yet"
    );
    let refused = refusal_of(TRUE_SIDE);
    assert!(refused.contains(&chosen), "the code generator and the check give the same words: {refused}");
    assert_eq!(check_words(FALSE_SIDE), chosen.replace("when it is true", "when it is false"), "`_` is the side no other arm names");
}

