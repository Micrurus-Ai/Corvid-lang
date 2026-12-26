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

/// A later arm is tried only when every earlier arm failed. An arm that
/// matched with no guard ran, and a pattern binds its names only when it
/// matches whole, so only an earlier arm whose guard failed hands a later
/// arm its binding. Here that is the guarded `Ok(v)`, an `Int`, never the
/// `String` the unguarded `Err(v)` binds.
#[test]
fn a_later_arm_reads_the_name_only_a_guarded_arm_hands_it() {
    let src = "agent pick(r: Result<Int, String>) -> Int:
    return match r:
        Ok(v) if v > 10 -> 1
        Err(v) -> 2
        Ok(_) -> v + 100
";
    checks(src);
    // It is read as the `Int`, not as the last arm's `String`.
    let src = "agent pick(r: Result<Int, String>) -> Int:
    return match r:
        Ok(v) if v > 10 -> 1
        Err(v) -> 2
        Ok(_) -> v.length()
";
    assert!(!check(src).errors.is_empty(), "an `Int` has no `length`, for:\n{src}");
    // Two guarded arms that give it one type, each read in a later arm.
    checks(
        "agent pick(r: Result<Int, Int>) -> Int:
    return match r:
        Ok(n) if n > 10 -> 1
        Err(n) if n > 10 -> 2
        _ -> n
",
    );
}

/// What stays refused: guarded arms that give the name two types, a name
/// an earlier `match` left with another type, and a read after the
/// `match`, where every arm can hand it on.
#[test]
fn a_later_arm_is_refused_where_the_arms_that_hand_it_on_differ() {
    let src = "agent pick(r: Result<Int, String>) -> Int:
    return match r:
        Ok(v) if v > 10 -> 1
        Err(v) if v == \"stop\" -> 2
        Ok(_) -> 3
        Err(_) -> v.length()
";
    assert_eq!(read_refusals(src), vec![("v".to_string(), "`Int` and `String`".to_string())]);
    let src = "agent pick(first: Result<String, String>, r: Result<Int, String>) -> Int:
    a = match first:
        Ok(v) -> 1
        Err(e) -> 2
    return match r:
        Ok(v) if v > 10 -> a
        _ -> v + 1
";
    assert_eq!(read_refusals(src), vec![("v".to_string(), "`String` and `Int`".to_string())]);
    let src = "agent pick(r: Result<Int, String>) -> Int:
    n = match r:
        Ok(v) if v > 10 -> 1
        Err(v) -> 2
        Ok(_) -> v + 100
    return v
";
    assert_eq!(read_refusals(src), vec![("v".to_string(), "`Int` and `String`".to_string())]);
}

/// The names refused as having no value in an arm.
fn no_value_refusals(src: &str) -> Vec<String> {
    check(src)
        .errors
        .into_iter()
        .filter_map(|e| match e.kind {
            TypeErrorKind::LocalMayHaveNoValueInArm { name } => Some(name),
            _ => None,
        })
        .collect()
}

/// A name only an earlier arm's pattern gives a value has none in a later
/// arm that a value can reach without that pattern matching. These passed
/// the checker before, and `corvid run` stopped with "local binding is
/// unbound" when the arm ran that way.
#[test]
fn a_later_arm_reading_a_name_no_arm_on_its_way_bound_is_refused() {
    // Only an unguarded arm binds it, and an arm that matched with no
    // guard ran: the `Err` arm never finds `v`.
    let src = "agent pick(r: Result<Int, String>) -> Int:
    return match r:
        Ok(v) -> 1
        Err(e) -> v + 100
";
    assert_eq!(no_value_refusals(src), vec!["v".to_string()]);
    // An `Err` reaches `_` without passing `Ok(v)`.
    let src = "agent pick(r: Result<Int, String>) -> Int:
    return match r:
        Ok(v) if v > 10 -> 1
        _ -> v + 100
";
    assert_eq!(no_value_refusals(src), vec!["v".to_string()]);
    // Each guarded arm takes only some of the values the last one does.
    let src = "agent pick(r: Option<Int>) -> Int:
    return match r:
        Some(1) if 2 > 1 -> 1
        Some(v) if v > 10 -> 2
        None -> 0
        Some(2) -> 3
        Some(_) -> v
";
    assert_eq!(no_value_refusals(src), Vec::<String>::new(), "every `Some` passed `Some(v)`");
    let src = "agent pick(r: Option<Int>) -> Int:
    return match r:
        Some(5) if 2 > 1 -> 1
        Some(n) -> n
        None -> 0
";
    assert!(no_value_refusals(src).is_empty(), "nothing reads a name it was not given");
}

/// Where every value the arm takes passed an earlier pattern that binds
/// the name and whose guard failed, the name has that value.
#[test]
fn a_later_arm_reads_a_name_every_value_on_its_way_bound() {
    // `Ok(_)` takes only values `Ok(v)` took.
    checks(
        "agent pick(r: Result<Int, String>) -> Int:
    return match r:
        Ok(v) if v > 10 -> 1
        Ok(_) -> v + 100
        Err(_) -> 2
",
    );
    // `_` takes what `Err(_)` did not: only an `Ok`, which passed `Ok(v)`.
    checks(
        "agent pick(r: Result<Int, String>) -> Int:
    return match r:
        Ok(v) if v > 10 -> 1
        Err(_) -> 2
        _ -> v + 100
",
    );
    // A name with a value before the `match` always has one.
    checks(
        "agent pick(r: Result<Int, Int>) -> Int:
    n = 7
    return match r:
        Ok(n) if n > 10 -> 1
        _ -> n
",
    );
    // Bound again in the arm, it has that value.
    checks(
        "agent pick(r: Result<Int, String>) -> Int:
    return match r:
        Ok(v) if v > 10 -> 1
        Err(v) -> v.length()
        _ -> 0
",
    );
}
