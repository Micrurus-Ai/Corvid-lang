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
pub fn refused_form_page(name: &str, path: &str, input: FormInput<'_>, posted: &str, json: &J, back: &str, types: &Types<'_>) -> Option<String> {
    let label = readable_label(name);
    refused_page(name, FormTarget::Action(path), input, &label, posted, json, back, types)
}

/// The button of a route's form drawn again. The form a page drew had a
/// label of the page's own, which the refusal does not carry, so the
/// button says plainly what it does.
pub const ROUTE_FORM_BUTTON: &str = "Send";

/// A form posted to a route that reads one (`route POST "/books" form
/// Book`), refused for its values, comes back as an action's does: the
/// route's form again at `target` (`POST /books`, the address it was
/// posted to), holding what was typed, with each refused field marked.
/// The heading names the record (`Book: one thing to fix`). `None` as for
/// [`refused_form_page`].
pub fn refused_route_form_page(target: &str, record: &Type, posted: &str, json: &J, back: &str, types: &Types<'_>) -> Option<String> {
    let name = types.get(record_id(record)?)?.name.clone();
    refused_page(&name, FormTarget::Route(target), FormInput::Record(record), ROUTE_FORM_BUTTON, posted, json, back, types)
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
/// `target` with a button that says `button`.
#[allow(clippy::too_many_arguments)]
fn refused_page(name: &str, target: FormTarget<'_>, input: FormInput<'_>, button: &str, posted: &str, json: &J, back: &str, types: &Types<'_>) -> Option<String> {
    let mut refused = refused_fields(json);
    if refused.is_empty() {
        return None;
    }
    let given = corvid_text::form_values(posted).ok()?;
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
    let form = refused_form(target, &fields, &given, &refused, button, types)?;
    Some(browser_answers::refused_form_page(name, &form, &refused, back, &fields))
}

#[cfg(test)]
mod tests {
    use super::*;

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
