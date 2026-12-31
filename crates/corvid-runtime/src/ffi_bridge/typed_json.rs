//! `T.from_json(text)` and `value.to_json()` for native programs.
//!
//! Compiled code passes the JSON text or the value, the plan the
//! compiler wrote for the type, and a table of typeinfo pointers the
//! plan indexes. Both directions run the shared public JSON mapping
//! (`corvid-public-json`), so a native program accepts and produces
//! exactly the JSON the interpreter does. This module only builds and
//! reads native heap values for it, laid out as
//! [`crate::native_layout`] describes.

#![deny(clippy::undocumented_unsafe_blocks)]

use crate::abi::CorvidString;
use crate::native_layout::{
    record_payload_bytes, variant_payload_bytes, OPTION_PAYLOAD_BYTES, OPTION_PAYLOAD_OFFSET,
    RESULT_PAYLOAD_BYTES, RESULT_PAYLOAD_OFFSET, RESULT_TAG_ERR, RESULT_TAG_OFFSET, RESULT_TAG_OK, SLOT_BYTES,
};
use corvid_ir::IrType;
use corvid_public_json::{DecodePlan, JsonDecodeError, Shape, UnknownFields, ValueBuilder};
use corvid_types::Type;
use serde_json::Value as J;
use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::{Arc, Mutex, OnceLock};

extern "C" {
    fn corvid_alloc_typed(payload_bytes: i64, typeinfo: *const c_void) -> *mut u8;
    fn corvid_release(payload: *const u8);
    fn corvid_string_from_bytes(bytes: *const u8, length: i64) -> *const u8;
    fn corvid_list_new(capacity: i64, typeinfo: *const c_void) -> *mut c_void;
    fn corvid_list_append(list: *mut c_void, slot: i64);
    fn corvid_ordered_map_new_keyed(capacity: i64, owns_values: i64, key_kind: i64) -> *mut c_void;
    fn corvid_ordered_map_set(map: *mut c_void, key: *mut c_void, value: *mut c_void);
}

/// Decode `text` into the plan's root type. On success the value is
/// written to `payload` and the Ok tag is returned; on failure a
/// `JsonError` record is written there and the Err tag is returned.
/// Either way the caller owns what `payload` now holds.
///
/// # Safety
/// `text` must be a live Corvid string. `plan` must point to `plan_len`
/// bytes of a decode plan written by the compiler, which stay valid for
/// the program's lifetime, and `typeinfos` to the table that plan
/// indexes. `payload` must be a writable, aligned slot.
#[no_mangle]
pub unsafe extern "C" fn corvid_json_decode_typed(
    text: CorvidString,
    plan: *const u8,
    plan_len: i64,
    typeinfos: *const *const c_void,
    strict: i64,
    payload: *mut i64,
) -> i64 {
    // SAFETY: `plan` and `plan_len` are a decode plan as
    // `corvid_json_decode_typed` takes it, as this function requires.
    let plan = unsafe { cached_plan(plan, plan_len) };
    let types_by_id = plan.types_by_id();
    let unknown_fields = if strict != 0 { UnknownFields::Reject } else { UnknownFields::Ignore };
    let mut builder = NativeValues { plan: &plan, typeinfos, accepts_secrets: false, secret_form: None, table_row: false };
    // SAFETY: `text` is a live Corvid string, as this function requires.
    let text = unsafe { text.as_str() };
    match corvid_public_json::decode_text(text, &plan.root, &types_by_id, unknown_fields, &mut builder) {
        Ok(value) => {
            // SAFETY: `payload` is a writable, aligned slot, as this function
            // requires; the caller owns what is written.
            unsafe { payload.write(value.bits) };
            RESULT_TAG_OK
        }
        Err(error) => {
            let record = builder.json_error(&error);
            // SAFETY: as above.
            unsafe { payload.write(record.bits) };
            RESULT_TAG_ERR
        }
    }
}

/// A native value of the plan's root type built from `json`, for a
/// runtime export that answers with a compiler-known record (a
/// `RegexMatch`). The runtime builds the JSON itself, so a decode
/// failure is a compiler bug.
///
/// # Safety
/// `plan`, `plan_len` and `typeinfos` as for [`corvid_json_decode_typed`].
pub(crate) unsafe fn native_value_from_json(json: &J, plan: *const u8, plan_len: i64, typeinfos: *const *const c_void) -> i64 {
    // SAFETY: `plan` and `plan_len` are a decode plan as
    // `corvid_json_decode_typed` takes it, as this function requires.
    let plan = unsafe { cached_plan(plan, plan_len) };
    let types_by_id = plan.types_by_id();
    let mut builder = NativeValues { plan: &plan, typeinfos, accepts_secrets: false, secret_form: None, table_row: false };
    match corvid_public_json::decode(json, &plan.root, &types_by_id, UnknownFields::Reject, &mut builder) {
        Ok(value) => value.bits,
        Err(error) => panic!("internal compiler error: the runtime's own value does not decode as its declared type {}", error.message()),
    }
}

/// A native `Map<String, V>`, the plan's root type, holding `entries` in
/// the order given, each value decoded as `V`. Public JSON writes such a
/// map as an object, whose keys this build's JSON reader sorts; a map the
/// runtime makes in a known order is built here instead, so a built
/// program keeps the order the interpreter keeps.
///
/// # Safety
/// `plan`, `plan_len` and `typeinfos` as for [`corvid_json_decode_typed`].
pub(crate) unsafe fn native_string_map_in_order(entries: &[(String, J)], plan: *const u8, plan_len: i64, typeinfos: *const *const c_void) -> i64 {
    // SAFETY: `plan` and `plan_len` are a decode plan as
    // `corvid_json_decode_typed` takes it, as this function requires.
    let plan = unsafe { cached_plan(plan, plan_len) };
    let types_by_id = plan.types_by_id();
    let Type::Map(_, item) = &plan.root else {
        panic!("internal compiler error: an ordered map's plan is not a map")
    };
    let mut builder = NativeValues { plan: &plan, typeinfos, accepts_secrets: false, secret_form: None, table_row: false };
    let mut built = Vec::with_capacity(entries.len());
    for (key, json) in entries {
        let value = corvid_public_json::decode(json, item, &types_by_id, UnknownFields::Reject, &mut builder)
            .unwrap_or_else(|error| panic!("internal compiler error: the runtime's own map value does not decode: {}", error.message()));
        built.push((builder.string(key), value));
    }
    builder.map(&plan.root, built).bits
}

/// [`native_value_from_json`] for a value the runtime did not make itself,
/// such as a model's outputs, which can fail the type the program declared:
/// the decoder's message instead of a panic.
///
/// # Safety
/// `plan`, `plan_len` and `typeinfos` as for [`corvid_json_decode_typed`].
pub(crate) unsafe fn native_value_from_json_checked(
    json: &J,
    plan: *const u8,
    plan_len: i64,
    typeinfos: *const *const c_void,
) -> Result<i64, String> {
    // SAFETY: `plan` and `plan_len` are a decode plan as
    // `corvid_json_decode_typed` takes it, as this function requires.
    let plan = unsafe { cached_plan(plan, plan_len) };
    let types_by_id = plan.types_by_id();
    let mut builder = NativeValues { plan: &plan, typeinfos, accepts_secrets: false, secret_form: None, table_row: false };
    corvid_public_json::decode(json, &plan.root, &types_by_id, UnknownFields::Reject, &mut builder)
        .map(|value| value.bits)
        .map_err(|error| error.message().to_string())
}

/// A native value of the plan's root type as its public JSON, for a
/// runtime export that records the value rather than returning its text
/// (a compiled job runner's result).
///
/// # Safety
/// `value` must be a live value of the plan's root type; `plan`,
/// `plan_len` and `typeinfos` as for [`corvid_json_decode_typed`].
pub(crate) unsafe fn native_value_to_json(value: i64, plan: *const u8, plan_len: i64, typeinfos: *const *const c_void) -> Result<J, String> {
    // SAFETY: `plan` and `plan_len` are a decode plan as
    // `corvid_json_decode_typed` takes it, as this function requires.
    let plan = unsafe { cached_plan(plan, plan_len) };
    let types_by_id = plan.types_by_id();
    let mut reader = NativeValues { plan: &plan, typeinfos, accepts_secrets: false, secret_form: None, table_row: false };
    corvid_public_json::encode(&Slot::scalar(value), &plan.root, &types_by_id, &mut reader)
}

/// [`native_value_to_json`], with each `Secret` written as the redaction
/// marker, as the interpreter shows a value in an error: for a sentence a
/// person reads, which must never hold a secret's text.
///
/// # Safety
/// As for [`native_value_to_json`].
pub(crate) unsafe fn native_value_to_shown_json(value: i64, plan: *const u8, plan_len: i64, typeinfos: *const *const c_void) -> Result<J, String> {
    // SAFETY: `plan` and `plan_len` are a decode plan as
    // `corvid_json_decode_typed` takes it, as this function requires.
    let plan = unsafe { cached_plan(plan, plan_len) };
    let types_by_id = plan.types_by_id();
    let mut reader = Shown(NativeValues { plan: &plan, typeinfos, accepts_secrets: false, secret_form: None, table_row: false });
    corvid_public_json::encode(&Slot::scalar(value), &plan.root, &types_by_id, &mut reader)
}

