//! A name has a value before it is read (`checker/value_before_read.rs`).
//! Each refused program here passed the checker before: `corvid run`
//! stopped at the read with "local binding is unbound", and a build
//! refused it as a compiler bug.

use super::check;
use crate::errors::{TypeError, TypeErrorKind};

/// The refusals: (name, path) for each.
fn refusals(src: &str) -> Vec<(String, String)> {
    check(src)
        .errors
        .into_iter()
        .filter_map(|e| match e.kind {
            TypeErrorKind::LocalMayHaveNoValue { name, path, .. } => Some((name, path)),
            _ => None,
        })
        .collect()
}

fn refused_once(src: &str, name: &str, path: &str) {
    assert_eq!(refusals(src), vec![(name.to_string(), path.to_string())], "for:\n{src}");
}

fn checks(src: &str) {
    let errors = check(src).errors;
    assert!(errors.is_empty(), "expected no errors for:\n{src}\ngot {errors:?}");
}

fn the_refusal(src: &str) -> TypeError {
    check(src)
        .errors
        .into_iter()
        .find(|e| matches!(e.kind, TypeErrorKind::LocalMayHaveNoValue { .. }))
        .unwrap_or_else(|| panic!("no refusal for:\n{src}"))
}

const IF_WITHOUT_ELSE: &str = "agent pick(flag: Bool) -> Int:
    if flag:
        x = 7
    return x
";

#[test]
fn a_name_bound_only_inside_an_if_is_refused_after_it() {
    refused_once(IF_WITHOUT_ELSE, "x", "the `if` above gives it one only when its condition is true");
}

#[test]
fn the_error_names_the_read_the_path_and_what_to_do() {
    let error = the_refusal(IF_WITHOUT_ELSE);
    assert_eq!(error.kind.code(), "E0275");
    assert_eq!(
        error.kind.message(),
        "`x` may have no value here: the `if` above gives it one only when its condition is true"
    );
    assert_eq!(
        error.kind.hint().as_deref(),
        Some("give `x` a value before the `if`, such as `x = ...` with the value it should have otherwise, so every path to this line gives it one")
    );
    // The error points at the read, not the binding.
    let read = IF_WITHOUT_ELSE.rfind("x\n").unwrap();
    assert_eq!((error.span.start, error.span.end), (read, read + 1));
}

#[test]
fn a_name_the_else_does_not_bind_is_refused() {
    refused_once(
        "agent pick(flag: Bool) -> Int:
    if flag:
        x = 7
    else:
        y = 1
    return x
",
        "x",
        "the `if` above gives it one, but its `else` does not",
    );
}

#[test]
fn a_name_only_the_else_binds_is_refused() {
    refused_once(
        "agent pick(flag: Bool) -> Int:
    if flag:
        y = 1
    else:
        x = 7
    return x
",
        "x",
        "the `else` above gives it one, but the `if` branch before it does not",
    );
}

#[test]
fn a_name_one_nested_branch_leaves_without_a_value_is_refused() {
    refused_once(
        "agent pick(flag: Bool, other: Bool) -> Int:
    if flag:
        if other:
            x = 1
        else:
            x = 2
    else:
        if other:
            x = 3
    return x
",
        "x",
        "the `if` above gives it one, but its `else` does not",
    );
}

#[test]
fn a_name_only_some_arms_bind_is_refused_after_the_match() {
    refused_once(
        "agent pick(r: Result<Int, String>) -> Int:
    n = match r:
        Ok(v) -> 1
        Err(_) -> 0
    return v + n
",
        "v",
        "an arm of the `match` above does not give it one",
    );
}

#[test]
fn a_name_bound_in_a_for_body_is_refused_after_the_loop() {
    refused_once(
        "agent last_of(xs: List<Int>) -> Int:
    for item in xs:
        last = item
    return last
",
        "last",
        "only the `for` loop above gives it one, and a loop may run zero times",
    );
}

#[test]
fn the_loop_variable_is_refused_after_the_loop() {
    refused_once(
        "agent last_of(xs: List<Int>) -> Int:
    for item in xs:
        pass
    return item
",
        "item",
        "only the `for` loop above gives it one, and a loop may run zero times",
    );
}

#[test]
fn a_name_bound_before_a_break_is_still_refused_after_a_for_loop() {
    refused_once(
        "agent first_of(xs: List<Int>) -> Int:
    for item in xs:
        found = item
        break
    return found
",
        "found",
        "only the `for` loop above gives it one, and a loop may run zero times",
    );
}

#[test]
fn a_name_bound_in_a_while_body_is_refused_after_the_loop() {
    refused_once(
        "agent count_down(n: Int) -> Int:
    left = n
    while left > 0:
        seen = left
        left = left - 1
    return seen
",
        "seen",
        "only the `while` loop above gives it one, and a loop may run zero times",
    );
}

