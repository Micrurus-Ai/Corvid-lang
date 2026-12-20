//! A test says who is calling with a `caller:` line beside `approvals:`
//! (docs/proposals/a-test-calls-as-a-person.md, market readiness item
//! 197), and holds a refusal with `assert refused <call> because <reason>`.
//! Each way the line can be written wrong is refused at the line, saying
//! what to write; `caller`, `refused` and the field names stay ordinary
//! names everywhere else.

use corvid_ast::{Decl, EvalAssert, RefusalReason, TestCallerWho, TestDecl};
use corvid_syntax::{lex, parse_file};

fn parsed(source: &str) -> (Vec<Decl>, Vec<String>) {
    let tokens = lex(source).expect("the source lexes");
    let (file, errors) = parse_file(&tokens);
    (file.decls, errors.iter().map(|error| format!("{} {}", error.kind.code(), error.kind)).collect())
}

fn the_test(source: &str) -> TestDecl {
    let (decls, errors) = parsed(source);
    assert!(errors.is_empty(), "{errors:#?}");
    decls
        .into_iter()
        .find_map(|decl| match decl {
            Decl::Test(test) => Some(test),
            _ => None,
        })
        .expect("a test")
}

fn the_error(source: &str) -> String {
    let (_, errors) = parsed(source);
    assert_eq!(errors.len(), 1, "{errors:#?}");
    errors.into_iter().next().unwrap()
}

#[test]
fn a_person_with_every_field() {
    let test = the_test(
        "test editor_takes_credit:\n    caller:\n        id: \"ana\"\n        display_name: \"Ana\"\n        permissions: [\"board.edit\"]\n        roles: [\"editor\"]\n        tenant: \"acme\"\n    assert owner() == \"Ana\"\n",
    );
    let caller = test.caller.expect("the caller line");
    let TestCallerWho::Person(person) = caller.who else { panic!("a person") };
    assert_eq!(person.id, "ana");
    assert_eq!(person.display_name, "Ana");
    assert_eq!(person.permissions, ["board.edit"]);
    assert_eq!(person.roles.iter().map(|role| role.name.as_str()).collect::<Vec<_>>(), ["editor"]);
    assert_eq!(person.tenant.as_deref(), Some("acme"));
    assert_eq!(test.assertions.len(), 1);
}

#[test]
fn nobody_signed_in_and_both_header_lines_in_either_order() {
    let test = the_test("test visitor_must_sign_in:\n    caller: signed_out\n    approvals: deny all\n    assert refused owner() because signed_out\n");
    assert!(matches!(test.caller.map(|caller| caller.who), Some(TestCallerWho::SignedOut)));
    assert!(test.approvals.is_some());
    assert!(matches!(&test.assertions[0], EvalAssert::Refused { because: RefusalReason::SignedOut, .. }));

    let test = the_test("test reader:\n    approvals: approve all\n    caller:\n        id: \"lee\"\n        display_name: \"Lee\"\n        permissions: []\n    assert refused owner() because forbidden\n");
    assert!(test.approvals.is_some() && test.caller.is_some());
    assert!(matches!(&test.assertions[0], EvalAssert::Refused { because: RefusalReason::Forbidden, .. }));
}

#[test]
fn the_words_stay_ordinary_names_elsewhere() {
    let test = the_test("test names:\n    caller: String = \"ana\"\n    refused = caller == \"ana\"\n    assert refused\n    assert refused == true\n");
    assert!(test.caller.is_none(), "`caller: String = ...` is a typed local");
    assert_eq!(test.body.stmts.len(), 2);
    assert!(test.assertions.iter().all(|assertion| matches!(assertion, EvalAssert::Value { .. })));
}

#[test]
fn a_field_written_twice_is_refused() {
    assert_eq!(
        the_error("test t:\n    caller:\n        id: \"ana\"\n        id: \"bob\"\n        display_name: \"Ana\"\n        permissions: []\n    assert true\n"),
        "E0063 `id` is written twice in this caller; keep one"
    );
}

#[test]
fn a_field_a_caller_does_not_have_is_refused_naming_those_it_has() {
    assert_eq!(
        the_error("test t:\n    caller:\n        id: \"ana\"\n        name: \"Ana\"\n    assert true\n"),
        "E0063 a caller has no field `name`; a caller has `id`, `display_name`, `permissions`, `roles` and `tenant`"
    );
}

#[test]
fn a_person_needs_an_id_a_display_name_and_permissions() {
    assert_eq!(
        the_error("test t:\n    caller:\n        id: \"ana\"\n    assert true\n"),
        "E0063 this caller has no `display_name` and `permissions`; a signed-in caller needs `id`, `display_name` and `permissions` (write `permissions: []` for none)"
    );
    assert_eq!(
        the_error("test t:\n    caller:\n        id: \"\"\n        display_name: \"Ana\"\n        permissions: []\n    assert true\n"),
        "E0063 `id` is empty; a caller's `id` says who they are, so write one"
    );
    let error = the_error("test t:\n    caller:\n        id: \"ana\"\n        display_name: \"Ana\"\n        permissions: \"board.edit\"\n    assert true\n");
    assert!(error.starts_with("E0063 `permissions` takes a list of strings, like `permissions: [\"board.edit\"]`, not "), "{error}");
}

#[test]
fn the_caller_line_goes_before_setup_and_assertions() {
    assert_eq!(
        the_error("test t:\n    x = 1\n    caller: signed_out\n    assert x == 1\n"),
        "E0063 the `caller:` line goes at the top of the test, before any setup line or assertion; move it up"
    );
    assert_eq!(
        the_error("test t:\n    caller: signed_out\n    caller: signed_out\n    assert true\n"),
        "E0063 this test already says who is calling, and it has one caller; write another test to call as someone else"
    );
}

#[test]
fn an_eval_cannot_say_who_is_calling_yet() {
    assert_eq!(
        the_error("eval e:\n    caller: signed_out\n    assert true\n"),
        "E0063 an `eval` cannot say who is calling yet: a `caller:` line is for a `test`. Write this check as a `test`"
    );
}

#[test]
fn a_refusal_names_signed_out_or_forbidden() {
    let error = the_error("test t:\n    caller: signed_out\n    assert refused owner() because nobody\n");
    assert!(error.starts_with("E0056") && error.contains("`signed_out` or `forbidden` after `because`"), "{error}");
}
