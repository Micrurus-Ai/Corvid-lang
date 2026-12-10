//! A blank form: `form_for(target, label)`, with no values to open on
//! (market readiness, item 15; `docs/proposals/blank-forms.md`).
//! `form_for` needed an initial record, so a form that creates something
//! opened holding values the author invented, and a record with a refined
//! field, which has no valid empty value, could not open empty at all.

use corvid_driver::{compile_to_ir, run_ir_with_runtime};
use corvid_runtime::Runtime;
use corvid_vm::Value;

const BOARD: &str = r#"identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        board_member: "board.edit"

type Column:
    | Todo
    | Doing
    | Done

type NewCard:
    title: String where len_between(1, 80)
    column: Column
    points: Int where between(1, 13)
    weight: Float
    urgent: Bool
    note: String

type Added:
    title: String

action add_card(card: NewCard, by: Caller) -> Added requires permission("board.edit"):
    return Added(card.title)

action archive_card(card: Int) -> Int requires permission("board.edit"):
    return card

traces: none

server board:
    route GET "/search" query NewCard -> html:
        return query.title

    route POST "/save" form NewCard -> html:
        return body.title
"#;

fn errors(source: &str) -> Vec<String> {
    match compile_to_ir(&format!("{BOARD}{source}")) {
        Ok(_) => Vec::new(),
        Err(errors) => errors.into_iter().map(|e| e.message).collect(),
    }
}

async fn rendered(agent: &str) -> String {
    let ir = compile_to_ir(&format!("{BOARD}{agent}")).unwrap_or_else(|e| panic!("must compile: {e:#?}"));
    let runtime = Runtime::builder().build();
    match run_ir_with_runtime(&ir, Some("page"), vec![], &runtime).await.expect("renders") {
        Value::String(html) => html.to_string(),
        other => panic!("expected html, got {other:?}"),
    }
}

/// Every control of a blank form of `NewCard`, in field order.
const BLANK_CONTROLS: &str = concat!(
    r#"<label>title<input name="title"></label>"#,
    r#"<label>column<select required name="column"><option value="" selected disabled></option><option>Todo</option><option>Doing</option><option>Done</option></select></label>"#,
    r#"<label>points<input required type="number" step="1" name="points"></label>"#,
    r#"<label>weight<input required type="number" step="any" name="weight"></label>"#,
    r#"<label>urgent<select required name="urgent"><option value="" selected disabled></option><option>true</option><option>false</option></select></label>"#,
    r#"<label>note<input name="note"></label>"#,
);

#[tokio::test]
async fn a_blank_form_for_an_action_holds_no_values() {
    let html = rendered(
        r#"
agent page() -> String:
    return form_for(add_card, "Add card")
"#,
    )
    .await;
    // It opens as the form with values does: the action's path, and the
    // CSRF field the page script fills.
    let opening = r#"<form method="POST" action="/actions/add_card" data-corvid-action="add_card"><input type="hidden" name="corvid_csrf" value="">"#;
    assert_eq!(html, format!(r#"{opening}{BLANK_CONTROLS}<button type="submit">Add card</button></form>"#));
    // Nothing is filled in or chosen for the person: the only `value` is
    // the empty CSRF field and the empty first option of each choice.
    assert_eq!(html.matches("value=").count(), 3, "{html}");
    assert_eq!(html.matches(" selected").count(), 2, "only the empty option of each choice: {html}");
    assert!(!html.contains("by"), "the caller is never part of the form: {html}");
}

#[tokio::test]
async fn a_blank_form_for_a_route_holds_no_values() {
    let get = rendered("\nagent page() -> String:\n    return form_for(\"GET /search\", \"Search\")\n").await;
    assert_eq!(get, format!(r#"<form method="GET" action="/search">{BLANK_CONTROLS}<button type="submit">Search</button></form>"#));
    let post = rendered("\nagent page() -> String:\n    return form_for(\"POST /save\", \"Save\")\n").await;
    assert_eq!(post, format!(r#"<form method="POST" action="/save">{BLANK_CONTROLS}<button type="submit">Save</button></form>"#));
}

/// The two forms share one renderer: with values, each control is the
/// blank one holding its value, and a choice has no empty option.
#[tokio::test]
async fn the_form_with_values_is_unchanged() {
    let html = rendered(
        r#"
agent page() -> String:
    return form_for(add_card, NewCard("Ship it", Doing, 3, 1.5, true, ""), "Save")
"#,
    )
    .await;
    for control in [
        r#"<label>title<input name="title" value="Ship it"></label>"#,
        r#"<label>column<select name="column"><option>Todo</option><option selected>Doing</option><option>Done</option></select></label>"#,
        r#"<label>points<input required type="number" step="1" name="points" value="3"></label>"#,
        r#"<label>weight<input required type="number" step="any" name="weight" value="1.5"></label>"#,
        r#"<label>urgent<select name="urgent"><option selected>true</option><option>false</option></select></label>"#,
        r#"<label>note<input name="note" value=""></label>"#,
    ] {
        assert!(html.contains(control), "expected {control} in {html}");
    }
}

#[test]
fn a_blank_form_is_checked_as_the_form_with_values_is() {
    let one = |body: &str| {
        let found = errors(&format!("\nagent page() -> String:\n    return {body}\n"));
        assert_eq!(found.len(), 1, "{body}: {found:#?}");
        found.into_iter().next().unwrap()
    };
    assert!(errors("\nagent page() -> String:\n    return form_for(add_card, \"Add\")\n").is_empty());

    assert!(one("form_for(add_card, 3)").contains("the submit label must be a String"));
    // A name that is declared, and is not an action.
    assert!(one("form_for(page, \"Add\")").contains("is not an action declared in this module"));
    assert!(one("form_for(\"POST /missing\", \"Add\")").contains("no declared route `POST /missing`"));
    // An action whose input is one value has no record to draw a form from.
    assert!(one("form_for(archive_card, \"Archive\")").contains("needs an action whose input is one record"));

    // Too few or too many arguments: the message gives both forms.
    for call in ["form_for(add_card)", "form_for(add_card, NewCard(\"a\", Todo, 1, 1.0, true, \"\"), \"Add\", \"extra\")"] {
        let said = one(call);
        assert!(said.contains("`form_for(target, label)`") && said.contains("`form_for(target, initial, label)`"), "{said}");
    }
}
