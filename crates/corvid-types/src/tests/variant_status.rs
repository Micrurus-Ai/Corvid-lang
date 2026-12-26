//! `@status(code)` on an error variant is warned about where it is written
//! (W0703): no server answers a returned error with it yet, so the author
//! learns what status callers really see.

use super::check;

fn warnings(program: &str) -> Vec<(String, String, String)> {
    check(program)
        .warnings
        .iter()
        .map(|w| (w.kind.code().to_string(), w.kind.message(), program[w.span.start..w.span.end].to_string()))
        .collect()
}

const PROGRAM: &str = "public type RefundError:
    @status(404)
    @ui(message: \"We could not find this payment.\")
    | PaymentNotFound
    @ui(message: \"Too late.\")
    @status(410)
    | RefundWindowExpired(expired_at: String)
    | ApprovalDenied(reason: String)
";

#[test]
fn each_status_on_a_variant_is_warned_at_the_attribute_with_the_status_answered() {
    let checked = check(PROGRAM);
    assert!(checked.errors.is_empty(), "a warning, not an error: {:?}", checked.errors);
    assert_eq!(
        warnings(PROGRAM),
        [
            (
                "W0703".to_string(),
                "no server answers with `@status(404)` yet: a route or action that returns `RefundError.PaymentNotFound` as its error is answered 422, not 404".to_string(),
                "@status(404)".to_string(),
            ),
            (
                "W0703".to_string(),
                "no server answers with `@status(410)` yet: a route or action that returns `RefundError.RefundWindowExpired` as its error is answered 422, not 410".to_string(),
                "@status(410)".to_string(),
            ),
        ]
    );
    let hint = checked.warnings[0].kind.hint().expect("a hint");
    assert!(hint.contains("remove it"), "{hint}");
    assert!(!checked.warnings[0].kind.stops_compiling(), "the program stays correct; only the status is not answered yet");
}

#[test]
fn a_variant_without_a_status_is_not_warned() {
    let program = "public type RefundError:
    @ui(message: \"We could not find this payment.\")
    | PaymentNotFound
    | ApprovalDenied(reason: String)
";
    assert!(warnings(program).is_empty(), "{:?}", warnings(program));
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
        assert!(warnings(&program).is_empty(), "a refused status is not also warned: {status}");
    }
    let hint = check(&case_with_status(302)).errors[0].kind.hint().expect("a hint");
    assert!(hint.contains("from 400 to 599") && hint.contains("@status(404)"), "{hint}");
}

#[test]
fn every_status_a_case_may_name_is_kept_and_only_warned() {
    for status in [400, 402, 404, 409, 410, 422, 429, 499, 500, 503, 599] {
        let program = case_with_status(status);
        assert!(refusals(&program).is_empty(), "{status}: {:?}", refusals(&program));
        assert_eq!(warnings(&program).len(), 1, "{status}");
    }
    assert!((400..=599).filter(|status| !crate::checker::variant_status::a_case_may_name(*status)).eq([401, 407]));
}