/// `value`, a live native value of `ty`, a type reachable from the plan's
/// root, as its public JSON (`shown` false), or as a sentence a person
/// reads shows it, each `Secret` redacted (`shown` true).
///
/// # Safety
/// `value` must be a live value of `ty`; `plan`, `plan_len` and
/// `typeinfos` as for [`corvid_json_decode_typed`].
pub(crate) unsafe fn native_value_of_type_to_json(
    value: i64,
    ty: &Type,
    plan: *const u8,
    plan_len: i64,
    typeinfos: *const *const c_void,
    shown: bool,
) -> Result<J, String> {
    // SAFETY: `plan` and `plan_len` are a decode plan as
    // `corvid_json_decode_typed` takes it, as this function requires.
    let plan = unsafe { cached_plan(plan, plan_len) };
    let types_by_id = plan.types_by_id();
    let values = NativeValues { plan: &plan, typeinfos, accepts_secrets: false, secret_form: None, table_row: false };
    if shown {
        corvid_public_json::encode(&Slot::scalar(value), ty, &types_by_id, &mut Shown(values))
    } else {
        let mut values = values;
        corvid_public_json::encode(&Slot::scalar(value), ty, &types_by_id, &mut values)
    }
}

/// One field a calc rule holds inside a decoded native value: where it
/// sits, the field and its declaring type, the rule, and its value's bits
/// as the record holds them.
pub(crate) struct RuledField<'a> {
    pub path: &'a str,
    pub owner: &'a str,
    pub field: &'a corvid_ir::IrField,
    pub rule: &'a corvid_ast::CalcRule,
    pub bits: i64,
}

/// Call `visit` on each calc-refined field inside `value`, a live value of
/// the plan's root type placed under `root`, outermost first, by the walk
/// every engine shares (`corvid_public_json::for_each_calc_field`). `visit`
/// is handed the field and a way to show its value as a person reads it,
/// a `Secret` redacted; it answers whether to go on.
///
/// # Safety
/// `value` must be a live value of the plan's root type; `plan`,
/// `plan_len` and `typeinfos` as for [`corvid_json_decode_typed`].
pub(crate) unsafe fn each_calc_field(
    value: i64,
    plan: *const u8,
    plan_len: i64,
    typeinfos: *const *const c_void,
    root: &str,
    visit: &mut dyn FnMut(RuledField<'_>, &dyn Fn() -> String) -> Result<bool, String>,
) -> Result<(), String> {
    // SAFETY: `plan` and `plan_len` are a decode plan as
    // `corvid_json_decode_typed` takes it, as this function requires.
    let plan = unsafe { cached_plan(plan, plan_len) };
    let types_by_id = plan.types_by_id();
    let mut reader = NativeValues { plan: &plan, typeinfos, accepts_secrets: false, secret_form: None, table_row: false };
    corvid_public_json::for_each_calc_field(&Slot::scalar(value), &plan.root, &types_by_id, &mut reader, root, &mut |found| {
        let shown = || {
            let mut shown = Shown(NativeValues { plan: &plan, typeinfos, accepts_secrets: false, secret_form: None, table_row: false });
            corvid_public_json::encode(found.value, &found.field.ty, &types_by_id, &mut shown)
                .map(|json| json.to_string())
                .unwrap_or_else(|reason| format!("<a value that cannot be shown: {reason}>"))
        };
        visit(RuledField { path: found.path, owner: found.owner, field: found.field, rule: found.rule, bits: found.value.bits }, &shown)
    })
}

/// A value a failed decode passed over, read again as its field's type `ty`
/// through the plan it was read with, and shown as a refusal shows it, a
/// `Secret` redacted: what its calc rule is run on, and what a refusal of it
/// says was found. `Err` is the decoder's message, when the value does not
/// read again.
///
/// # Safety
/// `plan`, `plan_len` and `typeinfos` as for [`corvid_json_decode_typed`];
/// `ty` is reachable from the plan's root type.
pub(crate) unsafe fn passed_over_value(json: &J, ty: &Type, plan: *const u8, plan_len: i64, typeinfos: *const *const c_void) -> Result<(i64, String), String> {
    // SAFETY: `plan` and `plan_len` are a decode plan as
    // `corvid_json_decode_typed` takes it, as this function requires.
    let plan = unsafe { cached_plan(plan, plan_len) };
    let types_by_id = plan.types_by_id();
    let mut builder = NativeValues { plan: &plan, typeinfos, accepts_secrets: false, secret_form: None, table_row: false };
    let value = corvid_public_json::leaving_calc_rules_to_the_caller(|| corvid_public_json::decode(json, ty, &types_by_id, UnknownFields::Ignore, &mut builder))
        .map_err(|error| error.message().to_string())?;
    let mut shown = Shown(NativeValues { plan: &plan, typeinfos, accepts_secrets: false, secret_form: None, table_row: false });
    let found = corvid_public_json::encode(&value, ty, &types_by_id, &mut shown)
        .map(|json| json.to_string())
        .unwrap_or_else(|reason| format!("<a value that cannot be shown: {reason}>"));
    Ok((value.bits, found))
}

/// A reader for a sentence a person reads: every value as [`NativeValues`]
/// reads it, except a `Secret`, which is the redaction marker and is never
/// opened, so no path from a secret's text reaches what it writes.
struct Shown<'a>(NativeValues<'a>);

impl corvid_public_json::ValueReader for Shown<'_> {
    type Value = Slot;

    fn int(&mut self, value: &Slot) -> Result<i64, String> {
        corvid_public_json::ValueReader::int(&mut self.0, value)
    }
    fn float(&mut self, value: &Slot) -> Result<f64, String> {
        corvid_public_json::ValueReader::float(&mut self.0, value)
    }
    fn bool(&mut self, value: &Slot) -> Result<bool, String> {
        corvid_public_json::ValueReader::bool(&mut self.0, value)
    }
    fn string(&mut self, value: &Slot) -> Result<String, String> {
        corvid_public_json::ValueReader::string(&mut self.0, value)
    }
    fn option(&mut self, option: &Type, value: &Slot) -> Result<Option<Slot>, String> {
        corvid_public_json::ValueReader::option(&mut self.0, option, value)
    }
    fn list(&mut self, list: &Type, value: &Slot) -> Result<Vec<Slot>, String> {
        corvid_public_json::ValueReader::list(&mut self.0, list, value)
    }
    fn map(&mut self, map: &Type, value: &Slot) -> Result<Vec<(Slot, Slot)>, String> {
        corvid_public_json::ValueReader::map(&mut self.0, map, value)
    }
    fn result(&mut self, result: &Type, value: &Slot) -> Result<(bool, Slot), String> {
        corvid_public_json::ValueReader::result(&mut self.0, result, value)
    }
    fn record(&mut self, record: &corvid_ir::IrType, value: &Slot) -> Result<Vec<Slot>, String> {
        corvid_public_json::ValueReader::record(&mut self.0, record, value)
    }
    fn variant(&mut self, sum: &corvid_ir::IrType, value: &Slot) -> Result<(usize, Vec<Slot>), String> {
        corvid_public_json::ValueReader::variant(&mut self.0, sum, value)
    }
    fn grounded(&mut self, grounded: &Type, value: &Slot) -> Result<(Slot, Vec<J>), String> {
        corvid_public_json::ValueReader::grounded(&mut self.0, grounded, value)
    }
    fn confidence(&mut self, value: &Slot) -> f64 {
        corvid_public_json::ValueReader::confidence(&mut self.0, value)
    }
    fn json(&mut self, value: &Slot) -> Result<J, String> {
        corvid_public_json::ValueReader::json(&mut self.0, value)
    }
    fn text_scalar(&mut self, ty: &Type, value: &Slot) -> Result<corvid_public_json::text_scalar::TextScalar, String> {
        corvid_public_json::ValueReader::text_scalar(&mut self.0, ty, value)
    }
    fn secret(&mut self, _value: &Slot) -> Result<J, String> {
        Ok(J::String(crate::REDACTED_SECRET.to_string()))
    }
    fn tensor(&mut self, value: &Slot) -> Result<corvid_models::TensorValue, String> {
        corvid_public_json::ValueReader::tensor(&mut self.0, value)
    }
    fn db_handle(&mut self, value: &Slot) -> Result<J, String> {
        corvid_public_json::ValueReader::db_handle(&mut self.0, value)
    }
    fn json_builder(&mut self, value: &Slot) -> Result<J, String> {
        corvid_public_json::ValueReader::json_builder(&mut self.0, value)
    }
}

/// [`native_value_from_json_checked`] keeping the decoder's whole error,
/// with the place in `json` it refused: a built server's route runner words
/// a refused request field from it as `corvid serve` does.
///
/// # Safety
/// `plan`, `plan_len` and `typeinfos` as for [`corvid_json_decode_typed`].
pub(crate) unsafe fn native_value_from_json_located(
    json: &J,
    plan: *const u8,
    plan_len: i64,
    typeinfos: *const *const c_void,
) -> Result<i64, JsonDecodeError> {
    // SAFETY: `plan` and `plan_len` are a decode plan as
    // `corvid_json_decode_typed` takes it, as this function requires.
    let plan = unsafe { cached_plan(plan, plan_len) };
    let types_by_id = plan.types_by_id();
    let mut builder = NativeValues { plan: &plan, typeinfos, accepts_secrets: false, secret_form: None, table_row: false };
    corvid_public_json::decode(json, &plan.root, &types_by_id, UnknownFields::Reject, &mut builder).map(|value| value.bits)
}

