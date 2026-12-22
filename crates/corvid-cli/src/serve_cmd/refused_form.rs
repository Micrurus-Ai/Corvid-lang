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
//! A built server draws the same page through the same function. It does
//! not yet hand that function the program's forms, so when a post says
//! which form it is, a built server's button says the action's name where
//! this one says the words that form had
//! (docs/proposals/a-refused-form-keeps-its-buttons-words.md, slice 2).

use std::collections::HashMap;

use axum::body::{Body, Bytes};
use axum::response::{Html, IntoResponse, Response};
use corvid_ir::IrType;
use corvid_resolve::DefId;
use corvid_runtime::browser_forms::FormField;
use corvid_runtime::refused_form::{refused_form_page_among, FormInput};

use crate::action_calls::ActionEndpoint;

/// The page that brings the form posted as `body` to `endpoint` back, for
/// the refusal `json`, drawn by the one answer a built server draws too
/// (`corvid_runtime::refused_form`). Its button says what the form's own
/// said, when the post says which of the program's forms it is.
pub(super) fn page(
    ir: &corvid_ir::IrFile,
    endpoint: &ActionEndpoint,
    body: &[u8],
    json: &serde_json::Value,
    back: &str,
) -> Option<String> {
    let types_by_id: HashMap<DefId, &IrType> = ir.types.iter().map(|declared| (declared.id, declared)).collect();
    let input = match &endpoint.whole_input {
        Some(record) => FormInput::Record(record),
        // Each parameter with the rule it is read holding, so the form
        // draws what the server checks.
        None => FormInput::Parameters(
            endpoint.params.iter().zip(&endpoint.rules).map(|((name, ty), rule)| FormField::parameter(name, ty, rule.as_ref())).collect(),
        ),
    };
    refused_form_page_among(&ir.forms, &endpoint.name, &endpoint.path, input, std::str::from_utf8(body).ok()?, json, back, &types_by_id)
}

/// The action's `400` for a browser's form: `Ok` with the form again when
/// it can be drawn, or `Err` with the answer as it was, for the page that
/// says what to fix. The form drawn again loads the script a form drawn by
/// a route's page loads (`scripts`), so it is sent and checked as that one is.
pub(super) async fn answer(
    ir: &corvid_ir::IrFile,
    endpoint: &ActionEndpoint,
    posted: &Bytes,
    answer: Response,
    back: &str,
    scripts: &super::browser_asset::PageScripts,
) -> Result<Response, Response> {
    let (parts, body) = answer.into_parts();
    let body = axum::body::to_bytes(body, 1 << 20).await.unwrap_or_default();
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap_or(serde_json::Value::Null);
    match page(ir, endpoint, posted, &json, back) {
        Some(mut page) => {
            scripts.attach_forms_script(&mut page);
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
