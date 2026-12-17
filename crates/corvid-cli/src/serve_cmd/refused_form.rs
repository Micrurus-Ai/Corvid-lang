//! A form a person posted to an action and the server refused comes back
//! to them (docs/proposals/a-refused-form-comes-back.md, slice 2): the
//! action's form again, each field holding what they typed, the sentence
//! that says what to fix under each refused field, and focus on the first.
//!
//! The answer stays `400`, and only a browser's form gets the page: a
//! program sending JSON, or the page script, is answered the refusal's
//! JSON as before. Every word comes from that JSON and the program's
//! declarations, through `corvid_runtime::browser_answers`.
//!
//! A built server does not draw forms yet, so a form posted to one by hand
//! gets the page that says what to fix without the form. That narrowing is
//! named in the proposal and held by the test that compares the servers.

use std::collections::HashMap;

use axum::body::{Body, Bytes};
use axum::response::{Html, IntoResponse, Response};
use corvid_ir::IrType;
use corvid_resolve::DefId;
use corvid_runtime::browser_answers;
use corvid_types::Type;

use crate::action_calls::ActionEndpoint;

/// Each refused field of a refusal's JSON, with the sentence a person is
/// shown for it: every entry of `refused` (a value its type or `where`
/// rule refused), or the one field a calc rule of the program's own
/// refused, said in the author's words.
pub(super) fn refused_fields(json: &serde_json::Value) -> Vec<(String, String)> {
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

/// The page that brings the form posted as `body` to `endpoint` back, for
/// the refusal `json`; `None` when there is no field to show it beside,
/// or the form cannot be drawn.
pub(super) fn page(
    ir: &corvid_ir::IrFile,
    endpoint: &ActionEndpoint,
    body: &[u8],
    json: &serde_json::Value,
    back: &str,
) -> Option<String> {
    let refused = refused_fields(json);
    if refused.is_empty() {
        return None;
    }
    let given = crate::request_text::urlencoded_values(std::str::from_utf8(body).ok()?).ok()?;
    let types_by_id: HashMap<DefId, &IrType> = ir.types.iter().map(|declared| (declared.id, declared)).collect();
    // The form `form_for` draws: the record's fields when the action takes
    // one record, otherwise one field per parameter.
    let fields: Vec<corvid_runtime::browser_forms::FormField<'_>> = match &endpoint.whole_input {
        Some(record) => {
            let id = match record {
                Type::Struct(id) => id,
                Type::ImportedStruct(record) => &record.def_id,
                _ => return None,
            };
            types_by_id
                .get(id)?
                .fields
                .iter()
                .map(|field| corvid_runtime::browser_forms::FormField { name: &field.name, ty: &field.ty, rule: field.refinement.as_ref() })
                .collect()
        }
        None => endpoint.params.iter().map(|(name, ty)| corvid_runtime::browser_forms::FormField { name, ty, rule: None }).collect(),
    };
    let label = corvid_runtime::readable_label::readable_label(&endpoint.name);
    let form = corvid_runtime::browser_forms::refused_action_form(&endpoint.path, &fields, &given, &refused, &label, &types_by_id)?;
    Some(browser_answers::refused_form_page(&endpoint.name, &form, &refused, back))
}

/// The action's `400` for a browser's form: `Ok` with the form again when
/// it can be drawn, or `Err` with the answer as it was, for the page that
/// says what to fix.
pub(super) async fn answer(ir: &corvid_ir::IrFile, endpoint: &ActionEndpoint, posted: &Bytes, answer: Response, back: &str) -> Result<Response, Response> {
    let (parts, body) = answer.into_parts();
    let body = axum::body::to_bytes(body, 1 << 20).await.unwrap_or_default();
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap_or(serde_json::Value::Null);
    match page(ir, endpoint, posted, &json, back) {
        Some(page) => {
            // Headers the refusal carried (a trace id, a cookie) stay.
            let mut page = (parts.status, Html(page)).into_response();
            for (name, value) in &parts.headers {
                if name != axum::http::header::CONTENT_TYPE && name != axum::http::header::CONTENT_LENGTH {
                    page.headers_mut().append(name.clone(), value.clone());
                }
            }
            Ok(page)
        }
        None => Err(Response::from_parts(parts, Body::from(body))),
    }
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
