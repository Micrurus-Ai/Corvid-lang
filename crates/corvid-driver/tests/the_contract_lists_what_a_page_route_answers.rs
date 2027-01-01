//! The contract and the OpenAPI document list each status a route that
//! answers a page gives: the `return status` its body writes, and the `303`
//! of `std:ui`'s `redirect_page` (readiness item 1153).

use corvid_abi::app_contract::ApplicationContract;
use corvid_abi::openapi::emit_openapi;
use corvid_driver::compile_to_application_contract_with_config;

const TICKETS: &str = r#"import "std:ui" as ui

traces: none

type Booking:
    seats: Int

extend Booking:
    public agent goes_to(b: Booking, where: String) -> String:
        return done(where)

calc done(where: String) -> String:
    return ui.redirect_page("en", "Booked", where)

calc redirect_page(name: String) -> String:
    return "<h1>" + name + "</h1>"

server tickets:
    timeout: 30s
    page language: "en"

    route GET "/plain" -> html:
        return redirect_page("Tickets")

    route POST "/refuses" form Booking -> html:
        if body.seats > 9:
            return status 409 "<h1>Full</h1>"
        if body.seats > 4:
            return status 422 "<h1>Choose at most four seats</h1>"
        return "<h1>Booked</h1>"

    route POST "/moves" form Booking -> html:
        if body.seats == 0:
            return status 400 "<h1>Choose a seat</h1>"
        return done("/plain")

    route POST "/by-a-method" form Booking -> html:
        return body.goes_to("/plain")

    route GET "/count" -> json Int:
        return 4
"#;

fn contract() -> ApplicationContract {
    compile_to_application_contract_with_config(TICKETS, "main.cor", "now", None).unwrap_or_else(|errors| panic!("{errors:#?}"))
}

#[test]
fn each_page_route_lists_its_refusals_and_its_redirect() {
    let listed: Vec<(String, Vec<u16>)> = contract().routes.into_iter().map(|route| (route.path, route.page_statuses)).collect();
    let expected = [("/plain", vec![]), ("/refuses", vec![409, 422]), ("/moves", vec![303, 400]), ("/by-a-method", vec![303]), ("/count", vec![])];
    assert_eq!(listed, expected.map(|(path, statuses)| (path.to_string(), statuses)));
}

#[test]
fn the_openapi_document_describes_them_as_pages() {
    let paths = emit_openapi(&contract())["paths"].clone();
    for status in ["409", "422"] {
        let refused = &paths["/refuses"]["post"]["responses"][status];
        assert_eq!(refused["content"]["text/html"]["schema"]["type"], "string", "{refused}");
    }
    let moves = &paths["/moves"]["post"]["responses"];
    assert_eq!(moves["303"]["headers"]["Location"]["schema"]["type"], "string", "{moves}");
    // The `400` of a form that cannot be read keeps its body, beside the page.
    let content = moves["400"]["content"].as_object().unwrap();
    assert!(content.contains_key("application/json") && content.contains_key("text/html"), "{moves}");
    assert!(paths["/plain"]["get"]["responses"].get("303").is_none(), "{paths}");
}

/// A program with none has the contract it had.
#[test]
fn a_route_with_no_such_answer_has_no_new_key() {
    let contract = serde_json::to_value(contract()).unwrap();
    let plain = contract["routes"].as_array().unwrap().iter().find(|route| route["path"] == "/plain").unwrap();
    assert!(plain.get("page_statuses").is_none(), "{plain}");
}
