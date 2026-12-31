//! A form a person posted to an action and the server refused comes back
//! to them (docs/proposals/a-refused-form-comes-back.md): the action's
//! form again, each field holding what they typed, the sentence that says
//! what to fix under each refused field, and focus on the first.
//!
//! `corvid serve` and a built server's route runner both answer through
//! [`refused_form_page_among`], so a person gets the same page from either
//! (docs/proposals/forms-in-native-code.md, slice 3). Every word comes
//! from the refusal's JSON and the program's declarations.

use crate::browser_answers;
use crate::browser_forms::{refused_form, FormField, FormTarget, Types};
use crate::readable_label::readable_label;
use corvid_ir::IrForm;
use corvid_types::action_input::FORM_NUMBER_FIELD;
use corvid_types::Type;
use serde_json::Value as J;

/// What an action's form holds: the fields of its one input record, or
/// one field per input parameter, as `form_for` draws it.
pub enum FormInput<'a> {
    /// The action takes one record, the whole input.
    Record(&'a Type),
    /// The action's input parameters, in order, each with the `where` rule
    /// written on it ([`FormField::parameter`]), so a ruled parameter's
    /// control is drawn as a record's field with that rule is.
    Parameters(Vec<FormField<'a>>),
}

/// One refused value of a refusal's JSON, as its entry says it. A page
/// reads these three keys and nothing else of the answer: it takes no
/// sentence apart and words nothing itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefusedField {
    /// Where the value sits in what was sent: for a form, the field's name.
    pub path: String,
    /// What a page calls the field: its `shown as`, or the label made
    /// from its name. Empty when the whole of the request was refused.
    pub label: String,
    /// The one sentence that says what to write there. It names no field,
    /// so it stands alone under the field, whose label is drawn above it.
    pub message: String,
}

impl RefusedField {
    /// This refusal where no field is drawn beside it, in the list at the
    /// top of a page or on a page of its own: the label, then the
    /// sentence (`Seats: Write a number between 1 and 6.`). One style
    /// whichever rule refused the value.
    pub fn listed(&self) -> String {
        if self.label.is_empty() {
            self.message.clone()
        } else {
            format!("{}: {}", self.label, self.message)
        }
    }
}

/// Each refused value of a refusal's JSON: every entry of its `refused`
/// list, whichever kind of rule refused the value.
pub fn refused_fields(json: &J) -> Vec<RefusedField> {
    let Some(entries) = json.get("refused").and_then(|refused| refused.as_array()) else { return Vec::new() };
    let text = |entry: &J, key: &str| entry.get(key).and_then(|value| value.as_str()).unwrap_or("").to_string();
    entries
        .iter()
        .filter(|entry| entry.get("path").is_some_and(|path| path.is_string()))
        .map(|entry| RefusedField { path: text(entry, "path"), label: text(entry, "label"), message: text(entry, "message") })
        .collect()
}

/// The page that brings the form `posted` (form-encoded text) to the
/// action `name` at `path` back, for the refusal `json`; `None` when
/// there is no field to show it beside, the posted text does not read as
/// a form, or the form cannot be drawn.
///
/// The button has the words its own form had when the post says which of
/// the program's `forms` it is ([`posted_form`]): the label the source
/// gave that `form_for` call. It says the action's name as words
/// otherwise.
#[allow(clippy::too_many_arguments)]
pub fn refused_form_page_among(
    forms: &[IrForm],
    name: &str,
    path: &str,
    input: FormInput<'_>,
    posted: &str,
    json: &J,
    back: &str,
    types: &Types<'_>,
) -> Option<String> {
    let label = readable_label(name);
    refused_page(forms, name, FormTarget::Action(path), input, &label, posted, json, back, types)
}

