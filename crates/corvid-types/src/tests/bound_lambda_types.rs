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
