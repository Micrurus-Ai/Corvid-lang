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
    r#"<label>Title<input required minlength="1" pattern="[\s\S]{1,80}" data-corvid-refused="Write text of 1 to 80 characters." name="title"></label>"#,
    r#"<label>Column<select required data-corvid-unreadable="Choose one of Todo, Doing, Done." name="column"><option value="" selected disabled></option><option>Todo</option><option>Doing</option><option>Done</option></select></label>"#,
    r#"<label>Points<input required type="number" step="1" min="1" max="13" data-corvid-refused="Write a number between 1 and 13." data-corvid-unreadable="Write a whole number." name="points"></label>"#,
    r#"<label>Weight<input required type="number" step="any" data-corvid-unreadable="Write a number." name="weight"></label>"#,
    r#"<label>Urgent<select required data-corvid-unreadable="Write true or false." name="urgent"><option value="" selected disabled></option><option>true</option><option>false</option></select></label>"#,
    r#"<label>Note<input name="note"></label>"#,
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
    // It opens as the form with values does: the action's path, the
    // CSRF field the page script fills, and the form's own number.
    let opening = r#"<form method="POST" action="/actions/add_card" data-corvid-action="add_card"><input type="hidden" name="corvid_csrf" value=""><input type="hidden" name="corvid_form" value="1">"#;
    assert_eq!(html, format!(r#"{opening}{BLANK_CONTROLS}<button type="submit">Add card</button></form>"#));
    // Nothing is filled in or chosen for the person: the only `value`s are
    // the empty CSRF field, the form's number and the empty first option
    // of each choice.
    assert_eq!(html.matches("value=").count(), 4, "{html}");
    assert_eq!(html.matches(" selected").count(), 2, "only the empty option of each choice: {html}");
    assert!(!html.contains("by"), "the caller is never part of the form: {html}");
}

#[tokio::test]
async fn a_blank_form_for_a_route_holds_no_values() {
    let get = rendered("\nagent page() -> String:\n    return form_for(\"GET /search\", \"Search\")\n").await;
    assert_eq!(get, format!(r#"<form method="GET" action="/search">{BLANK_CONTROLS}<button type="submit">Search</button></form>"#));
    let post = rendered("\nagent page() -> String:\n    return form_for(\"POST /save\", \"Save\")\n").await;
    assert_eq!(post, format!(r#"<form method="POST" action="/save" data-corvid-route-form><input type="hidden" name="corvid_csrf" value=""><input type="hidden" name="corvid_form" value="1">{BLANK_CONTROLS}<button type="submit">Save</button></form>"#));
}

/// A label is the field's name as a person reads it, and a rule declared
/// on the field reaches its control where the browser's check is exactly
/// the server's (market readiness, item 96). Text with no rule is not
/// marked required, and there is no `maxlength`: a browser counts UTF-16
/// units where the server counts characters.
#[tokio::test]
async fn a_label_reads_as_words_and_a_fields_rule_reaches_its_control() {
    let html = rendered(
        r#"
type Trip:
    traveller_name: String where len_between(2, 40)
    seats: Int where between(1, 6)
    note_to_driver: String

action book(trip: Trip) -> Int requires permission("board.edit"):
    return trip.seats

agent page() -> String:
    return form_for(book, "Book")
"#,
    )
    .await;
    assert!(html.contains(r#"<label>Traveller name<input required minlength="2" pattern="[\s\S]{2,40}" data-corvid-refused="Write text of 2 to 40 characters." name="traveller_name"></label>"#), "{html}");
    assert!(html.contains(r#"<label>Seats<input required type="number" step="1" min="1" max="6" data-corvid-refused="Write a number between 1 and 6." data-corvid-unreadable="Write a whole number." name="seats"></label>"#), "{html}");
    assert!(html.contains(r#"<label>Note to driver<input name="note_to_driver"></label>"#), "{html}");
    assert!(!html.contains("maxlength"), "{html}");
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
        r#"<label>Title<input required minlength="1" pattern="[\s\S]{1,80}" data-corvid-refused="Write text of 1 to 80 characters." name="title" value="Ship it"></label>"#,
        r#"<label>Column<select data-corvid-unreadable="Choose one of Todo, Doing, Done." name="column"><option>Todo</option><option selected>Doing</option><option>Done</option></select></label>"#,
        r#"<label>Points<input required type="number" step="1" min="1" max="13" data-corvid-refused="Write a number between 1 and 13." data-corvid-unreadable="Write a whole number." name="points" value="3"></label>"#,
        r#"<label>Weight<input required type="number" step="any" data-corvid-unreadable="Write a number." name="weight" value="1.5"></label>"#,
        r#"<label>Urgent<select data-corvid-unreadable="Write true or false." name="urgent"><option selected>true</option><option>false</option></select></label>"#,
        r#"<label>Note<input name="note" value=""></label>"#,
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

/// Text that may run past a line is written in a box that grows with it,
/// so a long sentence stays in view (`docs/proposals/long-text-gets-a-box-
/// that-grows.md`). The field's own rule says which: more than 100
/// characters allowed. A shorter limit, or none, is a one-line box, as
/// the tests above hold.
#[tokio::test]
async fn a_text_field_that_allows_more_than_a_line_is_a_box_that_grows() {
    let source = r#"
type Ask:
    message: String where len_between(1, 200)

type Short:
    word: String where len_between(1, 100)

action ask(new: Ask) -> String requires permission("board.edit"):
    return new.message

action say(new: Short) -> String requires permission("board.edit"):
    return new.word

agent page() -> String:
    return form_for(ask, "Send") + form_for(ask, Ask("two <lines>\nof it"), "Send") + form_for(say, "Say")
"#;
    let html = rendered(source).await;
    // Blank: one line tall, held to its least length as a one-line box is.
    assert!(html.contains("<label>Message<textarea rows=\"1\" data-corvid-grows required minlength=\"1\" data-corvid-pattern=\"[\\s\\S]{1,200}\" data-corvid-refused=\"Write text of 1 to 200 characters.\" name=\"message\">\n</textarea></label>"), "{html}");
    // Holding text: the text is inside the box, escaped, after the line
    // end a browser drops.
    assert!(html.contains("name=\"message\">\ntwo &lt;lines&gt;\nof it</textarea>"), "{html}");
    // Exactly 100 characters allowed is still one line.
    assert!(html.contains("<label>Word<input required minlength=\"1\" pattern=\"[\\s\\S]{1,100}\" data-corvid-refused=\"Write text of 1 to 100 characters.\" name=\"word\"></label>"), "{html}");
    assert_eq!(html.matches("<textarea").count(), 2, "{html}");
}