/// The form of the program a posted form says it is, by the number in
/// its [`FORM_NUMBER_FIELD`]: one of `forms`, and one that posts to
/// `target`, the address the request came to. `None` when the post names
/// no form, names one more than once, gives something that is not a
/// form's number, or names a form that posts elsewhere.
///
/// The number is the only thing read from the field, and it only chooses
/// among forms the program declares for this address: nothing a caller
/// sends is ever written on a page as a button's words.
pub fn posted_form<'a>(forms: &'a [IrForm], given: &std::collections::HashMap<String, Vec<String>>, target: FormTarget<'_>) -> Option<&'a IrForm> {
    let [text] = given.get(FORM_NUMBER_FIELD)?.as_slice() else { return None };
    // Digits only: `+1` and ` 1` are not what a form drawn here sends.
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let number: u32 = text.parse().ok()?;
    forms.iter().find(|form| form.number == number).filter(|form| target.is(&form.target))
}

/// The button of a route's form drawn again when the post does not say
/// which form of the program it is, or that form's label is not written
/// in the source: the button says plainly what it does.
pub const ROUTE_FORM_BUTTON: &str = "Send";

/// A form posted to a route that reads one (`route POST "/books" form
/// Book`), refused for its values, comes back as an action's does: the
/// route's form again at `target` (`POST /books?shelf=3`, the address it
/// was posted to, its query with it, since the route reads that too),
/// holding what was typed, with each refused field marked. `None` when the
/// query is what was refused: the form holds none of its fields.
/// The heading names the record (`Book: one thing to fix`). `None` as for
/// [`refused_form_page_among`]. The button is the one the form had when
/// the post says which of the program's `forms` it is ([`posted_form`]),
/// and [`ROUTE_FORM_BUTTON`] otherwise.
pub fn refused_route_form_page_among(forms: &[IrForm], target: &str, record: &Type, posted: &str, json: &J, back: &str, types: &Types<'_>) -> Option<String> {
    if json.get("error").and_then(J::as_str) == Some("invalid_query") {
        return None;
    }
    let name = types.get(record_id(record)?)?.name.clone();
    refused_page(forms, &name, FormTarget::Route(target), FormInput::Record(record), ROUTE_FORM_BUTTON, posted, json, back, types)
}

/// What a page calls a form posted to a route at `target` (`POST /refunds`):
/// the words the source put on its button, when the post says which of the
/// program's `forms` it is ([`posted_form`]) and those words are written;
/// the name of the route's `record` as words otherwise (`CloseRequest` is
/// "Close request"); and [`A_ROUTE_FORM`] when neither is known.
pub fn route_form_name(forms: &[IrForm], target: &str, record: &Type, posted: &str, types: &Types<'_>) -> String {
    let given = corvid_text::form_values(posted).ok();
    let own = given.as_ref().and_then(|given| posted_form(forms, given, FormTarget::Route(target)));
    if let Some(label) = own.and_then(|form| form.label.as_deref()) {
        return label.to_string();
    }
    record_id(record).and_then(|id| types.get(id)).map_or_else(|| A_ROUTE_FORM.to_string(), |declared| readable_label(&declared.name))
}

/// A route's form whose record is not known, as a page names it.
pub const A_ROUTE_FORM: &str = "Your request";

/// The id of a record type, declared here or imported.
fn record_id(record: &Type) -> Option<&corvid_resolve::DefId> {
    match record {
        Type::Struct(id) => Some(id),
        Type::ImportedStruct(record) => Some(&record.def_id),
        _ => None,
    }
}