/// [`native_value_from_json_located`], reading on past a refused field so
/// the error names every refused field (its `also`), up to
/// `corvid_public_json::MOST_REFUSED`, as `corvid serve` reads a request's
/// JSON. Every value built for a refused record is released.
///
/// # Safety
/// `plan`, `plan_len` and `typeinfos` as for [`corvid_json_decode_typed`].
pub(crate) unsafe fn native_value_from_json_every_refusal(
    json: &J,
    plan: *const u8,
    plan_len: i64,
    typeinfos: *const *const c_void,
) -> Result<i64, JsonDecodeError> {
    // SAFETY: the plan and its typeinfos are as this function requires.
    unsafe { native_value_from_json_every_refusal_reading(json, plan, plan_len, typeinfos, UnknownFields::Reject) }
}

/// [`native_value_from_json_every_refusal`], with what a field the type
/// does not declare does: refused, as a route's body is, or skipped, as a
/// verified webhook's body is, whose provider adds fields without notice.
///
/// # Safety
/// As for [`native_value_from_json_every_refusal`].
pub(crate) unsafe fn native_value_from_json_every_refusal_reading(
    json: &J,
    plan: *const u8,
    plan_len: i64,
    typeinfos: *const *const c_void,
    unknown: UnknownFields,
) -> Result<i64, JsonDecodeError> {
    // SAFETY: `plan` and `plan_len` are a decode plan as
    // `corvid_json_decode_typed` takes it, as this function requires.
    let plan = unsafe { cached_plan(plan, plan_len) };
    let types_by_id = plan.types_by_id();
    let mut builder = NativeValues { plan: &plan, typeinfos, accepts_secrets: false, secret_form: None, table_row: false };
    corvid_public_json::decode_every_refusal(json, &plan.root, &types_by_id, unknown, &mut builder).map(|value| value.bits)
}

/// [`native_value_from_json_every_refusal`] of one of an action's several
/// parameters, `given` being what the input's object holds under its
/// name: a parameter left out is read by the reader `corvid serve` reads
/// it with, so it is none for an `Option` and refused as required
/// otherwise, never read as `null`.
///
/// # Safety
/// As for [`native_value_from_json_every_refusal`].
pub(crate) unsafe fn native_parameter_from_json_every_refusal(
    given: Option<&J>,
    rule: Option<&corvid_ast::Refinement>,
    plan: *const u8,
    plan_len: i64,
    typeinfos: *const *const c_void,
) -> Result<i64, JsonDecodeError> {
    // SAFETY: `plan` and `plan_len` are a decode plan as
    // `corvid_json_decode_typed` takes it, as this function requires.
    let plan = unsafe { cached_plan(plan, plan_len) };
    let types_by_id = plan.types_by_id();
    let mut builder = NativeValues { plan: &plan, typeinfos, accepts_secrets: false, secret_form: None, table_row: false };
    corvid_public_json::decode_parameter_every_refusal(given, &plan.root, rule, &types_by_id, UnknownFields::Reject, &mut builder).map(|value| value.bits)
}

/// The refusal of `raw`, a parameter's value already read from text as the
/// plan's type, by `rule`, the rule written on the parameter: the one
/// check `corvid serve` holds such a value to.
///
/// # Safety
/// `plan` and `plan_len` as for [`corvid_json_decode_typed`].
pub(crate) unsafe fn parameter_rule_violation(rule: Option<&corvid_ast::Refinement>, plan: *const u8, plan_len: i64, raw: &J) -> Option<JsonDecodeError> {
    // SAFETY: `plan` and `plan_len` are a decode plan as
    // `corvid_json_decode_typed` takes it, as this function requires.
    let plan = unsafe { cached_plan(plan, plan_len) };
    corvid_public_json::parameter_refinement_violation(&plan.root, rule, raw)
}

/// The declared fields of the record the plan reads, with their rules, and
/// the display name of the plan's type: what a refused request text names
/// as the rule it broke, as `corvid serve` names it.
///
/// # Safety
/// `plan` and `plan_len` as for [`corvid_json_decode_typed`].
pub(crate) unsafe fn plan_declared(plan: *const u8, plan_len: i64) -> (Vec<corvid_ir::IrField>, String) {
    // SAFETY: `plan` and `plan_len` are a decode plan as
    // `corvid_json_decode_typed` takes it, as this function requires.
    let plan = unsafe { cached_plan(plan, plan_len) };
    let id = match &plan.root {
        corvid_types::Type::Struct(id) => Some(*id),
        corvid_types::Type::ImportedStruct(record) => Some(record.def_id),
        _ => None,
    };
    let fields = id.and_then(|id| plan.types.iter().find(|ty| ty.id == id)).map(|ty| ty.fields.clone()).unwrap_or_default();
    (fields, plan.root.display_name())
}

/// The name the program gives the record the plan reads (`Order`): what a
/// calc rule's refusal names its field by (`Order.sku`), as `corvid serve`
/// names it. `None` when the plan does not read a record.
///
/// # Safety
/// `plan` and `plan_len` as for [`corvid_json_decode_typed`].
pub(crate) unsafe fn plan_record_name(plan: *const u8, plan_len: i64) -> Option<String> {
    // SAFETY: `plan` and `plan_len` are a decode plan as
    // `corvid_json_decode_typed` takes it, as this function requires.
    let plan = unsafe { cached_plan(plan, plan_len) };
    let id = match &plan.root {
        corvid_types::Type::Struct(id) => *id,
        corvid_types::Type::ImportedStruct(record) => record.def_id,
        _ => return None,
    };
    plan.types.iter().find(|ty| ty.id == id).map(|ty| ty.name.clone())
}

/// Whether the plan reads an upload's record (`Upload<Format>`).
///
/// # Safety
/// `plan` and `plan_len` as for [`corvid_json_decode_typed`].
pub(crate) unsafe fn plan_reads_an_upload(plan: *const u8, plan_len: i64) -> bool {
    // SAFETY: `plan` and `plan_len` are a decode plan as
    // `corvid_json_decode_typed` takes it, as this function requires.
    let plan = unsafe { cached_plan(plan, plan_len) };
    matches!(plan.root, corvid_types::Type::Struct(id) if id == corvid_types::UPLOAD_TYPE_ID)
}

/// A model's reply to a native prompt, read as the plan's root type with
/// the public mapping, as the interpreter's prompt reads it
/// (`corvid_public_json::model_reply`, then the decoder ignoring
/// undeclared keys). The error is the decoder's message, the feedback a
/// `with repair N` retry carries; values a failed decode had built are
/// released.
///
/// # Safety
/// `plan`, `plan_len` and `typeinfos` as for [`corvid_json_decode_typed`].
pub(crate) unsafe fn native_answer_from_model_reply(
    reply: J,
    plan: *const u8,
    plan_len: i64,
    typeinfos: *const *const c_void,
) -> Result<NativeAnswer, String> {
    // SAFETY: `plan` and `plan_len` are a decode plan as
    // `corvid_json_decode_typed` takes it, as this function requires.
    let plan = unsafe { cached_plan(plan, plan_len) };
    let types_by_id = plan.types_by_id();
    let json = corvid_public_json::model_reply(reply, &plan.root);
    let mut builder = NativeValues { plan: &plan, typeinfos, accepts_secrets: false, secret_form: None, table_row: false };
    corvid_public_json::decode(&json, &plan.root, &types_by_id, UnknownFields::Ignore, &mut builder)
        .map(|value| NativeAnswer { bits: value.bits, owned: value.owned })
        .map_err(|error| error.message())
}

/// A prompt's decoded answer, which the caller owns until it hands it to
/// the program or discards it.
pub(crate) struct NativeAnswer {
    pub bits: i64,
    owned: bool,
}

impl NativeAnswer {
    /// Release an answer that will not reach the program: one a judge's
    /// guard refused.
    pub(crate) fn discard(self) {
        if self.owned && self.bits != 0 {
            // SAFETY: an owned answer that is not 0 holds one reference to a live
            // heap value, given up here with the answer.
            unsafe { corvid_release(self.bits as *const u8) };
        }
    }
}

/// A decoded answer as a judge is shown it, the interpreter's form: a
/// text answer as its text, any other as its public JSON.
///
/// # Safety
/// `answer` must be a live value of the plan's root type; the rest as for
/// [`corvid_json_decode_typed`].
pub(crate) unsafe fn judged_text(
    answer: &NativeAnswer,
    plan: *const u8,
    plan_len: i64,
    typeinfos: *const *const c_void,
) -> Result<String, String> {
    // SAFETY: as this function requires, which `answer_json` requires too.
    Ok(match unsafe { answer_json(answer, plan, plan_len, typeinfos) }? {
        J::String(text) => text,
        other => other.to_string(),
    })
}

