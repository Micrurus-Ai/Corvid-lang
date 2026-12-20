//! A test that says who is calling (docs/proposals/a-test-calls-as-a-person.md,
//! market readiness item 197). With a `caller:` line, a test calls an
//! action without the `Caller` a server fills in; without one, an action
//! that takes a `Caller` is refused with the line to add, not an arity
//! mismatch. The line's roles must be declared, the program must let
//! people sign in, and `assert refused` holds a direct call to an action.

use super::check;
use crate::errors::TypeErrorKind;

const IDENTITY: &str = "identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed(\"public\")
    roles:
        editor: \"board.edit\"
        reader: \"board.view\"

action owner(by: Caller) -> String requires permission(\"board.edit\"):
    return by.display_name

action archive(card: Int) -> String requires permission(\"board.edit\"):
    return \"archived \" + card.to_string()

agent helper() -> String:
    return \"help\"
";

const ANA: &str = "    caller:
        id: \"ana\"
        display_name: \"Ana\"
        permissions: [\"board.edit\"]
";

/// Each error's code and message, for `tests` after the program.
fn errors(tests: &str) -> Vec<(String, String)> {
    check(&format!("{IDENTITY}\n{tests}")).errors.iter().map(|e| (e.kind.code().to_string(), e.kind.message())).collect()
}

#[test]
fn with_a_caller_line_an_action_is_called_without_its_caller() {
    let checked = check(&format!("{IDENTITY}\ntest editor:\n{ANA}    name = owner()\n    assert name == \"Ana\"\n    assert archive(3) == \"archived 3\"\n"));
    assert!(checked.errors.is_empty(), "{:?}", checked.errors);
    assert_eq!(checked.test_caller_calls.len(), 2, "both direct calls to an action are recorded: {:?}", checked.test_caller_calls);
}

#[test]
fn a_caller_passed_by_the_test_is_refused() {
    // Whatever is passed where the `Caller` goes, the line supplies it.
    let found = errors(&format!("test editor:\n{ANA}    assert owner(\"ana\") == \"Ana\"\n"));
    assert!(
        found.iter().any(|(code, message)| code == "E0735"
            && message.contains("`owner` is given its `Caller` by the test's `caller:` line")
            && message.contains("leave the `Caller` argument out")),
        "{found:#?}"
    );
}

#[test]
fn without_a_caller_line_the_error_says_which_line_to_add() {
    let checked = check(&format!("{IDENTITY}\ntest editor:\n    assert owner() == \"Ana\"\n"));
    let error = checked.errors.iter().find(|e| matches!(e.kind, TypeErrorKind::TestCallerNeeded { .. })).unwrap_or_else(|| panic!("{:?}", checked.errors));
    assert_eq!(error.kind.code(), "E0734");
    assert_eq!(
        error.kind.message(),
        "`owner` takes a `Caller`, which a server fills in from the signed-in person, and this test does not say who is calling"
    );
    let hint = error.kind.hint().unwrap_or_default();
    assert!(hint.contains("    caller:\n        id: \"ana\"\n        display_name: \"Ana\"\n        permissions: [\"board.edit\"]"), "{hint}");
    assert!(
        !checked.errors.iter().any(|e| matches!(e.kind, TypeErrorKind::ArityMismatch { .. })),
        "not an arity mismatch: {:?}",
        checked.errors
    );
    // An action that takes no `Caller` is still called as before.
    let checked = check(&format!("{IDENTITY}\ntest plain:\n    assert archive(3) == \"archived 3\"\n"));
    assert!(checked.errors.is_empty(), "{:?}", checked.errors);
    assert!(checked.test_caller_calls.is_empty());
}

#[test]
fn a_role_the_identity_block_does_not_declare_is_refused_at_its_line() {
    let src = format!("{IDENTITY}\ntest editor:\n    caller:\n        id: \"ana\"\n        display_name: \"Ana\"\n        permissions: []\n        roles: [\"editor\", \"admin\"]\n    assert owner() == \"Ana\"\n");
    let checked = check(&src);
    let found: Vec<_> = checked.errors.iter().map(|e| (e.kind.code(), e.kind.message(), e.kind.hint().unwrap_or_default(), e.span)).collect();
    assert_eq!(found.len(), 1, "{found:#?}");
    let (code, message, hint, span) = &found[0];
    assert_eq!(*code, "E0736");
    assert_eq!(message, "the role `admin` is not one the program's `identity` block declares");
    assert_eq!(hint, "use one of the declared roles: `editor`, `reader`");
    assert_eq!(&src[span.start..span.end], "\"admin\"", "named at the role as written");
}

#[test]
fn a_program_without_sign_in_cannot_have_a_caller_line() {
    let checked = check("agent helper() -> String:\n    return \"help\"\n\ntest anyone:\n    caller: signed_out\n    assert helper() == \"help\"\n");
    let found: Vec<_> = checked.errors.iter().map(|e| (e.kind.code(), e.kind.message())).collect();
    assert_eq!(
        found,
        [("E0737", "this test says who is calling, but the program has no sign-in: it declares no `identity` block".to_string())]
    );
}

#[test]
fn assert_refused_holds_a_direct_call_to_an_action() {
    let found = errors(&format!("test not_an_action:\n{ANA}    assert refused helper() because forbidden\n"));
    assert!(
        found.iter().any(|(code, message)| code == "E0738" && message.starts_with("`assert refused` holds a call to an action")),
        "{found:#?}"
    );
    let found = errors("test nobody_said:\n    assert refused archive(3) because forbidden\n");
    assert!(
        found.iter().any(|(code, message)| code == "E0739"
            && message == "`assert refused` needs the test to say who is calling, and this one has no `caller:` line"),
        "{found:#?}"
    );
    let found = errors(&format!("test holds:\n{ANA}    assert refused archive(3) because forbidden\n    assert refused owner() because signed_out\n"));
    assert!(found.is_empty(), "{found:#?}");
}
