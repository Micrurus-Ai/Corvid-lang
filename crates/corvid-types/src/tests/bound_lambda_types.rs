//! A lambda bound to a name without its parameters' types takes them from
//! how the same body calls it, so a program that names a lambda and calls
//! it is checked, and compiled, with known types, not unknown ones.

use super::check;
use crate::types::Type;

fn has_function_taking(checked: &crate::Checked, params: &[Type]) -> bool {
    checked.types.values().any(|ty| matches!(ty, Type::Function { params: got, .. } if got == params))
}

#[test]
fn a_bound_lambda_takes_its_parameter_types_from_its_calls() {
    let checked = check(
        "agent main() -> Int:
    double = fn (n) -> n * 2
    return double(2) + double(5)
",
    );
    assert!(checked.errors.is_empty(), "got {:?}", checked.errors);
    assert!(has_function_taking(&checked, &[Type::Int]), "got {:?}", checked.types);
}

#[test]
fn a_bound_lambda_is_checked_with_the_types_its_calls_give() {
    // `n` is an `Int` from the call, so adding text to it is an error the
    // checker now says, not one the program meets when it runs.
    let checked = check(
        "agent main() -> String:
    label = fn (n) -> n + \"!\"
    return label(2)
",
    );
    assert!(!checked.errors.is_empty(), "expected an error, got none");
}

#[test]
fn a_local_already_bound_gives_its_type() {
    let checked = check(
        "agent main(name: String) -> Int:
    size = fn (text) -> text.length()
    return size(name)
",
    );
    assert!(checked.errors.is_empty(), "got {:?}", checked.errors);
    assert!(has_function_taking(&checked, &[Type::String]), "got {:?}", checked.types);
}