/// A decoded answer as its public JSON, read back from the value.
///
/// # Safety
/// As for [`judged_text`].
pub(crate) unsafe fn answer_json(
    answer: &NativeAnswer,
    plan: *const u8,
    plan_len: i64,
    typeinfos: *const *const c_void,
) -> Result<J, String> {
    // SAFETY: `plan` and `plan_len` are a decode plan as
    // `corvid_json_decode_typed` takes it, as this function requires.
    let plan = unsafe { cached_plan(plan, plan_len) };
    let types_by_id = plan.types_by_id();
    let mut reader = NativeValues { plan: &plan, typeinfos, accepts_secrets: false, secret_form: None, table_row: false };
    corvid_public_json::encode(&Slot::scalar(answer.bits), &plan.root, &types_by_id, &mut reader)
}

/// A runtime-owned call from native code: a
/// connector operation or a tool the runtime implements. Run
/// `Runtime::call_tool(name, args)`, the path the interpreter takes, and
/// decode its answer into the plan's root type, writing it to `payload`.
/// The arguments are public JSON texts the compiled code encoded. A
/// connector answer that does not decode becomes the operation's
/// `on failure` variant, as in the interpreter. Any other failure stops
/// the program with the runtime's message, as the interpreter does,
/// unless it is an outage the program can catch: then it is held (see
/// `outage.rs`) and the payload is zero bits.
///
/// # Safety
/// `name` and the `arg_count` strings at `args` must be live Corvid
/// strings; `plan`, `plan_len` and `typeinfos` as for
/// [`corvid_json_decode_typed`]; `payload` a writable, aligned slot;
/// `revealed` null, or `arg_count` live Corvid strings holding the
/// revealed arguments of a tool that takes a secret. `reversible` is 1 when
/// every effect of the tool can be undone, which a parallel arm's gate
/// needs. `place` and `place_len` are the
/// lines that show where the call is written (`corvid_ast::place_lines`),
/// static text in the binary, or null when the compiler had none: a
/// failure nothing catches is shown in them, as the interpreter shows it.
#[no_mangle]
pub unsafe extern "C" fn corvid_runtime_call(
    name: CorvidString,
    args: *const CorvidString,
    arg_count: i64,
    plan: *const u8,
    plan_len: i64,
    typeinfos: *const *const c_void,
    payload: *mut i64,
    revealed: *const CorvidString,
    reversible: i64,
    place: *const u8,
    place_len: i64,
) -> i64 {
    // A failure already held in this statement (an argument outside its
    // refinement, in a library) means the tool never runs.
    if super::outage::library_stop_held() {
        // SAFETY: `payload` is a writable, aligned slot, as this function
        // requires.
        unsafe { payload.write(0) };
        return RESULT_TAG_OK;
    }
    // SAFETY: `name` is a live Corvid string, as this function requires.
    let name = unsafe { name.as_str() }.to_string();
    // A parallel arm whose group was cancelled stops before this call's
    // effect, as on the interpreter, and unwinds to its top.
    if !crate::ffi_bridge::before_tool_call(&name, reversible != 0) {
        // SAFETY: `payload` is a writable, aligned slot, as this function
        // requires.
        unsafe { payload.write(0) };
        return RESULT_TAG_OK;
    }
    let parse = |texts: *const CorvidString| -> Vec<J> {
        (0..arg_count.max(0) as usize)
            .map(|index| {
                // SAFETY: `texts` is `args` or `revealed`, each `arg_count` live Corvid
                // strings when not null, and `index` is below `arg_count`.
                let text = unsafe { (*texts.add(index)).as_str() };
                serde_json::from_str::<J>(text).unwrap_or_else(|err| {
                    panic!("internal compiler error: native code encoded an argument of `{name}` that is not JSON: {err}")
                })
            })
            .collect()
    };
    let values = parse(args);
    let state = crate::ffi_bridge::bridge();
    let runtime = state.corvid_runtime();
    // std:json's reads are pure: answered here by the functions the
    // interpreter's own tools call, with nothing recorded, as the
    // interpreter records nothing for them (`crate::json::dispatch_read`).
    if let Some(answer) = crate::json::dispatch_read(&name, &values) {
        let answer = answer.unwrap_or_else(|fault| panic!("internal compiler error: native code called `{name}` wrongly: {fault}"));
        // SAFETY: `place` and `place_len` are static text in the binary, or
        // null, as this function requires.
        let place = unsafe { crate::ffi_bridge::outage::static_place(place, place_len) };
        // SAFETY: the plan, its typeinfos and `payload` are as this function
        // requires, which is what `write_answer` requires.
        return unsafe { write_answer(&runtime, &name, answer, plan, plan_len, typeinfos, payload, place) };
    }
    // A tool that takes a secret gets the revealed form; every record of
    // the call holds `values`, as on the interpreter.
    let revealed_texts = revealed;
    let revealed = (!revealed.is_null()).then(|| crate::RevealedToolArguments::new(&values, parse(revealed)));
    // Compiled code built the revealed texts for this call alone and
    // releases them after it: wipe them now that they are parsed, so the
    // secret does not linger in the freed strings.
    if !revealed_texts.is_null() {
        for index in 0..arg_count.max(0) as usize {
            // SAFETY: `revealed` is not null here, so it holds `arg_count` live
            // Corvid strings, and `index` is below `arg_count`.
            unsafe { (*revealed_texts.add(index)).wipe_if_sole_owner() };
        }
    }
    let call_name = name.clone();
    let call_runtime = runtime.clone();
    // Within the deadline of any `try ... timeout` around the call.
    let answer = crate::ffi_bridge::outage::within_deadline(&state.tokio_handle(), async move {
        match revealed {
            Some(revealed) => call_runtime.call_tool_revealing_secrets(&call_name, values, revealed).await,
            None => call_runtime.call_tool(&call_name, values).await,
        }
    });
    let answer = match answer {
        Ok(answer) => answer,
        Err(err) => {
            // A call that asks for its own approval (an untrusted MCP
            // server's) and was queued holds the request and answers its
            // caller `202`, as an `approve` statement's does.
            let err = crate::ffi_bridge::approval_exports::answered_in_a_request(err);
            runtime.record_connector_call(&name, false);
            crate::ffi_bridge::stop_if_replay_failed(&format!("corvid: `{name}`"), &err);
            // SAFETY: `place` and `place_len` are static text in the binary, or
            // null, as this function requires.
            let place = unsafe { crate::ffi_bridge::outage::static_place(place, place_len) };
            crate::ffi_bridge::outage::fail_error_at(format!("corvid: `{name}`: {err}"), &err, &name, place);
            // SAFETY: `payload` is a writable, aligned slot, as this function
            // requires.
            unsafe { payload.write(0) };
            return RESULT_TAG_OK;
        }
    };
    // SAFETY: `place` and `place_len` are static text in the binary, or
    // null, as this function requires.
    let place = unsafe { crate::ffi_bridge::outage::static_place(place, place_len) };
    // SAFETY: as above.
    unsafe { write_answer(&runtime, &name, answer, plan, plan_len, typeinfos, payload, place) }
}

/// Writes `Ok(object)` of the plan's root type, a `Result` whose `Ok`
/// holds a reference the runtime built (`db_open`'s handle), to `payload`.
/// The `Result` takes over the object's one reference.
///
/// # Safety
/// As for [`corvid_runtime_call`]'s `plan`, `plan_len`, `typeinfos` and
/// `payload`; `object` must be a live native object of the root's `Ok`
/// type, with one reference.
pub(super) unsafe fn write_ok_object(
    plan: *const u8,
    plan_len: i64,
    typeinfos: *const *const c_void,
    object: *mut c_void,
    payload: *mut i64,
) -> i64 {
    // SAFETY: `plan` and `plan_len` are a decode plan as
    // `corvid_json_decode_typed` takes it, as this function requires.
    let plan = unsafe { cached_plan(plan, plan_len) };
    let mut builder = NativeValues { plan: &plan, typeinfos, accepts_secrets: false, secret_form: None, table_row: false };
    let written = builder.result(&plan.root, RESULT_TAG_OK, Slot::reference(object));
    // SAFETY: `payload` is a writable, aligned slot, as this function
    // requires.
    unsafe { payload.write(written.bits) };
    RESULT_TAG_OK
}

