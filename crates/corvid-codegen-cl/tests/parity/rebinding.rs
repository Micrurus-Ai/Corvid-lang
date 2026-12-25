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
