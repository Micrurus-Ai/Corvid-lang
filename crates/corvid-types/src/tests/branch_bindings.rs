//! A name keeps one type inside a branch, a loop or a match arm
//! (`checker/branch_bindings.rs`). Each refused program here passed the
//! checker before and could return a value of the wrong type.

use super::check;
use crate::errors::TypeErrorKind;

/// The refusals: (name, held, given, block) for each.
fn refusals(src: &str) -> Vec<(String, String, String, String)> {
    check(src)
        .errors
        .into_iter()
        .filter_map(|e| match e.kind {
            TypeErrorKind::LocalChangesTypeInBlock { name, held, given, block } => Some((name, held, given, block)),
            _ => None,
        })
        .collect()
}

fn refused_once(src: &str, block: &str) {
    let found = refusals(src);
    assert_eq!(
        found,
        vec![("word".to_string(), "Int".to_string(), "String".to_string(), block.to_string())],
        "for:\n{src}"
    );
}

fn checks(src: &str) {
    let errors = check(src).errors;
    assert!(errors.is_empty(), "expected no errors for:\n{src}\ngot {errors:?}");
}

/// With `flag` false the agent returned the `Int` 1 from an agent
/// declared to return a `String`.
#[test]
fn a_name_given_another_type_inside_an_if_is_refused() {
    refused_once(
        "agent pick(flag: Bool) -> String:
    word = 1
    if flag:
        word = \"a\" + \"b\"
    return word
",
        "`if`",
    );
}

#[test]
fn a_name_given_another_type_inside_an_else_is_refused() {
    refused_once(
        "agent pick(flag: Bool) -> String:
    word = 1
    if flag:
        word = 2
    else:
        word = \"b\"
    return \"done\"
",
        "`else`",
    );
}

/// The read before the new binding runs again on the next pass and finds
/// the `String`.
#[test]
fn a_name_given_another_type_inside_a_loop_is_refused() {
    refused_once(
        "agent count(items: List<String>) -> Int:
    word = 1
    total = 0
    for item in items:
        total = total + word
        word = item
    return total
",
        "`for` loop",
    );
    refused_once(
        "agent count(n: Int) -> Int:
    word = 1
    total = 0
    while total < n:
        total = total + word
        word = \"again\"
    return total
",
        "`while` loop",
    );
}

/// A `break` or `continue` part way through the body leaves the earlier
/// value behind, even for a name first bound inside the loop.
#[test]
fn a_name_retyped_part_way_through_a_loop_with_break_is_refused() {
    refused_once(
        "agent last(items: List<String>) -> String:
    for item in items:
        word = 0
        if item == \"\":
            break
        word = item
    return \"done\"
",
        "`for` loop",
    );
}

#[test]
fn a_name_given_another_type_inside_a_nested_branch_is_refused() {
    refused_once(
        "agent pick(flag: Bool, other: Bool) -> String:
    word = 1
    if flag:
        word = 2
        if other:
            word = \"deep\"
    return \"done\"
",
        "`if`",
    );
}

/// A pattern binds a name as `=` does; an arm that does not run leaves the
/// earlier value.
#[test]
fn a_name_a_match_arm_binds_with_another_type_is_refused() {
    refused_once(
        "agent pick(found: Option<String>) -> Int:
    word = 1
    n = match found:
        Some(word) -> 0
        None -> 1
    return word
",
        "match arm",
    );
}

#[test]
fn the_same_name_bound_to_two_types_by_two_arms_is_refused() {
    let found = refusals(
        "agent pick(r: Result<Int, String>) -> Int:
    n = match r:
        Ok(v) -> 1
        Err(v) -> 2
    return v
",
    );
    assert_eq!(
        found,
        vec![("v".to_string(), "Int".to_string(), "String".to_string(), "match arm".to_string())]
    );
}

/// What stays allowed: the same type inside a block, straight-line code
/// taking another type, a new name inside the block, and a list that
/// starts empty and grows in a loop.
#[test]
fn correct_programs_still_check() {
    checks(
        "agent pick(flag: Bool) -> String:
    word = \"a\"
    if flag:
        word = \"b\"
    else:
        word = \"c\"
    return word
",
    );
    checks(
        "agent pick(flag: Bool) -> String:
    word = 1
    word = \"now text\"
    return word
",
    );
    checks(
        "agent pick(flag: Bool) -> String:
    word = 1
    if flag:
        text = \"a\" + \"b\"
        return text
    return \"none\"
",
    );
    checks(
        "agent pick(items: List<Int>) -> List<Int>:
    kept = []
    for item in items:
        kept = kept + [item]
    return kept
",
    );
    checks(
        "agent pick(flag: Bool) -> String:
    if flag:
        result = \"yes\"
    else:
        result = \"no\"
    return result
",
    );
    checks(
        "agent pick(r: Result<Int, String>) -> Int:
    return match r:
        Ok(v) -> v
        Err(reason) -> 0
",
    );
}
