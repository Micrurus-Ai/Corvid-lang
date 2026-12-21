//! `return status 422 <page>` (docs/proposals/html-refusal-status.md,
//! market readiness item 98): a route that answers a page refuses a request
//! with a status of its own. `status` is read that way only straight after
//! `return` and before a whole number, so a name `status` keeps every
//! meaning it had.

use corvid_ast::{Decl, Expr, Literal, Stmt};
use corvid_syntax::{lex, parse_file};

fn parsed(source: &str) -> (Vec<Decl>, Vec<String>) {
    let tokens = lex(source).expect("the source lexes");
    let (file, errors) = parse_file(&tokens);
    (file.decls, errors.iter().map(|error| format!("{} {}", error.kind.code(), error.kind)).collect())
}

/// The statements of the one route's body.
fn route_body(source: &str) -> Vec<Stmt> {
    let (decls, errors) = parsed(source);
    assert!(errors.is_empty(), "{errors:#?}");
    decls
        .into_iter()
        .find_map(|decl| match decl {
            Decl::Server(server) => server.routes.into_iter().next(),
            _ => None,
        })
        .expect("a route")
        .body
        .stmts
}

const BOOKING: &str = "type Booking:\n    seats: Int\n\nserver tickets:\n    route POST \"/book\" form Booking -> html:\n        if body.seats > 4:\n            return status 422 \"<h1>Choose at most four seats</h1>\"\n        return \"<h1>Seats available</h1>\"\n";

#[test]
fn a_refusal_carries_its_status_beside_the_page() {
    let body = route_body(BOOKING);
    let Stmt::If { then_block, .. } = &body[0] else { panic!("an `if`: {body:#?}") };
    let Stmt::Return { value: Some(Expr::Literal { value: Literal::String(page), .. }), status: Some(status), .. } = &then_block.stmts[0] else {
        panic!("a refusal: {:#?}", then_block.stmts)
    };
    assert_eq!(status.code, 422);
    assert_eq!(page, "<h1>Choose at most four seats</h1>");
    // The page the route sends when it accepts has no status of its own.
    assert!(matches!(&body[1], Stmt::Return { value: Some(_), status: None, .. }), "{:#?}", body[1]);
}

#[test]
fn a_name_status_keeps_its_meaning() {
    for (written, what) in [
        ("return status", "a name"),
        ("return status(booking)", "a call"),
        ("return status + 1", "arithmetic on a name"),
        ("return status.code", "a field"),
    ] {
        let source = format!("agent check(status: Int, booking: Int) -> Int:\n    {written}\n");
        let (decls, errors) = parsed(&source);
        assert!(errors.is_empty(), "{written}: {errors:#?}");
        let Some(Decl::Agent(agent)) = decls.into_iter().next() else { panic!("{written}: an agent") };
        let Stmt::Return { value: Some(value), status: None, .. } = &agent.body.stmts[0] else {
            panic!("{written}: {what}, not a refusal: {:#?}", agent.body.stmts[0])
        };
        if written == "return status" {
            assert!(matches!(value, Expr::Ident { name, .. } if name.name == "status"), "{value:#?}");
        }
    }
}

#[test]
fn a_refusal_without_its_page_says_to_write_one() {
    let (_, errors) = parsed("server tickets:\n    route GET \"/\" -> html:\n        return status 422\n");
    assert_eq!(errors.len(), 1, "{errors:#?}");
    assert_eq!(errors[0], "E0064 `return status 422` refuses the request, and it needs the page that says why after the number");
}
