//! A `match` that leaves a case out is told which case.
//!
//! An AI tester on 0.2.4 removed the `Some(Other)` arm from a match on an
//! `Option<Kind>` and was told it lacked `Some(_)`, which it had three
//! of. The case is now named as an arm would write it.

use corvid_driver::compile_to_ir;

const KIND: &str = "choice Kind:\n    Travel\n    Meals\n    Other\n\n";

fn missing(source: &str) -> String {
    let errors = compile_to_ir(source).expect_err("the match leaves a case out");
    let found: Vec<&str> = errors.iter().map(|e| e.message.as_str()).filter(|m| m.starts_with("non-exhaustive match")).collect();
    assert_eq!(found.len(), 1, "one error about the match in:\n{source}\n{errors:#?}");
    found[0].to_string()
}

#[test]
fn the_one_case_left_out_of_a_payload_is_named() {
    let source = format!(
        "{KIND}agent label(kind: Option<Kind>) -> String:\n    return match kind:\n        None -> \"none\"\n        Some(Travel) -> \"travel\"\n        Some(Meals) -> \"meals\"\n"
    );
    assert_eq!(missing(&source), "non-exhaustive match: missing `Some(Other)`");
}

#[test]
fn every_case_left_out_is_named() {
    let both = format!("{KIND}agent label(kind: Option<Kind>) -> String:\n    return match kind:\n        Some(Travel) -> \"travel\"\n");
    assert_eq!(missing(&both), "non-exhaustive match: missing `Some(Meals)` and `None`");

    let variants = format!("{KIND}agent label(kind: Kind) -> String:\n    return match kind:\n        Travel -> \"travel\"\n");
    assert_eq!(missing(&variants), "non-exhaustive match: missing `Meals` and `Other`");

    let boolean = "agent label(ready: Bool) -> String:\n    return match ready:\n        true -> \"ready\"\n";
    assert_eq!(missing(boolean), "non-exhaustive match: missing `false`");
}

#[test]
fn a_case_inside_a_result_is_named_with_what_holds_it() {
    let source = format!(
        "{KIND}agent label(kind: Result<Kind, String>) -> String:\n    return match kind:\n        Ok(Travel) -> \"travel\"\n        Ok(Meals) -> \"meals\"\n        Err(why) -> why\n"
    );
    assert_eq!(missing(&source), "non-exhaustive match: missing `Ok(Other)`");
}

/// A number has no last case to name: the match needs an arm for
/// everything else, and is told so as before.
#[test]
fn a_number_still_needs_an_arm_for_everything_else() {
    let source = "agent label(n: Int) -> String:\n    return match n:\n        1 -> \"one\"\n";
    assert_eq!(missing(source), "non-exhaustive match: missing a catch-all arm (`_ -> ...` or a binding)");
}

#[test]
fn a_whole_match_has_no_error() {
    let source = format!(
        "{KIND}agent label(kind: Option<Kind>) -> String:\n    return match kind:\n        None -> \"none\"\n        Some(Travel) -> \"travel\"\n        Some(_) -> \"other\"\n"
    );
    assert!(compile_to_ir(&source).is_ok());
}
