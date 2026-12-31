//! A name keeps one type inside a branch or a loop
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

/// The errors of the kind a read after a loop gets.
fn exit_refusals(src: &str) -> Vec<(String, String)> {
    check(src)
        .errors
        .into_iter()
        .filter_map(|e| match e.kind {
            TypeErrorKind::LocalTypeDependsOnLoopExit { name, types } => Some((name, types)),
            _ => None,
        })
        .collect()
}

/// A `break` or `continue` between a name's two bindings in a loop body
/// leaves the earlier value after the loop: with an empty item, `return
/// word` returned the `Int` 0 from an agent declared to return a `String`.
#[test]
fn a_name_a_break_left_with_another_type_is_refused_after_the_loop() {
    let src = "agent last(items: List<String>) -> String:
    for item in items:
        word = 0
        if item == \"\":
            break
        word = item
    return word
";
    assert_eq!(exit_refusals(src), vec![("word".to_string(), "`Int` and `String`".to_string())]);
    assert!(refusals(src).is_empty(), "the bindings in the body are not refused");
    let src = "agent last(items: List<String>) -> String:
    for item in items:
        word = 0
        if item == \"\":
            continue
        word = item
    return word
";
    assert_eq!(exit_refusals(src).len(), 1, "a `continue` on the last pass leaves the `Int` too");
    // A break inside an inner loop leaves only that loop.
    let src = "agent last(rows: List<List<String>>) -> Int:
    total = 0
    for row in rows:
        for cell in row:
            word = 0
            if cell == \"\":
                break
            word = cell
        total = total + word.length()
    return total
";
    assert_eq!(exit_refusals(src).len(), 1, "read after the inner loop");
    // A name the inner loop left with two types, rebound after an outer
    // `break`, still holds the `Int` on the path that broke out.
    let src = "agent last(rows: List<List<String>>) -> String:
    for row in rows:
        for cell in row:
            word = 0
            if cell == \"\":
                break
            word = cell
        if row.length() > 3:
            break
        word = \"row\"
    return word
";
    assert_eq!(exit_refusals(src).len(), 1, "for:\n{src}");
}

/// What the `break` leaves matters only to a read after the loop: the
/// next pass binds the name first, and a name bound again after the loop
/// holds one type.
#[test]
fn a_name_retyped_around_a_break_checks_when_no_read_sees_the_other_type() {
    checks(
        "agent last(items: List<String>) -> String:
    for item in items:
        word = 0
        if item == \"\":
            break
        word = item
    return \"done\"
",
    );
    checks(
        "agent count(items: List<String>) -> Int:
    total = 0
    for item in items:
        word = 0
        if item == \"\":
            continue
        word = item
        total = total + word.length()
    return total
",
    );
    checks(
        "agent last(items: List<String>) -> String:
    for item in items:
        word = 0
        if item == \"\":
            break
        word = item
    word = \"after\"
    return word
",
    );
    // A `break` before the name is retyped leaves the type the end gives.
    // (A `while true` loop: after a loop that may run zero times, the name
    // may have no value at all, which `E0275` refuses.)
    checks(
        "agent last(items: List<String>) -> String:
    n = 0
    while true:
        word = 0
        word = \"pass \" + n.to_string()
        n = n + 1
        if n > items.length():
            break
    return word
",
    );
}

/// Mac's native parity programs (`codegen-cl/tests/parity/rebinding.rs`):
/// a name first bound inside the block takes another type in the block's
/// own straight-line code, as at the top level.
#[test]
fn a_name_first_bound_inside_a_block_may_change_type_there() {
    checks(
        "agent f() -> Int:\n    total = 5\n    if total > 1:\n        label = 1\n        label = \"n\" + total.to_string()\n        total = total + label.length()\n    return total\n",
    );
    checks(
        "agent f() -> Int:\n    total = 0\n    for n in [1, 22, 333]:\n        piece = n\n        piece = piece.to_string() + \"!\"\n        total = total + piece.length()\n    return total\n",
    );
    // Read after the `if`, it holds the one type the block's end gives,
    // or nothing when the block was skipped.
    checks(
        "agent f(flag: Bool) -> Int:\n    if flag:\n        label = 1\n        label = \"one\"\n    else:\n        label = \"none\"\n    return label.length()\n",
    );
    // A nested block it was bound before still keeps its type.
    let src = "agent f(flag: Bool) -> Int:\n    if flag:\n        word = 1\n        if flag:\n            word = \"deep\"\n    return 0\n";
    assert_eq!(
        refusals(src),
        vec![("word".to_string(), "Int".to_string(), "String".to_string(), "`if`".to_string())]
    );
    // An `else` keeps the type its `if` gave a name both bind.
    let src = "agent f(flag: Bool) -> Int:\n    if flag:\n        word = 1\n        word = \"one\"\n    else:\n        word = 2\n    return 0\n";
    assert_eq!(
        refusals(src),
        vec![("word".to_string(), "String".to_string(), "Int".to_string(), "`else`".to_string())]
    );
    // Arms a `match` gave two types, bound again in the same block,
    // hold one type from there.
    checks(
        "agent f(flag: Bool, r: Result<Int, String>) -> Int:\n    if flag:\n        n = match r:\n            Ok(v) -> 1\n            Err(v) -> 2\n        v = 5\n        return v\n    return 0\n",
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

/// A pattern's name is its arm's own: two arms may bind it to two types,
/// and each arm reads its own.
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

/// An arm's name is new each time the arm is checked: in a loop, in an
/// `if`, and beside a guarded arm that binds the same name with another
/// type, nothing is carried from one arm, or one pass, to another.
#[test]
fn an_arms_name_takes_nothing_from_another_arm_or_another_pass() {
    checks(
        "agent total(items: List<Result<Int, String>>, flag: Bool) -> Int:
    sum = 0
    for item in items:
        if flag:
            sum = sum + match item:
                Ok(v) -> v
                Err(v) -> v.length()
    return sum
",
    );
    checks(
        "agent pick(r: Result<Int, String>) -> Int:
    return match r:
        Ok(v) if v > 10 -> 1
        Err(v) -> v.length()
        Ok(v) -> v + 100
",
    );
}

/// A read of an arm's name outside the arm, and a pattern that takes a
/// name already in use, are the resolver's to refuse (`arm_names.rs` in
/// `corvid-resolve`), each once. Before, the first two checked and the
/// third was refused as a change of type (E0271).
#[test]
fn a_pattern_name_outside_its_arm_and_a_pattern_reusing_a_name_are_refused() {
    let codes = |src: &str| -> Vec<&'static str> { super::resolve_errors(src).iter().map(|e| e.kind.code()).collect() };
    assert_eq!(
        codes(
            "agent pick(r: Result<Int, Int>) -> Int:
    n = match r:
        Ok(v) -> 1
        Err(v) -> 2
    return v
"
        ),
        ["E0346"]
    );
    assert_eq!(
        codes(
            "agent pick(r: Result<Int, String>) -> Int:
    return match r:
        Ok(v) if v > 10 -> 1
        Ok(_) -> v + 100
        Err(_) -> 2
"
        ),
        ["E0346"]
    );
    assert_eq!(
        codes(
            "agent pick(found: Option<String>) -> Int:
    word = 1
    n = match found:
        Some(word) -> 0
        None -> 1
    return word
"
        ),
        ["E0347"]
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
