//! In a route's body, the value the route reads has a name the route
//! gives it: `body` for `form T` and `body T`, `query` for `query T`.
//! Found by testers on 2026-12-18: a route declared with `form
//! NewBooking` read `form.owner_email` and was told only "undefined name
//! `form`".

use corvid_driver::{compile, render_all_pretty, Diagnostic};
use std::path::Path;

fn found(source: &str) -> Vec<Diagnostic> {
    let diagnostics = compile(source).diagnostics;
    println!("{}", render_all_pretty(&diagnostics, Path::new("bookings.cor"), source));
    diagnostics
}

/// A server whose one route is `route`, with `returned` as its body.
fn hints(route: &str, returned: &str) -> Vec<(String, Option<String>)> {
    let source = format!(
        "type NewBooking:\n    owner_email: String\n\ntraces: none\n\nserver bookings:\n    {route}:\n        return {returned}\n"
    );
    found(&source).into_iter().map(|d| (d.message, d.hint)).collect()
}

fn undefined(name: &str, hint: &str) -> Vec<(String, Option<String>)> {
    vec![(format!("undefined name `{name}`"), Some(hint.to_string()))]
}

#[test]
fn a_form_read_as_form_is_told_it_is_body() {
    assert_eq!(
        hints(r#"route POST "/book" form NewBooking -> html"#, "form.owner_email"),
        undefined("form", "in this route's body, `body` is the value this route declares with `form`")
    );
}

#[test]
fn every_word_people_reach_for_is_told_the_names_the_route_binds() {
    for word in ["request", "input", "params", "query"] {
        assert_eq!(
            hints(r#"route POST "/book" body NewBooking -> json String"#, &format!("{word}.owner_email")),
            undefined(word, "in this route's body, `body` is the value this route declares with `body`")
        );
    }
    assert_eq!(
        hints(r#"route GET "/find" query NewBooking -> html"#, "body.owner_email"),
        undefined("body", "in this route's body, `query` is the value this route declares with `query`")
    );
    assert_eq!(
        hints(r#"route POST "/book/{id: Int}" query NewBooking form NewBooking -> html"#, "params.owner_email"),
        undefined(
            "params",
            "in this route's body, `path` holds the values named in the address, `query` is the value this route declares with `query` and `body` is the value this route declares with `form`"
        )
    );
}

#[test]
fn the_names_the_route_binds_still_resolve() {
    assert_eq!(hints(r#"route POST "/book" form NewBooking -> html"#, "body.owner_email"), []);
    assert_eq!(hints(r#"route GET "/find" query NewBooking -> html"#, "query.owner_email"), []);
}

#[test]
fn another_undefined_name_and_a_route_that_reads_nothing_get_no_guess() {
    // Not a word for a request: the plain error.
    assert_eq!(
        hints(r#"route POST "/book" form NewBooking -> html"#, "booking.owner_email"),
        [("undefined name `booking`".to_string(), None)]
    );
    // A route that declares no value has none to name.
    assert_eq!(hints(r#"route GET "/hello" -> html"#, "form"), [("undefined name `form`".to_string(), None)]);
    // Outside a route, `form` is an ordinary undefined name.
    let outside = found("agent main() -> String:\n    return form\n");
    assert_eq!(outside.len(), 1);
    assert_eq!((outside[0].message.as_str(), outside[0].hint.as_deref()), ("undefined name `form`", None));
}