/// The page for either target: `name` heads it, and the form posts to
/// `target`. Its button says what the form's own did, when the post says
/// which of `forms` it is and the source wrote that form's label as text;
/// `button` otherwise.
#[allow(clippy::too_many_arguments)]
fn refused_page(
    forms: &[IrForm],
    name: &str,
    target: FormTarget<'_>,
    input: FormInput<'_>,
    button: &str,
    posted: &str,
    json: &J,
    back: &str,
    types: &Types<'_>,
) -> Option<String> {
    let mut refused = refused_fields(json);
    if refused.is_empty() {
        return None;
    }
    let given = corvid_text::form_values(posted).ok()?;
    let own = posted_form(forms, &given, target);
    let button = own.and_then(|form| form.label.as_deref()).unwrap_or(button);
    let (given, fields): (_, Vec<FormField<'_>>) = match input {
        // What was typed is read as the servers read it: a record's field
        // under its JSON key, which is what its control sends it as.
        FormInput::Record(record) => {
            let declared = &types.get(record_id(record)?)?.fields;
            (corvid_public_json::request_names::under_their_keys(&given, declared).into_owned(), declared.iter().map(FormField::from).collect())
        }
        FormInput::Parameters(params) => (given, params),
    };
    // Each refusal is shown at the control its path is of. One the program
    // returned (`Type.field.check`) names a field by its Corvid name, so a
    // path that is no control's is that field's.
    for one in &mut refused {
        let at = |path_of: fn(&FormField<'_>) -> String| fields.iter().find(|field| path_of(field) == one.path).map(|field| field.sent_as.to_string());
        let control = at(|field| corvid_public_json::request_names::path_in_request_text(field.sent_as)).or_else(|| at(|field| field.name.to_string()));
        if let Some(control) = control {
            one.path = control;
        }
    }
    // Under a field, the sentence alone: the label is drawn just above it.
    let under: Vec<(String, String)> = refused.iter().map(|field| (field.path.clone(), field.message.clone())).collect();
    // In the list at the top, the label and the sentence, linked to the
    // field when the form draws one of that name. A refusal that names no
    // field of the form (the whole request, or a field the program refused
    // that the form does not hold) is listed with no link to follow.
    let drawn = |path: &str| fields.iter().any(|field| field.sent_as == path);
    let listed: Vec<(String, String)> =
        refused.iter().map(|field| (if drawn(&field.path) { field.path.clone() } else { String::new() }, field.listed())).collect();
    let form = refused_form(target, &fields, &given, &under, button, own.map(|form| form.number), Some(back), types)?;
    Some(browser_answers::refused_form_page(name, &form, &listed, back))
}

#[cfg(test)]
mod tests {
    use super::*;
    use corvid_ir::IrFormTarget;

    #[test]
    fn a_posted_number_names_a_form_only_among_the_forms_for_the_address_posted_to() {
        let forms = [
            IrForm { number: 1, target: IrFormTarget::Action("/actions/place_hold".into()), label: Some("Hold this book".into()) },
            IrForm { number: 2, target: IrFormTarget::Route("POST /books".into()), label: Some("Add book".into()) },
            IrForm { number: 3, target: IrFormTarget::Action("/actions/place_hold".into()), label: None },
        ];
        let hold = FormTarget::Action("/actions/place_hold");
        let found = |posted: &str, target| posted_form(&forms, &corvid_text::form_values(posted).unwrap(), target).map(|form| form.number);
        assert_eq!(found("book=&corvid_form=1", hold), Some(1));
        assert_eq!(found("corvid_form=3", hold), Some(3), "a form with no written label is still this address's form");
        assert_eq!(found("corvid_form=2", FormTarget::Route("POST /books")), Some(2));
        assert_eq!(found("corvid_form=2", FormTarget::Route("POST /books?from=mail")), Some(2), "with a query it is the same route's");
        assert_eq!(found("corvid_form=2", FormTarget::Route("POST /books/new?at=/books")), None);
        // Another address's form, however it is named.
        assert_eq!(found("corvid_form=2", hold), None);
        assert_eq!(found("corvid_form=1", FormTarget::Route("POST /books")), None);
        assert_eq!(found("corvid_form=1", FormTarget::Route("/actions/place_hold")), None);
        assert_eq!(found("corvid_form=1", FormTarget::Action("/actions/cancel_hold")), None);
        // Nothing, junk, a number no form has, and a number given twice.
        for posted in ["book=", "corvid_form=", "corvid_form=Hold+this+book", "corvid_form=%2B1", "corvid_form=+1", "corvid_form=1.0", "corvid_form=0", "corvid_form=4", "corvid_form=99999999999", "corvid_form=1&corvid_form=1"] {
            assert_eq!(found(posted, hold), None, "{posted}");
        }
    }

    /// A route's form is called by its button's words when the post says
    /// which form it is, and never by a form of another address.
    #[test]
    fn a_route_form_is_named_by_its_own_buttons_words() {
        let forms = [
            IrForm { number: 1, target: IrFormTarget::Route("POST /refunds".into()), label: Some("Ask for a refund".into()) },
            IrForm { number: 2, target: IrFormTarget::Route("POST /books".into()), label: Some("Add book".into()) },
        ];
        let types = Types::new();
        let name = |posted: &str| route_form_name(&forms, "POST /refunds", &Type::Int, posted, &types);
        assert_eq!(name("corvid_form=1&ticket=7"), "Ask for a refund");
        assert_eq!(name("corvid_form=2&ticket=7"), A_ROUTE_FORM);
        assert_eq!(name("ticket=7"), A_ROUTE_FORM);
    }

    /// A form drawn again says the page it first came from, so that once
    /// it is corrected and accepted the person goes back there. Before, it
    /// said nothing, and the way back was the address the form is posted
    /// to, which answered `405`.
    #[test]
    fn a_form_drawn_again_says_the_page_it_came_from() {
        let types = Types::new();
        let refusal = serde_json::json!({ "refused": [{ "path": "name", "label": "Name", "message": "Fill this in." }] });
        let name = || FormInput::Parameters(vec![FormField::parameter("name", &Type::String, None)]);
        let page = refused_form_page_among(&[], "add_item", "/actions/add_item", name(), "name=", &refusal, "/list?room=Hall&x=\"y\"", &types).expect("a page");
        assert!(page.contains("<input type=\"hidden\" name=\"corvid_back\" value=\"/list?room=Hall&amp;x=&quot;y&quot;\">"), "{page}");
        // Refused a second time, it says the same page: the way back it is
        // given is the one read from the first (`browser_answers::back_of`).
        assert_eq!(page.matches("name=\"corvid_back\"").count(), 1, "{page}");
        assert!(page.contains("<a href=\"/list?room=Hall&amp;x=&quot;y&quot;\">Back</a>"), "{page}");
    }

    /// A page reads each entry's `path`, `label` and `message` as they
    /// are: the sentence alone goes under the field, and the label with
    /// the sentence in the list at the top, whichever rule refused it.
    #[test]
    fn every_refused_field_is_read_from_its_entry_and_no_sentence_is_taken_apart() {
        let every = serde_json::json!({
            "error": "invalid_form",
            "detail": "`quantity`: Write a number between 1 and 10. (2 more values were refused.)",
            "field": "Order.sku", "rule": "valid_sku", "message": "Write a code like AB-1234",
            "refused": [
                { "path": "quantity", "label": "How many", "message": "Write a number between 1 and 10.", "found": "12", "rule": "between(1, 10)" },
                { "path": "owner_email", "label": "Owner email", "message": "Fill this in.", "found": "nothing", "rule": "String" },
                { "path": "sku", "label": "Sku", "message": "Write a code like AB-1234", "found": "\"x\"", "rule": "valid_sku" },
            ],
        });
        let field = |path: &str, label: &str, message: &str| RefusedField { path: path.into(), label: label.into(), message: message.into() };
        let refused = refused_fields(&every);
        assert_eq!(
            refused,
            vec![
                field("quantity", "How many", "Write a number between 1 and 10."),
                field("owner_email", "Owner email", "Fill this in."),
                // The author's words, as they wrote them.
                field("sku", "Sku", "Write a code like AB-1234"),
            ]
        );
        let listed: Vec<String> = refused.iter().map(RefusedField::listed).collect();
        assert_eq!(listed, ["How many: Write a number between 1 and 10.", "Owner email: Fill this in.", "Sku: Write a code like AB-1234"]);
        // The whole of the request names no field.
        assert_eq!(field("", "", "Send an object.").listed(), "Send an object.");
        // An answer with no list names no field: nothing is read out of `detail` or the keys beside it.
        assert!(refused_fields(&serde_json::json!({ "error": "invalid_form", "detail": "form body is not form data" })).is_empty());
        assert!(refused_fields(&serde_json::json!({ "error": "invalid_form", "field": "Order.sku", "rule": "valid_sku", "message": "Write a code like AB-1234" })).is_empty());
    }
}
