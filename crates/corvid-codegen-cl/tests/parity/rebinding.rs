//! A local bound again with a value of another type. The interpreter has
//! always run it; native code once read the new value through the old
//! one's slot. An `Int` and a `String` are both one machine word, so
//! rebinding an `Int` to a `String` released the number as if it were
//! text, and the built program was killed by a signal. Rebinding a
//! `String` to an `Int` leaked the text. Each binding of another type is
//! now a local of its own.

use super::{assert_parity, assert_parity_bool};

#[test]
fn a_number_bound_again_as_text_reads_the_text() {
    assert_parity_bool(
        "agent f() -> Bool:\n    word = 1\n    word = \"a\" + \"b\"\n    return word == \"ab\"\n",
        true,
    );
}

#[test]
fn text_bound_again_as_a_number_releases_the_text() {
    assert_parity(
        "agent f() -> Int:\n    word = \"a\" + \"b\"\n    word = 3\n    return word + 1\n",
        4,
    );
}

#[test]
fn a_local_retyped_twice_reads_its_last_value() {
    assert_parity(
        "agent f() -> Int:\n    x = 2\n    x = \"x\" + x.to_string()\n    x = x.length()\n    return x * 10\n",
        20,
    );
}

#[test]
fn a_parameter_bound_again_as_text_reads_the_text() {
    assert_parity_bool(
        "agent main() -> Bool:\n    return g(7)\n\nagent g(n: Int) -> Bool:\n    n = \"seven \" + n.to_string()\n    return n == \"seven 7\"\n",
        true,
    );
}

#[test]
fn a_local_retyped_inside_a_branch_is_read_there() {
    assert_parity(
        "agent f() -> Int:\n    total = 5\n    if total > 1:\n        label = 1\n        label = \"n\" + total.to_string()\n        total = total + label.length()\n    return total\n",
        7,
    );
}

#[test]
fn a_local_retyped_in_a_loop_body_is_new_each_pass() {
    assert_parity(
        "agent f() -> Int:\n    total = 0\n    for n in [1, 22, 333]:\n        piece = n\n        piece = piece.to_string() + \"!\"\n        total = total + piece.length()\n    return total\n",
        9,
    );
}

#[test]
fn a_function_made_before_a_local_is_retyped_keeps_the_old_value() {
    assert_parity(
        "agent f() -> Int:\n    step = 3\n    add: (Int) -> Int = n -> n + step\n    step = \"three\"\n    return add(1) + step.length()\n",
        9,
    );
}

#[test]
fn a_number_bound_again_as_a_yes_or_no_reads_it() {
    assert_parity_bool(
        "agent f() -> Bool:\n    ready = 0\n    ready = ready == 0\n    return ready\n",
        true,
    );
}

#[test]
fn a_none_filled_in_inside_a_branch_stays_one_local() {
    assert_parity(
        "agent f() -> Int:\n    found = None\n    if 2 > 1:\n        found = Some(41)\n    return found.unwrap_or(0) + 1\n",
        42,
    );
}

/// A name first bound inside a branch and given another type there is
/// read after the branch: the binding that ends the branch is the one the
/// read sees, on whichever path the run took.
#[test]
fn a_local_first_bound_and_retyped_in_a_branch_is_read_after_it() {
    let program = |start: i64| {
        format!(
            "agent f() -> Int:\n    total = {start}\n    if total > 1:\n        word = 1\n        word = \"ab\" + word.to_string()\n    else:\n        word = \"c\"\n    return word.length() * 10 + total\n"
        )
    };
    // The branch taken: `word` ends as "ab1".
    assert_parity(&program(5), 35);
    // The other path: `word` is "c".
    assert_parity(&program(0), 10);
}

/// Retyped twice in the branch, with a function made from the first value
/// before the rebinding: the function keeps the value it captured, and the
/// read after the branch sees the last binding.
#[test]
fn a_local_retyped_twice_in_a_branch_keeps_what_a_function_captured() {
    assert_parity(
        "agent f() -> Int:\n    total = 3\n    if total > 1:\n        word = 4\n        double = () -> word * 2\n        word = \"x\" + word.to_string()\n        word = [word, word]\n        total = total + double()\n    else:\n        word = [\"y\"]\n    return word.length() * 100 + total\n",
        211,
    );
}

/// The same inside a loop's body: each pass binds it afresh.
#[test]
fn a_local_first_bound_and_retyped_in_a_branch_inside_a_loop_is_read_after_the_branch() {
    assert_parity(
        "agent f() -> Int:\n    total = 0\n    for n in [1, 22, 333]:\n        if n > 5:\n            piece = n\n            piece = piece.to_string() + \"!\"\n        else:\n            piece = \"-\"\n        total = total + piece.length()\n    return total\n",
        8,
    );
}


/// First bound as text in both arms of a branch, then given a number
/// after the branch: the text the branch ends with is read before the
/// number replaces it, on either path. The block around the branch knows
/// the type the branch ends with, so the number is a binding of another
/// type there and gets a local of its own. Such a program once did not
/// build.
#[test]
fn a_local_bound_in_a_branch_and_retyped_after_it_reads_each_value() {
    let program = |start: i64| {
        format!(
            "agent f() -> Int:\n    total = {start}\n    if total > 1:\n        word = 1\n        word = \"ab\" + word.to_string()\n    else:\n        word = \"c\"\n    total = total + word.length() * 10\n    word = 1.5\n    if word > 1.0:\n        total = total + 1\n    return total\n"
        )
    };
    // `word` is "ab1", then 1.5.
    assert_parity(&program(5), 36);
    // `word` is "c", then 1.5.
    assert_parity(&program(0), 11);
}

/// A local first bound in a branch inside a branch, then given another type
/// after it in the outer branch, is first bound in the outer branch too:
/// its earlier bindings take a fresh local, and a read after the outer
/// branch names the binding that ends it.
#[test]
fn a_local_first_bound_in_an_inner_branch_and_retyped_in_the_outer_reads_each_value() {
    let program = |start: i64| {
        format!(
            "agent f() -> Int:\n    total = {start}\n    if total > 1:\n        if total > 3:\n            word = 1\n        else:\n            word = 2\n        word = word + 3\n        word = \"abc\" + word.to_string()\n    else:\n        word = \"d\"\n    return total + word.length() * 10\n"
        )
    };
    // `word` is 1, 4, then "abc4".
    assert_parity(&program(5), 45);
    // `word` is 2, 5, then "abc5".
    assert_parity(&program(2), 42);
    // `word` is "d".
    assert_parity(&program(0), 10);
}
