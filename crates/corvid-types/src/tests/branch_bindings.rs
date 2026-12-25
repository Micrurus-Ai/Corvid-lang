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

/// A name new to the `match` is each arm's own: two arms may bind it to two
/// types, and each arm reads its own.
#[test]
fn two_arms_may_bind_one_new_name_to_two_types() {
    checks(
        "agent size(r: Result<String, Int>) -> Int:
    return match r:
        Ok(v) -> v.length()
        Err(v) -> v + 0
",
    );
    // A later `match` may bind the same name afresh, to another type.
    checks(
        "agent size(first: Result<Int, String>, second: Result<String, String>) -> Int:
    a = match first:
        Ok(v) -> v
        Err(e) -> 0
    b = match second:
        Ok(v) -> v.length()
        Err(e) -> e.length()
    return a + b
",
    );
}

/// The errors of the kind a read outside the arms gets.
fn read_refusals(src: &str) -> Vec<(String, String)> {
    check(src)
        .errors
        .into_iter()
        .filter_map(|e| match e.kind {
            TypeErrorKind::LocalTypeDependsOnArm { name, types } => Some((name, types)),
            _ => None,
        })
        .collect()
}

/// After the `match`, a name its arms gave two types could hold either:
/// with `r` an `Err`, `return v` returned the `String`.
#[test]
fn a_name_two_arms_gave_two_types_is_refused_after_the_match() {
    let src = "agent pick(r: Result<Int, String>) -> Int:
    n = match r:
        Ok(v) -> 1
        Err(v) -> 2
    return v
";
    assert_eq!(read_refusals(src), vec![("v".to_string(), "`Int` and `String`".to_string())]);
    assert!(refusals(src).is_empty(), "the arms themselves are not refused");
    // Bound again outside every block, it holds one type from there.
    checks(
        "agent pick(r: Result<Int, String>) -> Int:
    n = match r:
        Ok(v) -> 1
        Err(v) -> 2
    v = 5
    return v
",
    );
    // A name the arms gave one type is read after the `match` as before.
    checks(
        "agent pick(r: Result<Int, Int>) -> Int:
    n = match r:
        Ok(v) -> 1
        Err(v) -> 2
    return v
",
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
