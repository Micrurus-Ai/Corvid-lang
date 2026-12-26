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
