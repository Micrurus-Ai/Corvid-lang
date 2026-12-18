//! `try ... else failure -> ...` in the checker: the fallback reads the
//! caught outage as a `Failure`, matches on its `FailureKind`, and the
//! name is bound in the fallback alone (failure values FV-1).

use super::check;
use crate::errors::TypeErrorKind;

fn kinds(src: &str) -> Vec<TypeErrorKind> {
    check(src).errors.into_iter().map(|e| e.kind).collect()
}

const SEARCH: &str = "\
type Results:
    titles: List<String>
    notice: String

tool find_titles(term: String) -> List<String>

agent search(term: String) -> Results:
    return try Results(find_titles(term), \"\") timeout 2000 else failure -> Results([], notice_for(failure))

agent notice_for(failure: Failure) -> String:
    return match failure.kind:
        Timeout -> \"Search is taking too long. Try again in a moment.\"
        Unusable -> \"Search returned something we could not read.\"
        _ -> \"Search is unavailable right now.\"
";

#[test]
fn the_proposals_search_program_checks() {
    let checked = check(SEARCH);
    assert!(checked.errors.is_empty(), "got {:?}", checked.errors);
}

#[test]
fn a_fallback_reads_the_failures_fields_by_their_types() {
    let checked = check(
        "tool lookup(term: String) -> String

agent describe(term: String) -> String:
    return try lookup(term) else failure -> failure.call + \": \" + failure.message
",
    );
    assert!(checked.errors.is_empty(), "got {:?}", checked.errors);

    let errors = kinds(
        "tool lookup(term: String) -> String

agent describe(term: String) -> String:
    return try lookup(term) else failure -> failure.reason
",
    );
    assert!(
        errors.iter().any(|k| matches!(k, TypeErrorKind::UnknownField { struct_name, field, .. }
            if struct_name == "Failure" && field == "reason")),
        "got {errors:?}"
    );
}

#[test]
fn a_match_on_the_kind_must_cover_every_kind() {
    let errors = kinds(
        "agent notice(failure: Failure) -> String:
    return match failure.kind:
        Timeout -> \"slow\"
        Tool -> \"down\"
",
    );
    assert!(
        errors.iter().any(|k| matches!(k, TypeErrorKind::NonExhaustiveMatch { .. })),
        "Model, Database and Unusable are missing: {errors:?}"
    );

    let checked = check(
        "agent notice(failure: Failure) -> String:
    return match failure.kind:
        Tool -> \"a tool failed\"
        Model -> \"the model failed\"
        Database -> \"the database failed\"
        Timeout -> \"it took too long\"
        Unusable -> \"the answer did not fit\"
",
    );
    assert!(checked.errors.is_empty(), "every kind covered: {:?}", checked.errors);
}

#[test]
fn a_kind_is_not_a_pattern_for_another_type() {
    let errors = kinds(
        "agent label(n: Int) -> String:
    return match n:
        Timeout -> \"never\"
        _ -> \"any\"
",
    );
    assert!(
        errors.iter().any(|k| matches!(k, TypeErrorKind::TypeMismatch { got, .. } if got.contains("Timeout"))),
        "got {errors:?}"
    );
}

#[test]
fn a_programs_own_variant_keeps_its_name() {
    // A program that already names a variant `Timeout` matches its own
    // type as before; the built-in kind only fills names nothing else
    // claims.
    let checked = check(
        "type Wait:
    | Timeout
    | Ready

agent label(wait: Wait) -> String:
    return match wait:
        Timeout -> \"too slow\"
        Ready -> \"done\"
",
    );
    assert!(checked.errors.is_empty(), "got {:?}", checked.errors);
}

#[test]
fn the_failure_is_bound_in_the_fallback_alone() {
    let errors = super::resolve_errors(
        "tool lookup(term: String) -> String

agent describe(term: String) -> String:
    found = try lookup(term) else failure -> failure.message
    return failure.message
",
    );
    assert!(
        errors.iter().any(|e| matches!(&e.kind, corvid_resolve::ResolveErrorKind::UndefinedName(name) if name == "failure")),
        "got {errors:?}"
    );
}

#[test]
fn a_failure_is_made_only_by_a_caught_outage() {
    let errors = kinds(
        "agent make() -> Int:
    f = Failure
    return 0
",
    );
    assert!(
        errors.iter().any(|k| matches!(k, TypeErrorKind::TypeAsValue { name } if name == "Failure")),
        "got {errors:?}"
    );
}

#[test]
fn a_failure_is_sent_as_json_but_never_read_from_it() {
    let checked = check(
        "agent show(failure: Failure) -> String:
    return failure.to_json()
",
    );
    assert!(checked.errors.is_empty(), "a route or a reply may send a failure: {:?}", checked.errors);
    let errors = kinds(
        "type Saved:
    failure: Failure

agent read(text: String) -> Int:
    saved = Saved.from_json(text)
    return 0
",
    );
    assert!(format!("{errors:?}").contains("caught outage"), "only a caught outage makes one: {errors:?}");
}
