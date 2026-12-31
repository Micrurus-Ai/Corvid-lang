//! B10-2b-5 — forms for actions. `form_for` takes an action by name where
//! it takes a route, `button_for(action, value, label)` posts a prepared
//! input, and both render a form for `POST /actions/<name>` carrying the
//! reserved `corvid_csrf` field. The compiler checks each against the
//! action's input, so renaming an input field is an error at the form.

use corvid_driver::{compile_to_ir, run_ir_with_runtime};
use corvid_runtime::Runtime;
use corvid_vm::Value;

const IDENTITY: &str = r#"identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        board_member: "board.edit"
"#;

const BOARD: &str = r#"
type Column:
    | Todo
    | Done

type MoveCard:
    card: Int
    to: Column
    position: Int where between(0, 500)

type Moved:
    card: Int
    position: Int

action move_card(move: MoveCard, by: Caller) -> Moved requires permission("board.edit"):
    return Moved(move.card, move.position)

action archive_card(card: Int) -> Int requires permission("board.edit"):
    return card

action rename(card: Int, title: String) -> Int requires permission("board.edit"):
    return card
"#;

fn errors(source: &str) -> Vec<String> {
    match compile_to_ir(&format!("{IDENTITY}{BOARD}{source}")) {
        Ok(_) => Vec::new(),
        Err(errors) => errors.into_iter().map(|e| e.message).collect(),
    }
}

async fn rendered(agent: &str) -> String {
    let ir = compile_to_ir(&format!("{IDENTITY}{BOARD}{agent}")).unwrap_or_else(|e| panic!("must compile: {e:#?}"));
    let runtime = Runtime::builder().build();
    match run_ir_with_runtime(&ir, Some("page"), vec![], &runtime).await.expect("renders") {
        Value::String(html) => html.to_string(),
        other => panic!("expected html, got {other:?}"),
    }
}