#[test]
fn a_break_before_the_binding_in_a_while_true_loop_is_refused() {
    refused_once(
        "agent settle(n: Int) -> Int:
    while true:
        if n > 3:
            break
        result = n
        break
    return result
",
        "result",
        "a `break` leaves the `while true` loop above before it is given one",
    );
}

#[test]
fn a_while_true_loop_that_binds_before_every_break_is_accepted() {
    checks(
        "agent settle(n: Int) -> Int:
    while true:
        if n > 3:
            result = 3
            break
        result = n
        break
    return result
",
    );
}

#[test]
fn a_compound_assignment_reads_the_name_and_is_refused() {
    refused_once(
        "agent tally(flag: Bool) -> Int:
    if flag:
        total = 1
    total += 1
    return 0
",
        "total",
        "the `if` above gives it one only when its condition is true",
    );
}

#[test]
fn a_record_written_with_a_shorthand_field_reads_the_name() {
    refused_once(
        "type Point:
    x: Int

agent make(flag: Bool) -> Point:
    if flag:
        x = 1
    return Point { x }
",
        "x",
        "the `if` above gives it one only when its condition is true",
    );
}

#[test]
fn the_fault_is_said_once_and_the_rest_is_still_checked() {
    let checked = check(
        "agent pick(flag: Bool) -> Int:
    if flag:
        x = 7
    y = x + x
    label: String = 5
    return y
",
    );
    let refused = checked.errors.iter().filter(|e| matches!(e.kind, TypeErrorKind::LocalMayHaveNoValue { .. })).count();
    assert_eq!(refused, 1, "{:?}", checked.errors);
    assert_eq!(checked.errors.len(), 2, "the mistake after it is still found: {:?}", checked.errors);
}

#[test]
fn a_name_both_sides_bind_is_accepted() {
    checks(
        "agent pick(flag: Bool) -> Int:
    if flag:
        x = 7
    else:
        x = 8
    return x
",
    );
}

#[test]
fn a_branch_that_returns_does_not_leave_a_name_without_a_value() {
    checks(
        "agent pick(flag: Bool) -> Int:
    if flag:
        x = 7
    else:
        return 0
    return x
",
    );
    checks(
        "agent pick(flag: Bool) -> Int:
    if flag:
        return 0
    else:
        x = 7
    return x
",
    );
}

#[test]
fn a_name_bound_after_an_early_return_is_accepted() {
    checks(
        "agent pick(flag: Bool) -> Int:
    if not flag:
        return 0
    x = 7
    return x
",
    );
}

#[test]
fn a_continue_does_not_leave_a_name_without_a_value_later_in_the_body() {
    checks(
        "agent total_of(xs: List<Int>) -> Int:
    total = 0
    for item in xs:
        if item < 0:
            continue
        else:
            kept = item
        total = total + kept
    return total
",
    );
}

#[test]
fn a_name_bound_before_the_branch_is_accepted() {
    checks(
        "agent pick(flag: Bool) -> Int:
    x = 0
    if flag:
        x = 7
    return x
",
    );
}

#[test]
fn a_parameter_bound_again_in_a_branch_is_accepted() {
    checks(
        "agent pick(x: Int, flag: Bool) -> Int:
    if flag:
        x = 7
    return x
",
    );
}

#[test]
fn a_name_every_arm_binds_is_accepted_after_the_match() {
    checks(
        "agent pick(r: Result<Int, Int>) -> Int:
    n = match r:
        Ok(v) -> 1
        Err(v) -> 0
    return v + n
",
    );
}

#[test]
fn a_name_read_inside_its_own_arm_is_accepted() {
    checks(
        "agent pick(r: Result<Int, String>) -> Int:
    return match r:
        Ok(v) -> v + 1
        Err(_) -> 0
",
    );
}

#[test]
fn a_name_bound_earlier_in_a_loop_body_is_accepted_later_in_it() {
    checks(
        "agent doubled(xs: List<Int>) -> Int:
    total = 0
    for item in xs:
        twice = item * 2
        total = total + twice
    return total
",
    );
}

/// A later arm reading a name an earlier guarded arm's pattern bound is
/// the matrix rule's (E0274): this rule does not report it a second time.
#[test]
fn a_later_arm_reading_an_earlier_arms_name_is_left_to_the_matrix_rule() {
    let found = refusals(
        "agent pick(r: Result<Int, String>) -> Int:
    return match r:
        Ok(v) if v > 10 -> 1
        Ok(_) -> v
        Err(_) -> 0
",
    );
    assert!(found.is_empty(), "{found:?}");

    // Where the earlier pattern need not have matched, the read is refused
    // once, by the matrix rule.
    let codes: Vec<&str> = check(
        "agent pick(r: Result<Int, String>) -> Int:
    return match r:
        Ok(v) if v > 10 -> 1
        _ -> v
",
    )
    .errors
    .iter()
    .map(|e| e.kind.code())
    .collect();
    assert_eq!(codes, ["E0274"]);
}