/// Decodes a runtime-owned call's answer into the declared return type,
/// the plan's root, and writes the native value to `payload`: the end of
/// [`corvid_runtime_call`], shared with `std:db`'s native calls. An answer
/// that does not fit is a connector's failure value where it declares one,
/// and otherwise an unusable reply, worded as the interpreter words it and
/// shown at `place`, where the call is written, as a failed call is.
///
/// # Safety
/// As for [`corvid_runtime_call`]'s `plan`, `plan_len`, `typeinfos` and
/// `payload`.
pub(super) unsafe fn write_answer(
    runtime: &crate::Runtime,
    name: &str,
    answer: J,
    plan: *const u8,
    plan_len: i64,
    typeinfos: *const *const c_void,
    payload: *mut i64,
    place: Option<&str>,
) -> i64 {
    let name = name.to_string();
    // SAFETY: `plan` and `plan_len` are a decode plan as
    // `corvid_json_decode_typed` takes it, as this function requires.
    let plan = unsafe { cached_plan(plan, plan_len) };
    let types_by_id = plan.types_by_id();
    let accepts_secrets = crate::runtime::is_stdlib_secret_value_tool(&name);
    let mut builder = NativeValues { plan: &plan, typeinfos, accepts_secrets, secret_form: None, table_row: false };
    let decoded = match corvid_public_json::decode(&answer, &plan.root, &types_by_id, UnknownFields::Ignore, &mut builder) {
        Ok(value) => value,
        Err(error) => match runtime.connector_failure_variant(&name) {
            Some((variant, takes_reason)) => {
                let reason = corvid_public_json::response_mismatch(&plan.root, &types_by_id, &error);
                let failure = crate::connectors::failure_result(&variant, takes_reason, &reason);
                corvid_public_json::decode(&failure, &plan.root, &types_by_id, UnknownFields::Ignore, &mut builder)
                    .unwrap_or_else(|e| panic!("internal error: `{name}`'s failure value does not decode: {}", e.message()))
            }
            None => {
                // An answer that does not fit its type is an unusable
                // reply, an outage on both tiers.
                runtime.record_connector_call(&name, false);
                // Worded as the interpreter words it: a connector names the
                // type its response does not match.
                let (kind, problem) = if runtime.is_connector_call(&name) {
                    ("connector", corvid_public_json::response_mismatch(&plan.root, &types_by_id, &error))
                } else {
                    ("tool", error.message())
                };
                let unusable = format!("unusable reply: {}", corvid_public_json::unusable_answer(kind, &name, &problem));
                crate::ffi_bridge::outage::fail_shown(
                    crate::ffi_bridge::outage::shown_at(format!("corvid: {unusable}"), &name, place),
                    Some(crate::ffi_bridge::outage::Caught::new(corvid_ast::FailureKind::Unusable, name.as_str(), &unusable)),
                );
                // SAFETY: `payload` is a writable, aligned slot, as this function
                // requires.
                unsafe { payload.write(0) };
                return RESULT_TAG_OK;
            }
        },
    };
    runtime.record_connector_call(&name, true);
    if accepts_secrets {
        // A secret tool's answer held the text the decoded `Secret` now
        // holds; wipe this copy.
        let mut answer = answer;
        crate::wipe_json(&mut answer);
    }
    // SAFETY: `payload` is a writable, aligned slot, as this function
    // requires; the caller owns what is written.
    unsafe { payload.write(decoded.bits) };
    RESULT_TAG_OK
}

/// The field names of the record a plan decodes, in declaration order, or
/// `None` when its root is not a record. A model's `Outputs` record has a
/// field per output in the file's order, named as the program names them.
///
/// # Safety
/// As for [`corvid_json_decode_typed`]'s `plan` and `plan_len`.
pub(crate) unsafe fn record_field_names(plan: *const u8, plan_len: i64) -> Option<Vec<String>> {
    // SAFETY: `plan` and `plan_len` are a decode plan as
    // `corvid_json_decode_typed` takes it, as this function requires.
    let plan = unsafe { cached_plan(plan, plan_len) };
    let corvid_types::Type::Struct(id) = &plan.root else { return None };
    let types = plan.types_by_id();
    types.get(id).map(|record| record.fields.iter().map(|field| field.name.clone()).collect())
}

/// `answer`, public JSON the runtime made, decoded by `plan` into a native
/// value: its bits, holding one reference, the caller's. For an answer
/// that is not a tool's: no `Secret` is built, and a field the plan's
/// type does not declare is refused, so a mismatch is loud.
///
/// # Safety
/// `plan`, `plan_len` and `typeinfos` as for [`corvid_json_decode_typed`].
pub(super) unsafe fn decode_answer(answer: &J, plan: *const u8, plan_len: i64, typeinfos: *const *const c_void) -> Result<i64, JsonDecodeError> {
    // SAFETY: `plan` and `plan_len` are a decode plan as
    // `corvid_json_decode_typed` takes it, as this function requires.
    let plan = unsafe { cached_plan(plan, plan_len) };
    let types_by_id = plan.types_by_id();
    // A `Secret` in a table's answer is a sealed column the runtime has
    // just opened for its row, so it is built as a `Secret`; an embedding
    // is a column the runtime has read back for its model.
    let mut builder = NativeValues { plan: &plan, typeinfos, accepts_secrets: true, secret_form: None, table_row: true };
    corvid_public_json::decode(answer, &plan.root, &types_by_id, UnknownFields::Reject, &mut builder).map(|value| value.bits)
}

/// [`decode_answer`] of a query's answer, whose outermost map, a grouped
/// stage's, comes as `[key, value]` pairs in the database's order
/// ([`corvid_public_json::decode_entries_in_order`]).
///
/// # Safety
/// As for [`decode_answer`].
pub(super) unsafe fn decode_query_answer(answer: &J, plan: *const u8, plan_len: i64, typeinfos: *const *const c_void) -> Result<i64, JsonDecodeError> {
    // SAFETY: `plan` and `plan_len` are a decode plan as
    // `corvid_json_decode_typed` takes it, as this function requires.
    let plan = unsafe { cached_plan(plan, plan_len) };
    let types_by_id = plan.types_by_id();
    // As in [`decode_answer`]: a `Secret` is a sealed column just opened.
    let mut builder = NativeValues { plan: &plan, typeinfos, accepts_secrets: true, secret_form: None, table_row: true };
    corvid_public_json::decode_entries_in_order(answer, &plan.root, &types_by_id, UnknownFields::Reject, &mut builder).map(|value| value.bits)
}

/// Plans live in the program's read-only data, so their address
/// identifies them; each is parsed once.
///
/// # Safety
/// `plan` must point to `plan_len` bytes of a decode plan written by the
/// compiler, which stay valid, and unchanged, for the program's lifetime.
pub(super) unsafe fn cached_plan(plan: *const u8, plan_len: i64) -> Arc<DecodePlan> {
    static PLANS: OnceLock<Mutex<HashMap<usize, Arc<DecodePlan>>>> = OnceLock::new();
    let plans = PLANS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut plans = plans.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    plans
        .entry(plan as usize)
        .or_insert_with(|| {
            // SAFETY: `plan` points to `plan_len` bytes that stay valid for the
            // program's lifetime, as this function requires.
            let bytes = unsafe { std::slice::from_raw_parts(plan, plan_len as usize) };
            let text = std::str::from_utf8(bytes).expect("the compiler writes decode plans as UTF-8");
            Arc::new(DecodePlan::from_text(text).unwrap_or_else(|reason| {
                panic!("internal compiler error: a native decode plan does not read back: {reason}")
            }))
        })
        .clone()
}

/// One native value: its slot bits, and whether it is a reference the
/// builder owns (and must release if the decode fails).
#[derive(Clone, Copy)]
struct Slot {
    bits: i64,
    owned: bool,
}

impl Slot {
    fn scalar(bits: i64) -> Self {
        Self { bits, owned: false }
    }
    fn reference(pointer: *const c_void) -> Self {
        Self { bits: pointer as i64, owned: true }
    }
}

struct NativeValues<'a> {
    plan: &'a DecodePlan,
    /// The table of typeinfo pointers `plan` indexes, with an entry for
    /// every index its shapes name; whoever builds a `NativeValues` gives
    /// the table the compiler wrote beside the plan.
    ///
    /// When it reads (`ValueReader`), every slot it is handed is a live
    /// native value of the type being read: the root is, as each entry
    /// point's `# Safety` requires, and every slot below it is read out of
    /// a live value by its type's layout (`crate::native_layout`).
    typeinfos: *const *const c_void,
    /// Whether a `Secret` position may be built: only for the answer of a
    /// tool the runtime implements whose result it holds as a secret.
    accepts_secrets: bool,
    /// How a `Secret` position is written, when this reads a tool
    /// argument; `None` refuses it, as `to_json` must.
    secret_form: Option<SecretForm>,
    /// Whether this writes or reads a table row the runtime stores or
    /// has read: only then does an `Embedding` cross, as its vector, which
    /// the runtime holds to the column's model (`tables::row_bridge`).
    table_row: bool,
}

/// The forms of a value that holds a secret: what every record of a tool
/// call holds, what the tool's implementation receives, and what a table
/// write hands the runtime to seal.
#[derive(Clone, Copy, PartialEq, Eq)]
enum SecretForm {
    Recorded,
    Revealed,
    /// The secret's text, for the runtime to seal before anything stores
    /// or records it; a key with no text is written as
    /// [`crate::tables::DECODED_KEY_MARKER`], which sealing refuses with
    /// the interpreter's words.
    Stored,
}

