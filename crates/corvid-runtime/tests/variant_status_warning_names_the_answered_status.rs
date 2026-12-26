//! The checker's warning about `@status(code)` (W0703) names the status a
//! returned error of the program's own type is answered with. The checker
//! cannot call `action_status`, which depends on it, so it keeps a copy;
//! this test fails the moment the copy and the servers' rule differ.

use corvid_runtime::action_status;
use corvid_types::{Type, STATUS_OF_A_RETURNED_ERROR};

#[test]
fn the_warning_names_the_status_a_returned_error_is_answered_with() {
    assert_eq!(STATUS_OF_A_RETURNED_ERROR, action_status::REFUSED);
    let declared = Type::Result(Box::new(Type::Int), Box::new(Type::String));
    assert_eq!(action_status::of_returned_error(&declared, &action_status::no_cases).map(|answered| answered.status), Some(STATUS_OF_A_RETURNED_ERROR));
}
