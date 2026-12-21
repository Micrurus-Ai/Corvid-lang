//! `return status 422 <page>` (docs/proposals/html-refusal-status.md,
//! market readiness item 98): only a route that answers `html` refuses with
//! a page, the status is a refusal from 400 to 499, and the page is the
//! page's text.

use super::check;

/// Each error's code and message, for `program`.
fn errors(program: &str) -> Vec<(String, String)> {
    check(program).errors.iter().map(|e| (e.kind.code().to_string(), e.kind.message())).collect()
}

fn booking(refusal: &str) -> String {
    format!(
        "traces: none\n\ntype Booking:\n    seats: Int\n\nserver tickets:\n    route POST \"/book\" form Booking -> html:\n        if body.seats > 4:\n            {refusal}\n        return \"<h1>Seats available</h1>\"\n"
    )
}

#[test]
fn a_page_route_refuses_with_a_status_from_400_to_499() {
    for status in [400, 409, 422, 499] {
        let found = errors(&booking(&format!("return status {status} \"<h1>Choose at most four seats</h1>\"")));
        assert!(found.is_empty(), "{status}: {found:?}");
    }
}

#[test]
fn any_other_number_is_refused_with_the_range_to_use() {
    for status in [200, 303, 399, 500, 0, 1000] {
        let found = errors(&booking(&format!("return status {status} \"<h1>No</h1>\"")));
        assert_eq!(
            found,
            [(
                "E0740".to_string(),
                format!("status {status} does not refuse a request. Use a status from 400 to 499 to refuse this request, or return the page without a status")
            )],
            "{status}"
        );
    }
}

#[test]
fn only_a_route_that_answers_html_sends_a_refusal_page() {
    let json_route = "traces: none\n\nserver tickets:\n    route GET \"/seats\" -> json String:\n        return status 422 \"none left\"\n";
    let agent = "agent seats() -> String:\n    return status 422 \"none left\"\n";
    for program in [json_route, agent] {
        assert_eq!(
            errors(program),
            [("E0741".to_string(), "only a route that returns HTML can send a refusal page".to_string())],
            "{program}"
        );
    }
}

#[test]
fn a_refusal_page_is_text() {
    assert_eq!(
        errors(&booking("return status 422 4")),
        [("E0742".to_string(), "a refusal page is the page's text, a `String`, and this is `Int`".to_string())]
    );
}