impl NativeValues<'_> {
    fn typeinfo(&self, shape: &Shape) -> Option<*const c_void> {
        let index = *self.plan.shapes.get(shape)?;
        // SAFETY: `typeinfos` has an entry for every index the plan's shapes
        // name (the field's promise), and `index` is one of them.
        Some(unsafe { *self.typeinfos.add(index as usize) })
    }

    fn required_typeinfo(&self, shape: &Shape) -> *const c_void {
        self.typeinfo(shape).unwrap_or_else(|| {
            panic!("internal compiler error: the native decode plan has no typeinfo for {shape:?}")
        })
    }

    /// Allocate a payload of `bytes` and write `slots` from `first_offset`.
    fn allocate(&self, shape: &Shape, bytes: i64, first_offset: i32, slots: &[i64]) -> Slot {
        // SAFETY: the typeinfo is the compiler's for this shape, whose payload
        // is `bytes` long; the allocator ends the program rather than return
        // null.
        let payload = unsafe { corvid_alloc_typed(bytes, self.required_typeinfo(shape)) };
        for (index, bits) in slots.iter().enumerate() {
            let offset = first_offset as usize + index * SLOT_BYTES as usize;
            // SAFETY: each slot's offset lies inside the `bytes` just allocated, at
            // an eight-byte boundary as every payload slot is.
            unsafe { payload.add(offset).cast::<i64>().write(*bits) };
        }
        Slot::reference(payload.cast())
    }

    fn native_string(&self, text: &str) -> Slot {
        // SAFETY: `text` is a live `str`, whose bytes the call copies.
        Slot::reference(unsafe { corvid_string_from_bytes(text.as_ptr(), text.len() as i64) }.cast())
    }

    /// The `JsonError` record for a failed decode, fields in the order
    /// the checker declares them.
    fn json_error(&mut self, error: &JsonDecodeError) -> Slot {
        let message = error.message();
        let fields: Vec<i64> = corvid_types::json_error_fields()
            .iter()
            .map(|(name, _)| {
                let text = match *name {
                    "path" => error.path.as_str(),
                    "expected" => error.expected.as_str(),
                    "found" => error.found.as_str(),
                    "message" => message.as_str(),
                    other => unreachable!("JsonError field `{other}` has no runtime value"),
                };
                self.native_string(text).bits
            })
            .collect();
        let shape = Shape::Record(corvid_types::JSON_ERROR_TYPE_ID);
        self.allocate(&shape, record_payload_bytes(fields.len()), 0, &fields)
    }
}

impl ValueBuilder for NativeValues<'_> {
    type Value = Slot;

    fn int(&mut self, value: i64) -> Slot {
        Slot::scalar(value)
    }
    fn float(&mut self, value: f64) -> Slot {
        Slot::scalar(value.to_bits() as i64)
    }
    fn string(&mut self, value: &str) -> Slot {
        self.native_string(value)
    }
    fn secret(&mut self, text: &str) -> Option<Slot> {
        self.accepts_secrets.then(|| {
            Slot::reference(super::secret_object::new_secret_object(corvid_crypto::Secret::new(text)))
        })
    }
    fn bool(&mut self, value: bool) -> Slot {
        Slot::scalar(i64::from(value))
    }
    /// A native tensor object holding the decoded tensor.
    fn tensor(&mut self, tensor: corvid_models::TensorValue) -> Option<Slot> {
        Some(Slot::reference(super::tensor_object::new_tensor_object(std::sync::Arc::new(tensor))))
    }
    /// An embedding is held as a tensor object, built only for a table row.
    fn embedding(&mut self, vector: corvid_models::TensorValue) -> Option<Slot> {
        self.table_row.then(|| Slot::reference(super::tensor_object::new_tensor_object(std::sync::Arc::new(vector))))
    }
    fn nothing(&mut self) -> Slot {
        Slot::scalar(0)
    }
    /// `None` is the null pointer in both native option forms.
    fn none(&mut self, _option: &Type) -> Slot {
        Slot::scalar(0)
    }
    /// The plan gives an option a typeinfo exactly when the native
    /// backend boxes it; otherwise the payload itself is the option.
    fn some(&mut self, option: &Type, value: Slot) -> Slot {
        let shape = Shape::Type(option.clone());
        if self.typeinfo(&shape).is_some() {
            self.allocate(&shape, OPTION_PAYLOAD_BYTES, OPTION_PAYLOAD_OFFSET, &[value.bits])
        } else {
            value
        }
    }
    fn list(&mut self, list: &Type, items: Vec<Slot>) -> Slot {
        let info = self.required_typeinfo(&Shape::Type(list.clone()));
        // SAFETY: `info` is the compiler's typeinfo for this list type.
        let native = unsafe { corvid_list_new(items.len() as i64, info) };
        for item in items {
            // SAFETY: `native` is the live list just made, with room for every
            // item, and each item is of its item type; the list takes the item's
            // reference.
            unsafe { corvid_list_append(native, item.bits) };
        }
        Slot::reference(native)
    }
    fn map(&mut self, map: &Type, entries: Vec<(Slot, Slot)>) -> Slot {
        let owns_values = self.plan.owning_maps.contains(map);
        let Type::Map(key, _) = map else { panic!("internal compiler error: a map built as {map:?}") };
        let key_kind = corvid_abi::equality::EqualityLayout::of_map_key(key)
            .unwrap_or_else(|| panic!("internal compiler error: a native map has no key kind for {key:?}"));
        // SAFETY: the key kind is the one native maps of this key type use.
        let native = unsafe { corvid_ordered_map_new_keyed(entries.len() as i64, i64::from(owns_values), key_kind as i64) };
        for (key, value) in entries {
            // SAFETY: `native` is the live map just made, and each key and value is
            // of its types; the map takes their references.
            unsafe { corvid_ordered_map_set(native, key.bits as *mut c_void, value.bits as *mut c_void) };
        }
        Slot::reference(native)
    }
    fn ok(&mut self, result: &Type, value: Slot) -> Slot {
        self.result(result, RESULT_TAG_OK, value)
    }
    fn err(&mut self, result: &Type, value: Slot) -> Slot {
        self.result(result, RESULT_TAG_ERR, value)
    }
    fn record(&mut self, record: &IrType, fields: Vec<Slot>) -> Slot {
        let bits: Vec<i64> = fields.iter().map(|f| f.bits).collect();
        self.allocate(&Shape::Record(record.id), record_payload_bytes(bits.len()), 0, &bits)
    }
    fn variant(&mut self, sum: &IrType, index: usize, fields: Vec<Slot>) -> Slot {
        let bits: Vec<i64> = std::iter::once(index as i64).chain(fields.iter().map(|f| f.bits)).collect();
        let shape = Shape::Variant(sum.id, index as u32);
        self.allocate(&shape, variant_payload_bytes(fields.len()), 0, &bits)
    }
    /// A `JsonValue`: an object holding the JSON found here, as the
    /// interpreter holds it (`json_value_object`).
    fn json(&mut self, json: &J) -> Slot {
        Slot::reference(super::json_value_object::new_json_value_object(std::sync::Arc::new(json.clone())))
    }
    /// Every text-scalar type is a native String holding its canonical
    /// text.
    fn text_scalar(&mut self, value: corvid_public_json::text_scalar::TextScalar) -> Slot {
        self.native_string(&value.to_text())
    }
    fn discard(&mut self, value: Slot) {
        if value.owned && value.bits != 0 {
            // SAFETY: an owned slot that is not 0 holds one reference to a live heap
            // value, which the decoder gives up here.
            unsafe { corvid_release(value.bits as *const u8) };
        }
    }
}

impl NativeValues<'_> {
    fn result(&mut self, result: &Type, tag: i64, value: Slot) -> Slot {
        let shape = Shape::Type(result.clone());
        // SAFETY: the typeinfo is the compiler's for this `Result` type, whose
        // payload is `RESULT_PAYLOAD_BYTES` long; the allocator ends the program
        // rather than return null.
        let payload = unsafe { corvid_alloc_typed(RESULT_PAYLOAD_BYTES, self.required_typeinfo(&shape)) };
        // SAFETY: the tag and payload offsets lie inside the result payload
        // just allocated, each at an eight-byte boundary.
        unsafe {
            payload.add(RESULT_TAG_OFFSET as usize).cast::<i64>().write(tag);
            payload.add(RESULT_PAYLOAD_OFFSET as usize).cast::<i64>().write(value.bits);
        }
        Slot::reference(payload.cast())
    }
}

/// Encode `value`, whose type is the plan's root, as compact public JSON
/// text with sorted keys. The value is borrowed; the caller owns the
/// returned string. A value with no JSON form, which the checker leaves
/// only for a NaN or infinite `Float`, stops the program with the
/// interpreter's `to_json:` message.
///
/// # Safety
/// `value` must be a live native value of the plan's root type, and
/// `plan`, `plan_len` and `typeinfos` must be as for
/// [`corvid_json_decode_typed`].
#[no_mangle]
pub unsafe extern "C" fn corvid_json_encode_typed(
    value: i64,
    plan: *const u8,
    plan_len: i64,
    typeinfos: *const *const c_void,
) -> CorvidString {
    // SAFETY: `plan` and `plan_len` are a decode plan as
    // `corvid_json_decode_typed` takes it, as this function requires.
    let plan = unsafe { cached_plan(plan, plan_len) };
    let types_by_id = plan.types_by_id();
    let mut reader = NativeValues { plan: &plan, typeinfos, accepts_secrets: false, secret_form: None, table_row: false };
    match corvid_public_json::encode_text(&Slot::scalar(value), &plan.root, &types_by_id, &mut reader) {
        Ok(text) => crate::ffi_bridge::string_from_rust(text),
        // Inside a library a hoisted encoding's failure returns to the
        // host, with an empty String nobody reads.
        Err(reason) if super::outage::hold_runtime_error(&format_args!("to_json: {reason}")) => {
            crate::ffi_bridge::string_from_rust(String::new())
        }
        Err(reason) => {
            say!("corvid: to_json: {reason}");
            super::process_end::end_process(1);
        }
    }
}

