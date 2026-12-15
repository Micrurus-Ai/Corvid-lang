//! `address_for("GET /search", values)`: the address of a declared route,
//! with its query written from the route's own query record.
//!
//! A destination used to be a string the author built and encoded by hand
//! (`"/search?term=" + term`), which nothing checked: a renamed route or
//! query field left a dead link that compiled (market readiness item 133).
//! The compiler now checks the route and its values as it checks a form's,
//! and the address is written by the rule the server reads a query with.
//! Design: `docs/proposals/a-saved-form-is-not-sent-twice.md`.

use corvid_driver::{compile_to_ir, run_ir_with_runtime};
use corvid_runtime::Runtime;
use corvid_vm::Value;

const NOTES: &str = r#"
type Sort:
    | Newest
    | Oldest

type Search:
    term: String
    limit: Int
    sort: Sort

type Note:
    text: String

traces: none

server notes:
    route GET "/" -> html:
        return "home"

    route GET "/search" query Search -> html:
        return query.term

    route POST "/save" form Search -> html:
        return "saved"

    route GET "/notes/{id}" -> html:
        return "a note"
"#;

fn errors(source: &str) -> Vec<String> {
    match compile_to_ir(&format!("{NOTES}{source}")) {
        Ok(_) => Vec::new(),
        Err(errors) => errors.into_iter().map(|e| e.message).collect(),
    }
}

async fn address(expression: &str) -> String {
    let source = format!("{NOTES}\nagent page() -> String:\n    return {expression}\n");
    let ir = compile_to_ir(&source).unwrap_or_else(|e| panic!("must compile: {e:#?}"));
    let runtime = Runtime::builder().build();
    match run_ir_with_runtime(&ir, Some("page"), vec![], &runtime).await.expect("runs") {
        Value::String(address) => address.to_string(),
        other => panic!("expected an address, got {other:?}"),
    }
}

#[tokio::test]
async fn the_address_is_the_routes_path_and_its_query_as_the_server_reads_it() {
    // Each field in declared order; a choice by its name.
    assert_eq!(address(r#"address_for("GET /search", Search("owls", 5, Newest))"#).await, "/search?term=owls&limit=5&sort=Newest");
    // What a value holds cannot end the query or start another field.
    assert_eq!(
        address(r#"address_for("GET /search", Search("barn owls & kites=2?#", 5, Oldest))"#).await,
        "/search?term=barn%20owls%20%26%20kites%3D2%3F%23&limit=5&sort=Oldest"
    );
    // A route that reads no query has its path for an address.
    assert_eq!(address(r#"address_for("GET /")"#).await, "/");
}

/// Narrowed for now, by name: a native build does not write an address
/// yet, and says so with the function as it is written in source.
#[test]
fn a_native_build_refuses_it_by_the_name_it_is_written_with() {
    let source = format!("{NOTES}\nagent main() -> String:\n    return address_for(\"GET /\")\n");
    let ir = compile_to_ir(&source).unwrap_or_else(|e| panic!("must compile: {e:#?}"));
    let refused = corvid_driver::native_ability(&ir).expect_err("not native yet").to_string();
    assert_eq!(refused, "program calls `address_for`, which native code does not run yet");
}

#[test]
fn a_destination_that_does_not_fit_is_refused() {
    let page = |expression: &str| errors(&format!("\nagent page() -> String:\n    return {expression}\n"));
    assert!(page(r#"address_for("GET /search", Search("owls", 5, Newest))"#).is_empty());

    // A route that is not declared: a renamed route is an error here.
    let missing = page(r#"address_for("GET /find", Search("owls", 5, Newest))"#);
    assert!(missing.iter().any(|m| m.contains("no declared route `GET /find`")), "{missing:?}");
    // Values that are not the route's query.
    let other_record = page(r#"address_for("GET /search", Note("owls"))"#);
    assert!(other_record.iter().any(|m| m.contains("Search") && m.contains("Note")), "{other_record:?}");
    // A query left out, and one given to a route that reads none.
    let left_out = page(r#"address_for("GET /search")"#);
    assert!(left_out.iter().any(|m| m.contains("reads a query, `Search`")), "{left_out:?}");
    let not_read = page(r#"address_for("GET /", Note("owls"))"#);
    assert!(not_read.iter().any(|m| m.contains("reads no query")), "{not_read:?}");
    // A browser is sent to a page: not to a `POST`, and not to a path
    // with a part still to fill in.
    for target in [r#"address_for("POST /save", Search("owls", 5, Newest))"#, r#"address_for("GET /notes/{id}")"#] {
        let refused = page(target);
        assert!(refused.iter().any(|m| m.contains("not a page a browser can be sent to")), "{target}: {refused:?}");
    }
    // The route is written, never computed, so it can be checked.
    let computed = errors("\nagent page(wanted: String) -> String:\n    return address_for(wanted)\n");
    assert!(computed.iter().any(|m| m.contains("use a route literal")), "{computed:?}");
}