#[test]
fn calls_that_disagree_leave_the_parameter_unknown() {
    let checked = check(
        "agent main() -> Int:
    same = fn (x) -> x
    a = same(1)
    b = same(\"one\")
    return 1
",
    );
    assert!(checked.errors.is_empty(), "got {:?}", checked.errors);
    assert!(!has_function_taking(&checked, &[Type::Int]), "got {:?}", checked.types);
}

#[test]
fn a_local_bound_after_the_lambda_and_before_the_call_gives_its_type() {
    // `word` is bound after `loud` but before `loud(word)`: its type where
    // the call is checked is `String`, so `text` is a `String`.
    let checked = check(
        "agent main() -> String:
    mark = \"!\"
    loud = text -> text + mark
    word = mark + \"b\"
    return loud(word)
",
    );
    assert!(checked.errors.is_empty(), "got {:?}", checked.errors);
    assert!(has_function_taking(&checked, &[Type::String]), "got {:?}", checked.types);
}

#[test]
fn a_lambda_typed_from_a_later_local_is_still_checked_with_that_type() {
    let checked = check(
        "agent main() -> String:
    label = n -> n + \"!\"
    count = 2
    return label(count)
",
    );
    assert!(!checked.errors.is_empty(), "expected an error, got none");
}

#[test]
fn later_locals_that_disagree_leave_the_parameter_unknown() {
    let checked = check(
        "agent main() -> Int:
    same = x -> x
    n = 1
    s = \"one\"
    a = same(n)
    b = same(s)
    return 1
",
    );
    assert!(checked.errors.is_empty(), "got {:?}", checked.errors);
    assert!(!has_function_taking(&checked, &[Type::Int]), "got {:?}", checked.types);
    assert!(!has_function_taking(&checked, &[Type::String]), "got {:?}", checked.types);
}

#[test]
fn a_local_bound_again_before_the_call_gives_the_type_it_has_at_the_call() {
    // `word` is an `Int` where the lambda is written and a `String` where
    // it is called: the call's is the one that counts, never the earlier.
    let checked = check(
        "agent main() -> String:
    word = 1
    echo = x -> x
    word = \"b\"
    return echo(word)
",
    );
    assert!(!has_function_taking(&checked, &[Type::Int]), "got {:?}", checked.types);
    assert!(has_function_taking(&checked, &[Type::String]), "got {:?} {:?}", checked.errors, checked.types);
}

#[test]
fn a_call_in_a_nested_block_reads_a_local_bound_before_that_block() {
    let checked = check(
        "agent main(flag: Bool) -> String:
    loud = text -> text + \"!\"
    word = \"b\"
    if flag:
        return loud(word)
    return word
",
    );
    assert!(checked.errors.is_empty(), "got {:?}", checked.errors);
    assert!(has_function_taking(&checked, &[Type::String]), "got {:?}", checked.types);
}

#[test]
fn a_local_bound_inside_the_nested_block_of_the_call_is_not_guessed() {
    // Bound in the same nested block as the call: not known when the
    // lambda is checked, so `text` stays unknown, as before.
    let checked = check(
        "agent main(flag: Bool) -> String:
    loud = text -> text
    if flag:
        word = \"b\"
        return loud(word)
    return \"a\"
",
    );
    assert!(!has_function_taking(&checked, &[Type::String]), "got {:?}", checked.types);
}

#[test]
fn a_call_of_a_calc_gives_its_declared_answer() {
    let checked = check(
        "calc greeting() -> String:
    return \"a\"

agent main() -> String:
    loud = text -> text + \"!\"
    return loud(greeting())
",
    );
    assert!(checked.errors.is_empty(), "got {:?}", checked.errors);
    assert!(has_function_taking(&checked, &[Type::String]), "got {:?}", checked.types);
}

#[test]
fn a_call_of_an_agent_gives_its_declared_answer() {
    let checked = check(
        "agent measure(word: String) -> Int:
    return word.length()

agent main() -> Int:
    twice = n -> n * 2
    return twice(measure(\"ab\"))
",
    );
    assert!(checked.errors.is_empty(), "got {:?}", checked.errors);
    assert!(has_function_taking(&checked, &[Type::Int]), "got {:?}", checked.types);
}

#[test]
fn a_lambda_typed_from_a_call_answer_is_still_checked_with_that_type() {
    // `greeting()` answers `String`, so `n * 2` is an error the checker
    // says, not one the program meets when it runs.
    let checked = check(
        "calc greeting() -> String:
    return \"a\"

agent main() -> Int:
    twice = n -> n * 2
    return twice(greeting())
",
    );
    assert!(!checked.errors.is_empty(), "expected an error, got none");
}

#[test]
fn a_call_answer_and_a_literal_that_disagree_leave_the_parameter_unknown() {
    let checked = check(
        "calc greeting() -> String:
    return \"a\"

agent main() -> Int:
    same = x -> x
    a = same(greeting())
    b = same(1)
    return 1
",
    );
    assert!(checked.errors.is_empty(), "got {:?}", checked.errors);
    assert!(!has_function_taking(&checked, &[Type::String]), "got {:?}", checked.types);
    assert!(!has_function_taking(&checked, &[Type::Int]), "got {:?}", checked.types);
}

#[test]
fn a_call_whose_answer_depends_on_its_arguments_is_not_guessed() {
    // A prompt's answer depends on its arguments (a tainted argument taints
    // it), so it is not read before the call is checked: `x` stays unknown.
    let checked = check(
        "prompt shout(word: String) -> String:
    \"Shout {word}\"

agent main() -> String:
    echo = x -> x
    return echo(shout(\"a\"))
",
    );
    assert!(!has_function_taking(&checked, &[Type::String]), "got {:?} {:?}", checked.errors, checked.types);
}

#[test]
fn a_lambda_is_not_checked_past_a_binding_its_body_reads() {
    // `mark` changes between the lambda and its call, so checking the
    // lambda at the call would read a `mark` it never meant: it is checked
    // where it is written, and `word`, unknown there, leaves `text` unknown.
    let checked = check(
        "agent main() -> String:
    mark = \"!\"
    loud = text -> text + mark
    mark = \"?\"
    word = \"b\"
    return loud(word)
",
    );
    assert!(!has_function_taking(&checked, &[Type::String]), "got {:?}", checked.types);
}