#[tokio::test]
async fn form_for_an_action_posts_its_input_with_the_csrf_field() {
    let html = rendered(
        r#"
agent page() -> String:
    return form_for(move_card, MoveCard(3, Done, 7), "Move")
"#,
    )
    .await;
    assert!(html.starts_with(r#"<form method="POST" action="/actions/move_card" data-corvid-action="move_card">"#), "{html}");
    assert!(html.contains(r#"<input type="hidden" name="corvid_csrf" value="">"#), "the page script fills the token: {html}");
    assert!(html.contains(r#"name="card" value="3""#), "{html}");
    // An enum field is a choice of its variants, with the value selected.
    assert!(html.contains(r#"<select data-corvid-unreadable="Choose one of Todo, Done." name="to"><option>Todo</option><option selected>Done</option></select>"#), "{html}");
    assert!(html.contains(r#"name="position" value="7""#), "{html}");
    assert!(!html.contains("by"), "the caller is never part of the form: {html}");
    assert!(html.ends_with(r#"<button type="submit">Move</button></form>"#), "{html}");
}

#[tokio::test]
async fn button_for_posts_a_prepared_input_in_hidden_fields() {
    let one = rendered(
        r#"
agent page() -> String:
    return button_for(archive_card, 42, "Archive")
"#,
    )
    .await;
    assert!(one.contains(r#"action="/actions/archive_card""#), "{one}");
    assert!(one.contains(r#"<input type="hidden" name="card" value="42">"#), "one value travels as the action's one input: {one}");
    assert!(one.contains(r#"name="corvid_csrf""#) && one.ends_with(r#"<button type="submit">Archive</button></form>"#), "{one}");

    let record = rendered(
        r#"
agent page() -> String:
    return button_for(move_card, MoveCard(3, Done, 0), "Finish")
"#,
    )
    .await;
    for field in [r#"name="card" value="3""#, r#"name="to" value="Done""#, r#"name="position" value="0""#] {
        assert!(record.contains(&format!(r#"<input type="hidden" {field}>"#)), "a record travels field by field: {record}");
    }
}

/// Narrowed for now, by name: a native build does not draw a form yet. It
/// refuses the program and names the function as it is written.
#[test]
fn a_native_build_takes_a_form() {
    // `corvid build` refused a form by name until forms were drawn by the
    // runtime; `native_forms.rs` holds that both tiers draw the same text.
    let source = "type Filter:\n    name: String\n\nagent page() -> String:\n    return form_for(\"POST /save\", Filter(\"milk\"), \"Save\")\n\ntraces: none\n\nserver api:\n    route POST \"/save\" form Filter -> html:\n        return page()\n";
    let ir = compile_to_ir(source).unwrap_or_else(|e| panic!("must compile: {e:#?}"));
    corvid_driver::native_ability(&ir).unwrap_or_else(|reason| panic!("a form is native: {reason}"));
}

#[test]
fn a_form_is_checked_against_the_actions_input() {
    let wrong = errors(
        r#"
agent page() -> String:
    return form_for(move_card, Moved(3, 7), "Move")
"#,
    );
    assert!(wrong.iter().any(|e| e.contains("MoveCard") && e.contains("Moved")), "{wrong:#?}");

    let not_action = errors(
        r#"
agent page() -> String:
    return form_for(page_helper, MoveCard(3, Done, 7), "Move")

agent page_helper(card: Int) -> Int:
    return card
"#,
    );
    assert!(not_action.iter().any(|e| e.contains("`page_helper` is not an action")), "{not_action:#?}");

    let several = errors(
        r#"
agent page() -> String:
    return form_for(rename, MoveCard(3, Done, 7), "Rename")
"#,
    );
    assert!(several.iter().any(|e| e.contains("needs an action whose input is one record") && e.contains("2 inputs")), "{several:#?}");

    let button_several = errors(
        r#"
agent page() -> String:
    return button_for(rename, 3, "Rename")
"#,
    );
    assert!(button_several.iter().any(|e| e.contains("calls an action with one value") && e.contains("`form_for`")), "{button_several:#?}");

    let button_wrong = errors(
        r#"
agent page() -> String:
    return button_for(archive_card, "3", "Archive")
"#,
    );
    assert!(button_wrong.iter().any(|e| e.contains("Int") && e.contains("String")), "{button_wrong:#?}");
}

#[test]
fn an_action_input_cannot_take_the_csrf_fields_name() {
    for source in [
        "action tag(corvid_csrf: String) -> String requires anyone:\n    return corvid_csrf\n",
        "type Tagged:\n    corvid_csrf: String\n\naction tag(t: Tagged) -> String requires anyone:\n    return t.corvid_csrf\n",
    ] {
        let found = errors(source);
        assert!(found.iter().any(|e| e.contains("`corvid_csrf`") && e.contains("CSRF")), "{source}\n{found:#?}");
    }
}

/// A form to a route carries the same hidden field, so a route's form
/// record is held to the same rule. A record read as JSON is not.
#[test]
fn a_route_form_record_cannot_take_the_csrf_fields_name() {
    let route = |body: &str| {
        format!("type Tagged:\n    corvid_csrf: String\n\ntraces: none\n\nserver api:\n    route POST \"/save\" {body} Tagged -> html:\n        return \"saved\"\n")
    };
    let found = errors(&route("form"));
    assert!(found.iter().any(|e| e.contains("`corvid_csrf` is reserved") && e.contains("CSRF")), "{found:#?}");
    let json = errors(&route("body"));
    assert!(json.is_empty(), "{json:#?}");
}

/// `corvid_form`, the field a form carries its number in, is reserved as
/// `corvid_csrf` is, in the same words: for an action's input, a field of
/// its one input record, and a route's form record.
#[test]
fn no_input_of_a_form_can_take_the_form_numbers_name() {
    for source in [
        "action tag(corvid_form: String) -> String requires anyone:\n    return corvid_form\n",
        "type Tagged:\n    corvid_form: String\n\naction tag(t: Tagged) -> String requires anyone:\n    return t.corvid_form\n",
    ] {
        let found = errors(source);
        assert!(
            found.iter().any(|e| e.contains("has an input named `corvid_form`, the field a form for an action carries its own number in")),
            "{source}\n{found:#?}"
        );
    }
    let route = |body: &str| {
        format!("type Tagged:\n    corvid_form: String\n\ntraces: none\n\nserver api:\n    route POST \"/save\" {body} Tagged -> html:\n        return \"saved\"\n")
    };
    let found = errors(&route("form"));
    assert!(
        found.iter().any(|e| e.contains("field `corvid_form` is reserved: a form carries its own number under that name; rename the field")),
        "{found:#?}"
    );
    let json = errors(&route("body"));
    assert!(json.is_empty(), "a record read as JSON is not a form: {json:#?}");
}

/// `corvid_back`, the field a form drawn again after a refusal carries the
/// page it came from in, is reserved in the same words.
#[test]
fn no_input_of_a_form_can_take_the_name_of_the_page_it_came_from() {
    let found = errors("action tag(corvid_back: String) -> String requires anyone:\n    return corvid_back\n");
    assert!(
        found.iter().any(|e| e.contains("has an input named `corvid_back`, the field a form for an action carries the page it came from in")),
        "{found:#?}"
    );
    let route = "type Tagged:\n    corvid_back: String\n\ntraces: none\n\nserver api:\n    route POST \"/save\" form Tagged -> html:\n        return \"saved\"\n";
    let found = errors(route);
    assert!(
        found.iter().any(|e| e.contains("field `corvid_back` is reserved: a form carries the page it came from under that name; rename the field")),
        "{found:#?}"
    );
}

/// The rule holds for an action whose input record is declared in another
/// file: its form carries the same hidden fields.
#[test]
fn an_imported_input_record_cannot_take_a_name_of_the_forms_own() {
    for reserved in ["corvid_csrf", "corvid_form", "corvid_back"] {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("kinds.cor"), format!("public type Tagged:\n    {reserved}: String\n")).unwrap();
        let main = format!("import \"./kinds\" use Tagged\n\naction tag(t: Tagged) -> String requires anyone:\n    return t.{reserved}\n");
        let path = dir.path().join("main.cor");
        std::fs::write(&path, &main).unwrap();
        let found: Vec<String> = match corvid_driver::compile_to_ir_with_config_at_path(&main, &path, None) {
            Ok(_) => Vec::new(),
            Err(errors) => errors.into_iter().map(|e| e.message).collect(),
        };
        assert!(found.iter().any(|e| e.contains(&format!("action `tag` has an input named `{reserved}`"))), "{reserved}: {found:#?}");
    }
}

/// Forms take a field exactly when the server reads it from one form
/// value (`text_parameters::query_field_shape`): a type of plain variants
/// is a choice, and a shape the server reads but a form cannot show yet
/// is refused by name.
#[test]
fn a_route_form_takes_every_field_one_form_value_carries() {
    let route = |field: &str| {
        format!(
            "type Filter:\n    name: String\n    {field}\n\ntraces: none\n\nserver api:\n    route POST \"/save\" form Filter -> html:\n        return \"saved\"\n\nagent page() -> String:\n    return form_for(\"POST /save\", Filter(\"milk\", {}), \"Save\")\n",
            if field.contains("Column") { "Done" } else { "1.5" }
        )
    };
    let column = errors(&route("column: Column"));
    assert!(column.is_empty(), "{column:#?}");
    let duration = errors(&route("wait: Duration"));
    assert!(
        duration.iter().any(|e| e.contains("field `wait` is `Duration`, which a form cannot show yet")
            && e.contains("form fields are String, Int, Float, Bool, Decimal, Instant or a choice of plain options")),
        "{duration:#?}"
    );
}

/// Money and a moment are form fields: each is written as its exact
/// text, which the server reads with the type's own parser.
#[test]
fn a_form_takes_a_decimal_and_an_instant() {
    let found = errors(
        "type Payment:
    what: String
    amount: Decimal
    due: Instant

traces: none

server pay:
    route POST \"/pay\" form Payment -> html:
        return \"paid\"

agent page() -> String:
    return form_for(\"POST /pay\", \"Pay\")
",
    );
    assert!(found.is_empty(), "{found:#?}");
}

/// A form holds a value as the text the server reads back, the value's
/// public JSON as request text. A whole `Float` keeps its point, as
/// Corvid writes a `Float` everywhere else.
#[tokio::test]
async fn a_whole_float_in_a_form_keeps_its_point() {
    let html = rendered(
        r#"
type Weigh:
    grams: Float

action weigh(weigh: Weigh) -> Float requires permission("board.edit"):
    return weigh.grams

agent page() -> String:
    return form_for(weigh, Weigh(2.0), "Weigh") + button_for(weigh, Weigh(0.5), "Half")
"#,
    )
    .await;
    assert!(html.contains(r#"<input required type="number" step="any" data-corvid-unreadable="Write a number." name="grams" value="2.0">"#), "{html}");
    assert!(html.contains(r#"<input type="hidden" name="grams" value="0.5">"#), "{html}");
}

/// A form sends a field under its JSON key, so the key cannot be a name a
/// form keeps for itself either: for an action's one input record, and for
/// a route's form record. The same record read as JSON is not refused.
#[test]
fn no_field_of_a_form_can_be_sent_under_a_name_the_form_keeps() {
    let record = "type Tagged:\n    @json(key: \"corvid_csrf\")\n    token: String\n\n";
    let found = errors(&format!("{record}action tag(t: Tagged) -> String requires anyone:\n    return t.token\n"));
    assert!(found.iter().any(|e| e.contains("has an input named `corvid_csrf`, the field a form for an action carries its CSRF token in")), "{found:#?}");
    let route = |body: &str| format!("{record}traces: none\n\nserver api:\n    route POST \"/save\" {body} Tagged -> html:\n        return \"saved\"\n");
    let found = errors(&route("form"));
    assert!(
        found.iter().any(|e| e.contains("field `token` has the JSON key `corvid_csrf`, which is reserved: a form carries its CSRF token under that name; give the field another key")),
        "{found:#?}"
    );
    let json = errors(&route("body"));
    assert!(json.is_empty(), "a record read as JSON is not a form: {json:#?}");
}