/// Encode one argument of a prompt as the model is shown it: the public
/// form with every grounded or uncertain value written as the value it
/// holds (`corvid_public_json::encode_shown_to_a_model`, the function the
/// interpreter shows a prompt's arguments through). Failures are handled
/// as [`corvid_json_encode_typed`] handles them.
///
/// # Safety
/// As for [`corvid_json_encode_typed`].
#[no_mangle]
pub unsafe extern "C" fn corvid_json_encode_shown_to_a_model(
    value: i64,
    plan: *const u8,
    plan_len: i64,
    typeinfos: *const *const c_void,
) -> CorvidString {
    // SAFETY: `plan` and `plan_len` are a decode plan as
    // `corvid_json_decode_typed` takes it, as this function requires.
    let plan = unsafe { cached_plan(plan, plan_len) };
    let types_by_id = plan.types_by_id();
    let mut reader = NativeValues { plan: &plan, typeinfos, accepts_secrets: false, secret_form: None, table_row: false };
    match corvid_public_json::encode_shown_to_a_model(&Slot::scalar(value), &plan.root, &types_by_id, &mut reader) {
        Ok(json) => crate::ffi_bridge::string_from_rust(json.to_string()),
        Err(reason) if super::outage::hold_runtime_error(&format_args!("to_json: {reason}")) => {
            crate::ffi_bridge::string_from_rust(String::new())
        }
        Err(reason) => {
            say!("corvid: to_json: {reason}");
            super::process_end::end_process(1);
        }
    }
}

/// A value a trace records (a run's arguments and result, an `approve`'s
/// arguments), as public JSON with `<redacted>` at every `Secret`. A
/// record is an observation and never stops the run: a value the public
/// form cannot write (a `Float` that is NaN) is recorded as `null`, as the
/// interpreter's own form writes it.
///
/// # Safety
/// As for [`corvid_json_encode_typed`].
#[no_mangle]
pub unsafe extern "C" fn corvid_json_encode_recorded(
    value: i64,
    plan: *const u8,
    plan_len: i64,
    typeinfos: *const *const c_void,
) -> CorvidString {
    // SAFETY: as this function requires, which is what `recorded_text`
    // requires.
    crate::ffi_bridge::string_from_rust(unsafe { recorded_text(value, plan, plan_len, typeinfos) })
}

/// The text [`corvid_json_encode_recorded`] gives, for the runtime's own
/// use: a run that ends as it answers records its result by it.
///
/// # Safety
/// As for [`corvid_json_encode_typed`].
pub(super) unsafe fn recorded_text(value: i64, plan: *const u8, plan_len: i64, typeinfos: *const *const c_void) -> String {
    // SAFETY: `plan` and `plan_len` are a decode plan as
    // `corvid_json_decode_typed` takes it, as this function requires.
    let plan = unsafe { cached_plan(plan, plan_len) };
    let types_by_id = plan.types_by_id();
    let mut reader = NativeValues { plan: &plan, typeinfos, accepts_secrets: false, secret_form: Some(SecretForm::Recorded), table_row: false };
    corvid_public_json::encode_text(&Slot::scalar(value), &plan.root, &types_by_id, &mut reader).unwrap_or_else(|_| "null".to_string())
}

/// One value a table write stores, as JSON for the runtime alone: public
/// JSON, except that each `Secret` is its text, which the runtime seals
/// before the row is stored or recorded ([`SecretForm::Stored`]).
///
/// # Safety
/// As for [`corvid_json_encode_typed`].
#[no_mangle]
pub unsafe extern "C" fn corvid_json_encode_stored(
    value: i64,
    plan: *const u8,
    plan_len: i64,
    typeinfos: *const *const c_void,
) -> CorvidString {
    // SAFETY: `plan` and `plan_len` are a decode plan as
    // `corvid_json_decode_typed` takes it, as this function requires.
    let plan = unsafe { cached_plan(plan, plan_len) };
    let types_by_id = plan.types_by_id();
    let mut reader = NativeValues { plan: &plan, typeinfos, accepts_secrets: false, secret_form: Some(SecretForm::Stored), table_row: true };
    match corvid_public_json::encode_text(&Slot::scalar(value), &plan.root, &types_by_id, &mut reader) {
        Ok(text) => crate::ffi_bridge::string_from_rust(text),
        Err(reason) => panic!("internal compiler error: a stored row has no JSON form: {reason}"),
    }
}

/// One argument of a runtime call whose tool takes a secret, as
/// public JSON: with `<redacted>` at every `Secret` position when
/// `revealed` is 0, the form every record of the call holds, or with the
/// secrets' texts when it is 1, the form only the implementation
/// receives. A key made by `decode_base64_after` has no text, so the
/// revealed form stops the program with the interpreter's message.
///
/// # Safety
/// As for [`corvid_json_encode_typed`]; `name` must be a live Corvid
/// string.
#[no_mangle]
pub unsafe extern "C" fn corvid_json_encode_tool_argument(
    name: CorvidString,
    value: i64,
    plan: *const u8,
    plan_len: i64,
    typeinfos: *const *const c_void,
    revealed: i64,
) -> CorvidString {
    // SAFETY: `plan` and `plan_len` are a decode plan as
    // `corvid_json_decode_typed` takes it, as this function requires.
    let plan = unsafe { cached_plan(plan, plan_len) };
    let types_by_id = plan.types_by_id();
    let secret_form = Some(if revealed != 0 { SecretForm::Revealed } else { SecretForm::Recorded });
    let mut reader = NativeValues { plan: &plan, typeinfos, accepts_secrets: false, secret_form, table_row: false };
    match corvid_public_json::encode_text(&Slot::scalar(value), &plan.root, &types_by_id, &mut reader) {
        Ok(text) => crate::ffi_bridge::string_from_rust(text),
        Err(reason) => {
            // SAFETY: `name` is a live Corvid string, as this function requires.
            let name = unsafe { name.as_str() };
            // Inside a library the failure returns to the host, and the
            // tool is never called.
            if super::outage::hold_runtime_error(&format_args!("tool `{name}`: {reason}")) {
                return crate::ffi_bridge::string_from_rust(String::new());
            }
            say!("corvid: tool `{name}`: {reason}");
            super::process_end::end_process(1);
        }
    }
}

/// Read the `index`th 8-byte slot of the payload at `pointer`, starting
/// `first_offset` bytes in.
///
/// # Safety
/// `pointer` must be a live payload with that slot inside it.
unsafe fn slot_at(pointer: i64, first_offset: i32, index: usize) -> i64 {
    let address = pointer as usize + first_offset as usize + index * SLOT_BYTES as usize;
    // SAFETY: the slot lies inside the live payload at `pointer`, as this
    // function requires, at an eight-byte boundary.
    unsafe { (address as *const i64).read() }
}

