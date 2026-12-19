//! A form a person posted to an action and the server refused comes back
//! to them (docs/proposals/a-refused-form-comes-back.md): the action's
//! form again, each field holding what they typed, the sentence that says
//! what to fix under each refused field, and focus on the first.
//!
//! `corvid serve` and a built server's route runner both answer through
//! [`refused_form_page`], so a person gets the same page from either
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
    /// The action's input parameters, by name, in order.
    Parameters(&'a [(String, Type)]),
}

/// Each refused field of a refusal's JSON, with the sentence a person is
/// shown for it: every entry of `refused` (a value its type or `where`
/// rule refused), or the one field a calc rule of the program's own
/// refused, said in the author's words.
pub fn refused_fields(json: &J) -> Vec<(String, String)> {
    if let Some(entries) = json.get("refused").and_then(|refused| refused.as_array()) {
        return entries
            .iter()
            .filter_map(|entry| {
                let path = entry.get("path")?.as_str()?;
                let message = entry.get("message").and_then(|message| message.as_str()).unwrap_or("");
                Some((path.to_string(), browser_answers::refused_field_sentence(message)))
            })
            .collect();
    }
    match json.get("field").and_then(|field| field.as_str()) {
        // A calc rule names its field as `Record.field`.
        Some(field) => {
            let name = field.rsplit('.').next().unwrap_or(field);
            vec![(name.to_string(), browser_answers::refused_value_sentence(json))]
        }
        None => Vec::new(),
    }
}

/// A label belongs to this record only. Keep the path in the response
/// untouched so the browser can still link the sentence to its control.
pub fn labelled_sentence(fields: &[corvid_ir::IrField], entry: &J) -> Option<String> {
    use corvid_ast::Measured;
    let path = entry["path"].as_str()?;
    let field = fields.iter().find(|f| f.name == path)?;
    let label = field.label.as_deref()?;
    if let Some(rule) = &field.refinement {
        if entry["rule"] == rule.describe() {
            let measured = match field.ty {
                Type::Int => Measured::Number,
                Type::List(_) => Measured::Items,
                _ => Measured::Characters,
            };
            if let Some(expected) = rule.in_words(measured) {
                return Some(format!("{label} must be {expected}."));
            }
        }
    }
    let message = entry["message"].as_str()?;
    Some(format!("{label}: {}", browser_answers::refused_field_sentence(message)))
}

/// The page that brings the form `posted` (form-encoded text) to the
/// action `name` at `path` back, for the refusal `json`; `None` when
/// there is no field to show it beside, the posted text does not read as
/// a form, or the form cannot be drawn.
///
/// The button says the action's name as words. [`refused_form_page_among`]
/// is the same page for a server that knows the program's forms, and
/// gives the button the words its own form had.
pub fn refused_form_page(name: &str, path: &str, input: FormInput<'_>, posted: &str, json: &J, back: &str, types: &Types<'_>) -> Option<String> {
    refused_form_page_among(&[], name, path, input, posted, json, back, types)
}

/// [`refused_form_page`], with the button the form had when the post
/// says which of the program's `forms` it is ([`posted_form`]): the label
/// the source gave that `form_for` call. The button says the action's
/// name as words otherwise.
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
/// route's form again at `target` (`POST /books`, the address it was
/// posted to), holding what was typed, with each refused field marked.
/// The heading names the record (`Book: one thing to fix`). `None` as for
/// [`refused_form_page`].
pub fn refused_route_form_page(target: &str, record: &Type, posted: &str, json: &J, back: &str, types: &Types<'_>) -> Option<String> {
    refused_route_form_page_among(&[], target, record, posted, json, back, types)
}

/// [`refused_route_form_page`], with the button the form had when the
/// post says which of the program's `forms` it is ([`posted_form`]).
pub fn refused_route_form_page_among(forms: &[IrForm], target: &str, record: &Type, posted: &str, json: &J, back: &str, types: &Types<'_>) -> Option<String> {
    let name = types.get(record_id(record)?)?.name.clone();
    refused_page(forms, &name, FormTarget::Route(target), FormInput::Record(record), ROUTE_FORM_BUTTON, posted, json, back, types)
}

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
    let fields: Vec<FormField<'_>> = match input {
        FormInput::Record(record) => {
            let declared = &types.get(record_id(record)?)?.fields;
            if let Some(entries) = json["refused"].as_array() {
                for (entry, (_, sentence)) in entries.iter().filter(|e| e["path"].is_string()).zip(&mut refused) {
                    if let Some(words) = labelled_sentence(declared, entry) {
                        *sentence = words;
                    }
                }
            } else if let Some((field, sentence)) = refused.first_mut() {
                // A calc supplies its own sentence, without the field's name.
                if let Some(label) = declared.iter().find(|f| f.name == *field).and_then(|f| f.label.as_deref()) {
                    *sentence = format!("{label}: {sentence}");
                }
            }
            declared.iter().map(FormField::from).collect()
        }
        FormInput::Parameters(params) => params.iter().map(|(name, ty)| FormField { name, label: None, ty, rule: None }).collect(),
    };
    let form = refused_form(target, &fields, &given, &refused, button, own.map(|form| form.number), types)?;
    Some(browser_answers::refused_form_page(name, &form, &refused, back, &fields))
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

    #[test]
    fn every_refused_field_is_named_with_a_sentence_for_a_person() {
        let every = serde_json::json!({
            "error": "invalid_form",
            "refused": [
                { "path": "quantity", "message": "`12` is not a number between 1 and 10", "found": "12" },
                { "path": "owner_email", "message": "is required", "found": "nothing" },
            ],
        });
        assert_eq!(
            refused_fields(&every),
            vec![
                ("quantity".to_string(), "\"12\" is not a number between 1 and 10.".to_string()),
                ("owner_email".to_string(), "Fill this in.".to_string()),
            ]
        );
        let rule = serde_json::json!({ "error": "invalid_form", "field": "Order.sku", "rule": "valid_sku", "message": "Write a code like AB-1234" });
        assert_eq!(refused_fields(&rule), vec![("sku".to_string(), "Write a code like AB-1234".to_string())]);
        assert!(refused_fields(&serde_json::json!({ "error": "invalid_form", "detail": "form body is not form data" })).is_empty());
    }
}
