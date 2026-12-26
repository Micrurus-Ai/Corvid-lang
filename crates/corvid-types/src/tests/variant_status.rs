//! `@status(code)` on a case of an error type: a status a returned error
//! can have is kept, without a warning, and any other is refused (E0749).

use super::check;

fn warnings(program: &str) -> Vec<String> {
    check(program).warnings.iter().map(|w| w.kind.code().to_string()).collect()
}

fn refusals(program: &str) -> Vec<(String, String, String)> {
    check(program)
        .errors
        .iter()
        .map(|e| (e.kind.code().to_string(), e.kind.message(), program[e.span.start..e.span.end].to_string()))
        .collect()
}

fn case_with_status(status: u64) -> String {
    format!("public type LendError:\n    @status({status})\n    | NotFound\n    | Banned\n")
}

#[test]
fn a_status_no_returned_error_can_be_answered_with_is_refused_at_the_attribute() {
    for (status, why) in [
        (200, "never answered as a success or a redirect"),
        (302, "never answered as a success or a redirect"),
        (399, "never answered as a success or a redirect"),
        (401, "challenge header"),
        (407, "challenge header"),
        (600, "not a status an error can be answered with"),
        (42, "not a status an error can be answered with"),
    ] {
        let program = case_with_status(status);
        let refused = refusals(&program);
        assert_eq!(refused.len(), 1, "{status}: {refused:?}");
        let (code, message, at) = &refused[0];
        assert_eq!((code.as_str(), at.as_str()), ("E0749", format!("@status({status})").as_str()), "{status}");
        assert!(message.starts_with(&format!("`LendError.NotFound` is answered with `{status}`")), "{message}");
        assert!(message.contains(why), "{status}: {message}");
    }
    let hint = check(&case_with_status(302)).errors[0].kind.hint().expect("a hint");
    assert!(hint.contains("from 400 to 599") && hint.contains("@status(404)"), "{hint}");
}

#[test]
fn every_status_a_case_may_name_is_kept_without_a_warning() {
    for status in [400, 402, 404, 409, 410, 422, 429, 499, 500, 503, 599] {
        let program = case_with_status(status);
        assert!(refusals(&program).is_empty(), "{status}: {:?}", refusals(&program));
        assert!(warnings(&program).is_empty(), "{status}: {:?}", warnings(&program));
    }
    assert!((400..=599).filter(|status| !crate::checker::variant_status::a_case_may_name(*status)).eq([401, 407]));
}
