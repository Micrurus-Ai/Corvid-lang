//! A call of a function that is not a name (`steps[0](5)`, `make()(5)`)
//! is checked like a call of one that is: the callee must be a function,
//! the arguments must fit its parameters, and the call has its result's
//! type.

use super::check;
use crate::errors::TypeErrorKind;

const STEPS: &str = "calc double(n: Int) -> Int:
    return n * 2

calc make() -> (Int) -> Int:
    return double
";

#[test]
fn a_call_of_a_function_read_from_a_list_has_its_result_type() {
    let wrong = check(&format!(
        "{STEPS}
agent main() -> String:
    steps = [double]
    return steps[0](5)
"
    ));
    assert!(
        wrong.errors.iter().any(|e| matches!(&e.kind, TypeErrorKind::ReturnTypeMismatch { .. } | TypeErrorKind::TypeMismatch { .. })),
        "an Int returned as a String must be refused, got {:?}",
        wrong.errors
    );
    let right = check(&format!(
        "{STEPS}
agent main() -> Int:
    steps = [double]
    return steps[0](5) + make()(5)
"
    ));
    assert!(right.errors.is_empty(), "got {:?}", right.errors);
}

#[test]
fn a_call_of_a_function_that_is_not_a_name_checks_its_arguments() {
    let wrong_type = check(&format!(
        "{STEPS}
agent main() -> Int:
    return make()(\"five\")
"
    ));
    assert!(
        wrong_type.errors.iter().any(|e| matches!(&e.kind, TypeErrorKind::TypeMismatch { expected, got, .. } if expected == "Int" && got == "String")),
        "got {:?}",
        wrong_type.errors
    );
    let wrong_count = check(&format!(
        "{STEPS}
agent main() -> Int:
    steps = [double]
    return steps[0](1, 2)
"
    ));
    assert!(
        wrong_count.errors.iter().any(|e| matches!(&e.kind, TypeErrorKind::ArityMismatch { expected: 1, got: 2, .. })),
        "got {:?}",
        wrong_count.errors
    );
}

#[test]
fn a_call_of_something_that_is_not_a_function_is_refused() {
    let checked = check(
        "agent main() -> Int:
    numbers = [1, 2]
    return numbers[0](5)
",
    );
    assert!(
        checked.errors.iter().any(|e| matches!(&e.kind, TypeErrorKind::NotCallable { got } if got == "Int")),
        "got {:?}",
        checked.errors
    );
}
