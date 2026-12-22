//! The interpreter's side of `form_for`, `button_for`, `address_for` and
//! the fields a page script reads: it hands each value's public JSON to
//! the one drawing in `corvid_runtime::browser_forms`, which a built
//! program calls too, and turns a refusal into an error at the call.

use crate::public_json::encode_public_json;
use crate::errors::{InterpError, InterpErrorKind};
use crate::value::{ListValue, MapValue, Value};
use corvid_ast::Span;
use corvid_ir::IrType;
use corvid_resolve::DefId;
use corvid_runtime::browser_forms;
use corvid_types::Type;
use std::collections::HashMap;

pub use corvid_runtime::browser_forms::{refused_action_form, FormField};

pub(super) fn invalid_form(span: Span) -> InterpError {
    refusal(browser_forms::INVALID_FORM.to_string(), span)
}

fn refusal(sentence: String, span: Span) -> InterpError {
    InterpError::new(InterpErrorKind::Other(sentence), span)
}

fn html(drawn: Result<String, String>, span: Span) -> Result<Value, InterpError> {
    drawn.map(|html| Value::String(html.into())).map_err(|sentence| refusal(sentence, span))
}

/// The record a value is, for a form drawn over its fields.
fn record_of(value: &Value, span: Span) -> Result<DefId, InterpError> {
    match value {
        Value::Struct(values) => Ok(values.type_id()),
        _ => Err(invalid_form(span)),
    }
}

/// `value`, of type `ty`, as its public JSON: what native code hands the
/// drawing too, so an `Option` that holds nothing is `null` and one that
/// holds a value is that value, on both tiers.
fn public_json(value: &Value, ty: &Type, types: &HashMap<DefId, &IrType>, span: Span) -> Result<serde_json::Value, InterpError> {
    encode_public_json(value, ty, types).map_err(|_| invalid_form(span))
}

/// The declared type of a value a form sends as one piece of text, or
/// `None` for a value no form control holds. The drawing checks the type
/// again, as it does for a built program's.
fn text_type(value: &Value) -> Option<Type> {
    Some(match value {
        Value::String(_) => Type::String,
        Value::Int(_) => Type::Int,
        Value::Float(_) => Type::Float,
        Value::Bool(_) => Type::Bool,
        Value::Enum(e) => Type::Struct(e.type_id()),
        Value::Decimal(_) => Type::Decimal,
        Value::Instant(_) => Type::Instant,
        Value::Struct(values) => Type::Struct(values.type_id()),
        _ => return None,
    })
}

/// `form_for("POST /save", initial, label)`: a form for a declared route.
pub(super) fn render(target: &str, initial: &Value, label: &str, number: Option<u32>, types: &HashMap<DefId, &IrType>, span: Span) -> Result<Value, InterpError> {
    let record = record_of(initial, span)?;
    let initial = public_json(initial, &Type::Struct(record), types, span)?;
    html(browser_forms::route_form(target, record, &initial, label, number, types), span)
}

/// `address_for("GET /notes/{id}", id, values)`: the route's path with
/// each `{part}` filled from `given` in order, then its query written
/// from the record that follows them.
pub(super) fn address(target: &str, given: &[Value], types: &HashMap<DefId, &IrType>, span: Span) -> Result<Value, InterpError> {
    let given = given
        .iter()
        .map(|value| {
            let ty = text_type(value).ok_or_else(|| invalid_form(span))?;
            let json = public_json(value, &ty, types, span)?;
            Ok((ty, json))
        })
        .collect::<Result<Vec<_>, InterpError>>()?;
    html(browser_forms::route_address(target, &given, types), span)
}

/// `form_for(action, initial, label)`: a form editing the action's input.
pub(super) fn render_action(path: &str, initial: &Value, label: &str, number: Option<u32>, types: &HashMap<DefId, &IrType>, span: Span) -> Result<Value, InterpError> {
    let record = record_of(initial, span)?;
    let initial = public_json(initial, &Type::Struct(record), types, span)?;
    html(browser_forms::action_form(path, record, &initial, label, number, types), span)
}

/// `button_for(action, value, label)`: one button that posts `value` as
/// the action's input.
pub(super) fn render_action_button(
    path: &str,
    value: &Value,
    label: &str,
    field: &str,
    types: &HashMap<DefId, &IrType>,
    span: Span,
) -> Result<Value, InterpError> {
    let ty = text_type(value).ok_or_else(|| invalid_form(span))?;
    let json = public_json(value, &ty, types, span)?;
    html(browser_forms::action_button(path, &ty, &json, label, field, types), span)
}

/// `form_for(target, label)`: the form for `record` with nothing filled in.
pub(super) fn render_blank(
    target: &str,
    record: DefId,
    label: &str,
    for_action: bool,
    number: Option<u32>,
    types: &HashMap<DefId, &IrType>,
    span: Span,
) -> Result<Value, InterpError> {
    html(browser_forms::blank_form(target, record, label, for_action, number, types), span)
}

/// The fields a page script reads, as a map from each field's path to its
/// row of text.
pub(super) fn browser_fields(initial: &Value, types: &HashMap<DefId, &IrType>, span: Span) -> Result<Value, InterpError> {
    let Value::Struct(values) = initial else {
        return Err(refusal(browser_forms::INVALID_BROWSER_STATE.to_string(), span));
    };
    let record = values.type_id();
    let json = encode_public_json(initial, &Type::Struct(record), types)
        .map_err(|_| refusal(browser_forms::INVALID_BROWSER_STATE.to_string(), span))?;
    let fields = browser_forms::browser_fields(record, &json, types).map_err(|sentence| refusal(sentence, span))?;
    Ok(Value::Map(MapValue::new(fields.into_iter().map(|(path, row)| {
        (Value::String(path.into()), Value::List(ListValue::new(row.into_iter().map(|text| Value::String(text.into())))))
    }))))
}
