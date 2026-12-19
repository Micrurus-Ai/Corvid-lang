use super::*;
use crate::form_numbers::{form_number, IrForm, IrFormTarget};

const LIBRARY: &str = r#"type Hold:
    book: String
    days: Int

type Book:
    title: String

action place_hold(hold: Hold) -> String requires anyone:
    return hold.book

traces: none

agent shelf(words: String) -> String:
    first = form_for(place_hold, "Hold this book")
    second = form_for(place_hold, Hold("Dune", 3), words)
    return first + second

server library:
    route GET "/" -> html:
        return form_for("POST /books", "Add book") + form_for("POST /books", Book("Dune"), "Change book")

    route POST "/books" form Book -> html:
        return body.title
"#;

/// The number each lowered `form_for` call of `agent` carries, in the
/// order the calls are written.
fn numbers_on_calls(ir: &IrFile, agent: &str) -> Vec<u32> {
    let mut numbers = Vec::new();
    for_each_expr(ir, &mut |name, expr| {
        if let (true, IrExprKind::BuiltinMethod { kind, args, .. }) = (name == agent, &expr.kind) {
            numbers.extend(form_number(*kind, args));
        }
    });
    numbers
}

#[test]
fn each_form_for_call_has_a_number_of_its_own_listed_with_its_target_and_label() {
    let ir = lower_src(LIBRARY);
    let action = || IrFormTarget::Action("/actions/place_hold".into());
    let route = || IrFormTarget::Route("POST /books".into());
    assert_eq!(
        ir.forms,
        vec![
            IrForm { number: 1, target: action(), label: Some("Hold this book".into()) },
            // Words worked out as the program runs are not the compiler's to read.
            IrForm { number: 2, target: action(), label: None },
            IrForm { number: 3, target: route(), label: Some("Add book".into()) },
            IrForm { number: 4, target: route(), label: Some("Change book".into()) },
        ]
    );
    // The number is on the call itself, where whatever runs the call reads it.
    assert_eq!(numbers_on_calls(&ir, "shelf"), [1, 2]);
    let handler = crate::lower::synthetic_route_agent_name(corvid_ast::HttpMethod::Get, "/");
    assert_eq!(numbers_on_calls(&ir, &handler), [3, 4]);
}

#[test]
fn the_same_program_compiled_twice_numbers_its_forms_alike() {
    let (once, again) = (lower_src(LIBRARY), lower_src(LIBRARY));
    assert_eq!(once.forms, again.forms);
    for agent in &once.agents {
        assert_eq!(numbers_on_calls(&once, &agent.name), numbers_on_calls(&again, &agent.name), "{}", agent.name);
    }
}

#[test]
fn a_call_that_draws_no_form_has_no_number() {
    let ir = lower_src("type Card:\n    id: Int\n\naction archive(card: Int) -> Int requires anyone:\n    return card\n\nagent page() -> String:\n    return button_for(archive, 3, \"Archive\")\n");
    assert!(ir.forms.is_empty(), "{:?}", ir.forms);
    assert!(numbers_on_calls(&ir, "page").is_empty());
}