impl corvid_public_json::ValueReader for NativeValues<'_> {
    type Value = Slot;

    fn secret(&mut self, value: &Slot) -> Result<J, String> {
        match self.secret_form {
            None => Err("`Secret` has no JSON form".to_string()),
            Some(SecretForm::Recorded) => Ok(J::String(crate::REDACTED_SECRET.to_string())),
            Some(SecretForm::Revealed) => {
                // SAFETY: the slot is a live value of the type being read (the reader's
                // promise, on `NativeValues::typeinfos`), so a
                // secret object.
                let secret = unsafe { super::secret_object::secret_of(value.bits as *const c_void) };
                secret.expose_text().map(|text| J::String(text.to_string())).ok_or_else(|| crate::DECODED_KEY_TO_TOOL.to_string())
            }
            Some(SecretForm::Stored) => {
                // SAFETY: the slot is a live value of the type being read (the reader's
                // promise, on `NativeValues::typeinfos`), so a
                // secret object.
                let secret = unsafe { super::secret_object::secret_of(value.bits as *const c_void) };
                Ok(match secret.expose_text() {
                    Some(text) => J::String(text.to_string()),
                    None => serde_json::json!({ crate::tables::DECODED_KEY_MARKER: true }),
                })
            }
        }
    }

    /// A trace records an upload's digest, never its content, as the
    /// interpreter records one.
    fn upload_digest(&mut self, content: &Slot) -> Option<String> {
        if !matches!(self.secret_form, Some(SecretForm::Recorded)) {
            return None;
        }
        // Native code holds the content as canonical base64url text, which
        // always reads; were it ever not to, the digest is left empty and
        // the content is still never written.
        let text = corvid_public_json::ValueReader::string(self, content).ok();
        // A held file's digest was computed while it was written, so it is
        // never read again to digest it.
        if let (Some(""), Some(held)) = (text.as_deref(), super::upload_route_exports::held()) {
            return Some(held.sha256_hex().to_string());
        }
        let bytes = text.and_then(|text| corvid_crypto::Bytes::from_base64_url(&text).ok());
        Some(bytes.map(|bytes| crate::upload_reading::upload_sha256_hex(&bytes)).unwrap_or_default())
    }

    fn int(&mut self, value: &Slot) -> Result<i64, String> {
        Ok(value.bits)
    }
    fn float(&mut self, value: &Slot) -> Result<f64, String> {
        Ok(f64::from_bits(value.bits as u64))
    }
    /// A Bool occupies the low byte of its slot.
    fn bool(&mut self, value: &Slot) -> Result<bool, String> {
        Ok(value.bits & 0xff != 0)
    }
    /// A database handle, in the form the interpreter prints it in. Only
    /// a run's printed result reaches here: every other place a handle
    /// could be written to JSON is refused when the program is built
    /// (`native_printed_result_type` in `corvid-codegen-cl`).
    fn db_handle(&mut self, value: &Slot) -> Result<J, String> {
        // SAFETY: a native DbHandle slot holds a live handle object.
        Ok(unsafe { super::db_handle_object::db_handle_of(value.bits as *const c_void) }.recorded())
    }
    /// A JSON builder, as the fields it holds now, the form the
    /// interpreter writes. Only a run's printed and recorded result
    /// reaches here: every other place a builder could be written to JSON
    /// is refused when the program is built (`native_printed_result_type`).
    fn json_builder(&mut self, value: &Slot) -> Result<J, String> {
        // SAFETY: a native JsonBuilder slot holds a live builder object.
        Ok(crate::json::builder_fields(unsafe { super::json_builder_object::json_builder_of(value.bits as *const c_void) }))
    }
    /// The tensor a native tensor object holds.
    fn tensor(&mut self, value: &Slot) -> Result<corvid_models::TensorValue, String> {
        // SAFETY: a native Tensor slot holds a live tensor object.
        Ok(unsafe { super::tensor_object::tensor_of(value.bits as *const c_void) }.as_ref().clone())
    }
    /// An embedding's vector, written only for a table row the runtime
    /// stores with the column's model.
    fn embedding(&mut self, ty: &Type, value: &Slot) -> Result<corvid_models::TensorValue, String> {
        if !self.table_row {
            return Err(format!("`{}` has no JSON form", ty.display_name()));
        }
        corvid_public_json::ValueReader::tensor(self, value)
    }
    fn writes_embeddings(&self) -> bool {
        self.table_row
    }
    fn string(&mut self, value: &Slot) -> Result<String, String> {
        // SAFETY: a native String slot holds a live descriptor pointer;
        // `CorvidString` has no destructor, so viewing it releases nothing.
        let text: CorvidString = unsafe { std::mem::transmute(value.bits as *const u8) };
        // SAFETY: `text` is the live string the slot holds, as above.
        Ok(unsafe { text.as_str() }.to_string())
    }
    fn option(&mut self, option: &Type, value: &Slot) -> Result<Option<Slot>, String> {
        if value.bits == 0 {
            return Ok(None);
        }
        let boxed = self.typeinfo(&Shape::Type(option.clone())).is_some();
        // SAFETY: the slot is a live value of the type being read (the reader's
        // promise, on `NativeValues::typeinfos`);
        // a boxed option that is not null holds its value at this offset.
        Ok(Some(if boxed { Slot::scalar(unsafe { slot_at(value.bits, OPTION_PAYLOAD_OFFSET, 0) }) } else { *value }))
    }
    /// A list payload is `{length, data, capacity}`.
    fn list(&mut self, _list: &Type, value: &Slot) -> Result<Vec<Slot>, String> {
        // SAFETY: the slot is a live value of the type being read (the reader's
        // promise, on `NativeValues::typeinfos`),
        // so a list, whose first slot is its length and second its data.
        let length = unsafe { slot_at(value.bits, 0, 0) } as usize;
        // SAFETY: as above.
        let data = unsafe { slot_at(value.bits, 0, 1) };
        // SAFETY: the list's data holds `length` slots.
        Ok((0..length).map(|index| Slot::scalar(unsafe { slot_at(data, 0, index) })).collect())
    }
    /// A map payload points at `{count, key, value, key, value, ...}`.
    fn map(&mut self, _map: &Type, value: &Slot) -> Result<Vec<(Slot, Slot)>, String> {
        // SAFETY: the slot is a live value of the type being read (the reader's
        // promise, on `NativeValues::typeinfos`),
        // so a map, whose first slot points at its count and entries.
        let entries = unsafe { slot_at(value.bits, 0, 0) };
        // SAFETY: as above.
        let count = unsafe { slot_at(entries, 0, 0) } as usize;
        Ok((0..count)
            // SAFETY: the entries hold `count` key and value pairs after the count.
            .map(|index| unsafe {
                (Slot::scalar(slot_at(entries, SLOT_BYTES, 2 * index)), Slot::scalar(slot_at(entries, SLOT_BYTES, 2 * index + 1)))
            })
            .collect())
    }
    fn result(&mut self, _result: &Type, value: &Slot) -> Result<(bool, Slot), String> {
        // SAFETY: the slot is a live value of the type being read (the reader's
        // promise, on `NativeValues::typeinfos`),
        // so a `Result` payload, holding its tag and its value at these offsets.
        let tag = unsafe { slot_at(value.bits, RESULT_TAG_OFFSET, 0) };
        // SAFETY: as above.
        Ok((tag == RESULT_TAG_OK, Slot::scalar(unsafe { slot_at(value.bits, RESULT_PAYLOAD_OFFSET, 0) })))
    }
    fn record(&mut self, record: &IrType, value: &Slot) -> Result<Vec<Slot>, String> {
        // SAFETY: the slot is a live value of the type being read (the reader's
        // promise, on `NativeValues::typeinfos`),
        // so a record payload with a slot per field.
        Ok((0..record.fields.len()).map(|index| Slot::scalar(unsafe { slot_at(value.bits, 0, index) })).collect())
    }
    /// A variant payload is the tag slot, then the variant's fields.
    fn variant(&mut self, sum: &IrType, value: &Slot) -> Result<(usize, Vec<Slot>), String> {
        // SAFETY: the slot is a live value of the type being read (the reader's
        // promise, on `NativeValues::typeinfos`),
        // so a variant payload: its tag slot, then its fields.
        let index = unsafe { slot_at(value.bits, 0, 0) } as usize;
        let variant = sum.variants.get(index).ok_or_else(|| format!("`{}` has no variant {index}", sum.name))?;
        // SAFETY: as above; the variant has these fields after its tag.
        let fields = (0..variant.fields.len()).map(|field| Slot::scalar(unsafe { slot_at(value.bits, 0, field + 1) })).collect();
        Ok((index, fields))
    }
    /// A native grounded value is a heap value whose sources the runtime
    /// keeps by its address. A grounded number
    /// is a heap value of its own holding the number, and a grounded
    /// `Option` one holding the plain option; every other
    /// grounded value is the value itself. The entries are written as the
    /// interpreter writes them.
    fn grounded(&mut self, grounded: &Type, value: &Slot) -> Result<(Slot, Vec<J>), String> {
        let pointer = value.bits as usize;
        let sources = crate::grounded_handles::attestation_for_pointer(pointer)
            .map(|attestation| {
                attestation
                    .provenance
                    .entries
                    .iter()
                    .map(|entry| serde_json::json!({ "kind": entry.kind.label(), "name": entry.name, "timestamp_ms": entry.timestamp_ms }))
                    .collect()
            })
            .unwrap_or_default();
        // A grounded `Option` is a heap value holding the plain option, so a
        // `None` has sources too.
        if matches!(grounded, Type::Grounded(inner) if matches!(**inner, Type::Option(_))) {
            if pointer == 0 {
                return Err("a grounded `Option` that was never made (a null value)".into());
            }
            // SAFETY: the slot is a live value of the type being read (the reader's
            // promise, on `NativeValues::typeinfos`);
            // a grounded `Option` that is not null holds the plain option at this
            // offset.
            return Ok((Slot::scalar(unsafe { slot_at(value.bits, OPTION_PAYLOAD_OFFSET, 0) }), sources));
        }
        let number = matches!(grounded, Type::Grounded(inner) if matches!(**inner, Type::Int | Type::Bool | Type::Float));
        if !number {
            return Ok((Slot::scalar(value.bits), sources));
        }
        if pointer == 0 {
            return Err("a grounded number that was never made (a null value)".into());
        }
        // SAFETY: a grounded number is a live 8-byte payload holding the
        // number's bits, as the allocator's `GroundedNumber` type says.
        Ok((Slot::scalar(unsafe { (pointer as *const i64).read() }), sources))
    }
    /// A `JsonValue` is written as the JSON it holds, its public form.
    fn json(&mut self, value: &Slot) -> Result<J, String> {
        if value.bits == 0 {
            return Err("a `JsonValue` that was never made (a null value)".into());
        }
        // SAFETY: a native JsonValue slot holds a live JsonValue object.
        Ok((**unsafe { super::json_value_object::json_value_of(value.bits as *const std::ffi::c_void) }).clone())
    }
    /// A native text-scalar slot holds its canonical text, read back with
    /// the parser the JSON form uses.
    fn text_scalar(&mut self, ty: &corvid_types::Type, value: &Slot) -> Result<corvid_public_json::text_scalar::TextScalar, String> {
        // SAFETY: a native text-scalar slot holds a live descriptor
        // pointer; `CorvidString` has no destructor.
        let text: CorvidString = unsafe { std::mem::transmute(value.bits as *const u8) };
        // SAFETY: `text` is the live string the slot holds, as above.
        let text = unsafe { super::strings::borrow_corvid_string(&text) };
        corvid_public_json::text_scalar::parse(ty, text).map_err(|error| {
            format!("internal compiler error: a native `{}` holds `{text}`: {error}", ty.display_name())
        })
    }
}
