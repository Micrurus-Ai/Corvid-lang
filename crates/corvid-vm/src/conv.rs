//! Marshalling between Corvid `Value` and `serde_json::Value`.
//!
//! Tools and LLM adapters cross the runtime boundary as JSON. This module
//! is the only place that translation lives. The interpreter calls
//! `value_to_json` to prepare arguments for a tool/LLM call, and
//! `json_to_value` to build a `Value` from the JSON the runtime returned.
//!
//! The inbound direction (JSON → Value) needs the *expected* `Type` so
//! struct results can recover their `type_id` and `type_name`. The
//! interpreter passes the called tool's / prompt's declared return type.

use crate::value::{
    BoxedValue, ListValue, PartialFieldValue, PartialValue, ResumeTokenValue, StreamChunk,
    StructValue, Value,
};
use corvid_ir::IrType;
use corvid_resolve::DefId;
use corvid_types::Type;
use std::collections::HashMap;
use std::sync::Arc;

/// Convert a `Value` to a `serde_json::Value`. Lossless for primitives;
/// structs become JSON objects (the type name is dropped — the receiving
/// tool doesn't need it).
///
/// A `Secret` becomes the redaction marker `<redacted>`, wherever it
/// sits: a tool argument, a record field, a list element. Every trace
/// record, approval, step event, replay key and rendered prompt is
/// built from this form, so none of them can hold a secret's text.
/// A tool implementation receives a secret's text through the public
/// mapping's revealed form (`interp::tool_json`), never through this one.
pub fn value_to_json(v: &Value) -> serde_json::Value {
    to_json(v)
}

fn to_json(v: &Value) -> serde_json::Value {
    match v {
        Value::Secret(_) => serde_json::Value::String(corvid_runtime::REDACTED_SECRET.to_string()),
        Value::Int(n) => serde_json::Value::from(*n),
        Value::Float(f) => serde_json::Value::from(*f),
        // `{"element", "shape", "data"}`, the one tensor form (B51).
        Value::Tensor(t) => t.to_json(),
        // B06 — exact text, never a JSON number, which would round; the
        // public mapping's one printer.
        Value::Decimal(_)
        | Value::Duration(_)
        | Value::Instant(_)
        | Value::TimeZone(_)
        | Value::ZonedTime(_)
        | Value::Currency(_)
        | Value::Locale(_)
        | Value::Bytes(_) => serde_json::Value::String(
            crate::public_json::text_scalar_of_value(v).expect("matched a text scalar").to_text(),
        ),
        Value::String(s) => serde_json::Value::String(s.to_string()),
        Value::Bool(b) => serde_json::Value::Bool(*b),
        Value::Nothing => serde_json::Value::Null,
        Value::Struct(s) => {
            let mut obj = serde_json::Map::new();
            s.with_fields(|fields| {
                for (k, v) in fields {
                    obj.insert(k.clone(), to_json(v));
                }
            });
            serde_json::Value::Object(obj)
        }
        Value::List(items) => {
            serde_json::Value::Array(items.iter_cloned().iter().map(|item| to_json(item)).collect())
        }
        Value::Enum(e) => serde_json::json!({
            "tag": "variant",
            "type": e.type_name(),
            "variant": e.variant_name(),
            "fields": e.fields_cloned().iter().map(|item| to_json(item)).collect::<Vec<_>>(),
        }),
        Value::Map(m) => {
            let entries = m.entries_cloned();
            if entries.iter().all(|(k, _)| matches!(k, Value::String(_))) {
                let mut obj = serde_json::Map::new();
                for (k, v) in &entries {
                    if let Value::String(s) = k {
                        obj.insert(s.to_string(), to_json(v));
                    }
                }
                serde_json::Value::Object(obj)
            } else {
                // Non-String keys can't be a JSON object; render as an
                // array of [key, value] pairs.
                serde_json::Value::Array(
                    entries
                        .iter()
                        .map(|(k, v)| {
                            serde_json::Value::Array(vec![to_json(k), to_json(v)])
                        })
                        .collect(),
                )
            }
        }
        Value::Weak(w) => match w.upgrade() {
            Some(value) => serde_json::json!({ "tag": "weak", "value": to_json(&value) }),
            None => serde_json::json!({ "tag": "weak", "value": serde_json::Value::Null }),
        },
        Value::ResultOk(v) => serde_json::json!({ "tag": "ok", "ok": to_json(&v.get()) }),
        Value::ResultErr(v) => serde_json::json!({ "tag": "err", "err": to_json(&v.get()) }),
        Value::OptionSome(v) => serde_json::json!({ "tag": "some", "value": to_json(&v.get()) }),
        Value::OptionNone => serde_json::json!({ "tag": "none" }),
        Value::Grounded(g) => {
            let inner = to_json(&g.inner.get());
            let sources: Vec<serde_json::Value> = g.provenance.entries.iter().map(|e| {
                serde_json::json!({
                    "kind": e.kind.label(),
                    "name": e.name,
                    "timestamp_ms": e.timestamp_ms,
                })
            }).collect();
            serde_json::json!({ "tag": "grounded", "value": inner, "sources": sources })
        }
        Value::Partial(p) => {
            let mut fields = serde_json::Map::new();
            p.with_fields(|partial_fields| {
                for (name, field) in partial_fields {
                    let value = match field {
                        PartialFieldValue::Complete(value) => {
                            serde_json::json!({ "tag": "complete", "value": to_json(value) })
                        }
                        PartialFieldValue::Streaming => serde_json::json!({ "tag": "streaming" }),
                    };
                    fields.insert(name.clone(), value);
                }
            });
            serde_json::json!({ "tag": "partial", "type": p.type_name(), "fields": fields })
        }
        Value::ResumeToken(token) => serde_json::json!({
            "tag": "resume_token",
            "prompt": token.prompt_name,
            "args": token.args.iter().map(|item| to_json(item)).collect::<Vec<_>>(),
            "delivered": token.delivered.iter().map(|chunk| {
                serde_json::json!({
                    "value": to_json(&chunk.value),
                    "cost": serde_json::to_value(ChunkCost(chunk.cost)).unwrap_or_default(),
                    "confidence": chunk.confidence,
                    "tokens": chunk.tokens,
                })
            }).collect::<Vec<_>>(),
            "provider_session": token.provider_session,
        }),
        Value::Stream(stream) => serde_json::json!({
            "tag": "stream",
            "backpressure": stream.backpressure().label()
        }),
        // Closures (slice 45j) are opaque: JSON cannot carry code +
        // captured environment, and tools must never receive one.
        // The sentinel exists purely for trace-debug visibility;
        // `json_to_value` has no inverse for this shape.
        Value::Closure(c) => serde_json::json!({
            "tag": "closure_opaque_sentinel",
            "arity": c.arity(),
        }),
        // Phase 33S3a — `Value::DbHandle` cannot be represented as
        // JSON in a way that survives `json_to_value`'s inverse
        // round-trip: the underlying `Arc<DbHandleInner>` carries
        // pointer identity into the runtime's slotmap, and a JSON
        // value cannot carry that pointer. We emit an opaque
        // sentinel here PURELY for trace-debug visibility — it
        // lets traces show "a DbHandle was returned" with the
        // diagnostic path — but `json_to_value` rejects this shape
        // when it sees `expected: Type::DbHandle` so a marshalled
        // JSON DbHandle can never be turned back into a runtime
        // handle. The typed-Value dispatch path is the ONLY way to
        // produce a `Value::DbHandle`; that's what makes the
        // opacity guarantee structural rather than documentary.
        Value::DbHandle(inner) => serde_json::json!({
            "tag": "db_handle_opaque_sentinel",
            "handle_id": inner.handle_id,
            "path": inner.path,
        }),
        // Phase 33R5b-a — `Value::JsonValue`'s payload IS the JSON
        // shape; the round trip is lossless. Unlike DbHandle there
        // is no opacity gate because there is no underlying
        // registry the value indexes into. Cloning the inner
        // serde_json::Value is structurally necessary because the
        // returned `serde_json::Value` is owned by the caller.
        Value::JsonValue(value) => (**value).clone(),
        // Phase 33R5b-a — `Value::JsonBuilder` is a process-
        // internal mutation surface. Emit a snapshot of the
        // current state for trace-debug visibility. There is no
        // `json_to_value` round-trip for JsonBuilder (the type
        // is constructed only by `json_object_new`).
        Value::JsonBuilder(builder) => match builder.lock() {
            Ok(map) => serde_json::Value::Object((*map).clone()),
            Err(_) => serde_json::json!({
                "tag": "json_builder_poisoned",
            }),
        },
        // A held file is never put in JSON whole; its size and digest are
        // what a trace may hold.
        Value::HeldUpload(held) => serde_json::json!({ "size": held.size(), "sha256": held.sha256_hex() }),
    }
}

/// Convert a `serde_json::Value` to a `Value`, guided by the `expected`
/// type. The type table `types_by_id` is consulted when the expected
/// type is a struct so the rebuilt `StructValue` carries the right
/// `type_id` and `type_name`.
pub fn json_to_value(
    json: serde_json::Value,
    expected: &Type,
    types_by_id: &HashMap<DefId, &IrType>,
) -> Result<Value, ConvError> {
    use serde_json::Value as J;
    match (expected, json) {
        // B06 — a tool result or a model reply carries these types as
        // their exact text, read by the public mapping's one parser.
        (ty, J::String(text)) if corvid_public_json::text_scalar::name(ty).is_some() => {
            corvid_public_json::text_scalar::parse(ty, &text)
                .map(crate::public_json::value_of_text_scalar)
                .map_err(|problem| ConvError::TypeMismatch { expected: ty.display_name(), got: format!("`{text}`: {problem}") })
        }
        (Type::Int, J::Number(n)) => n
            .as_i64()
            .map(Value::Int)
            .ok_or_else(|| ConvError::TypeMismatch {
                expected: "Int".into(),
                got: "non-integer number".into(),
            }),
        // Map<String, V> (45g) decodes from a JSON object; other key
        // types decode from an array of [key, value] pairs (the same
        // shapes value_to_json emits).
        (Type::Map(key_ty, val_ty), J::Object(obj)) if matches!(**key_ty, Type::String) => {
            let mut entries = Vec::with_capacity(obj.len());
            for (k, v) in obj {
                entries.push((
                    Value::String(std::sync::Arc::from(k.as_str())),
                    json_to_value(v.clone(), val_ty, types_by_id)?,
                ));
            }
            Ok(Value::Map(crate::value::MapValue::new(entries)))
        }
        (Type::Map(key_ty, val_ty), J::Array(pairs)) => {
            let mut entries = Vec::with_capacity(pairs.len());
            for pair in pairs {
                let J::Array(kv) = pair else {
                    return Err(ConvError::TypeMismatch {
                        expected: "a [key, value] pair".into(),
                        got: "a non-array element".into(),
                    });
                };
                if kv.len() != 2 {
                    return Err(ConvError::TypeMismatch {
                        expected: "a [key, value] pair".into(),
                        got: format!("an array of length {}", kv.len()),
                    });
                }
                entries.push((
                    json_to_value(kv[0].clone(), key_ty, types_by_id)?,
                    json_to_value(kv[1].clone(), val_ty, types_by_id)?,
                ));
            }
            Ok(Value::Map(crate::value::MapValue::new(entries)))
        }
        // Float absorbs both JSON floats and JSON integers (LLMs often
        // emit `1` where a float field is declared).
        (Type::Float, J::Number(n)) => n
            .as_f64()
            .map(Value::Float)
            .ok_or_else(|| ConvError::TypeMismatch {
                expected: "Float".into(),
                got: "non-float number".into(),
            }),
        (Type::String, J::String(s)) => Ok(Value::String(Arc::from(s))),
        (Type::Bool, J::Bool(b)) => Ok(Value::Bool(b)),
        (Type::Nothing, J::Null) => Ok(Value::Nothing),
        // Some tools/LLMs return `null` for any "absent" value. Honour it
        // for `Nothing` returns; reject elsewhere.
        (_, J::Null) => Err(ConvError::TypeMismatch {
            expected: type_label(expected),
            got: "null".into(),
        }),
        (Type::List(elem_ty), J::Array(items)) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                out.push(json_to_value(item, elem_ty, types_by_id)?);
            }
            Ok(Value::List(ListValue::new(out)))
        }
        (Type::Stream(_), got) => Err(ConvError::TypeMismatch {
            expected: "Stream".into(),
            got: json_kind(&got).into(),
        }),
        (Type::Partial(inner_ty), J::Object(map)) => partial_from_json(map, inner_ty, types_by_id),
        (Type::ResumeToken(inner_ty), J::Object(map)) => {
            resume_token_from_json(map, inner_ty, types_by_id)
        }
        (Type::Option(inner_ty), J::Object(map)) => match map.get("tag").and_then(|v| v.as_str()) {
            Some("some") => {
                let raw = map.get("value").cloned().ok_or_else(|| ConvError::TypeMismatch {
                    expected: "Option::Some payload".into(),
                    got: "missing `value` field".into(),
                })?;
                Ok(Value::OptionSome(BoxedValue::new(json_to_value(raw, inner_ty, types_by_id)?)))
            }
            Some("none") => Ok(Value::OptionNone),
            _ => Err(ConvError::TypeMismatch {
                expected: type_label(expected),
                got: "object".into(),
            }),
        },
        (Type::Result(ok_ty, err_ty), J::Object(map)) => {
            match map.get("tag").and_then(|v| v.as_str()) {
                Some("ok") => {
                    let raw = map.get("ok").cloned().ok_or_else(|| ConvError::TypeMismatch {
                        expected: "Result::Ok payload".into(),
                        got: "missing `ok` field".into(),
                    })?;
                    Ok(Value::ResultOk(BoxedValue::new(json_to_value(raw, ok_ty, types_by_id)?)))
                }
                Some("err") => {
                    let raw = map.get("err").cloned().ok_or_else(|| ConvError::TypeMismatch {
                        expected: "Result::Err payload".into(),
                        got: "missing `err` field".into(),
                    })?;
                    Ok(Value::ResultErr(BoxedValue::new(json_to_value(raw, err_ty, types_by_id)?)))
                }
                _ => Err(ConvError::TypeMismatch {
                    expected: type_label(expected),
                    got: "object".into(),
                }),
            }
        }
        // An imported record carries its id in the merged IR type
        // table, so it decodes exactly like a local one.
        (
            Type::Struct(def_id) | Type::ImportedStruct(corvid_types::types::ImportedStructType { def_id, .. }),
            J::Object(map),
        ) => {
            let ir_type = types_by_id
                .get(def_id)
                .copied()
                .ok_or(ConvError::UnknownStructType(*def_id))?;
            // A sum type (enum) decodes from a `{"tag":"variant", ...}`
            // envelope (slice 52g-3c-5): find the named variant, decode
            // its positional fields, and build a `Value::Enum`. This is
            // the inverse of the `Value::Enum` case in `value_to_json`,
            // and is what lets a tool/connector result carrying a typed
            // error variant round-trip through JSON.
            if !ir_type.variants.is_empty() {
                for (key, required) in [("tag", "variant"), ("type", ir_type.name.as_str())] {
                    if let Some(actual) = map.get(key) {
                        if actual.as_str() != Some(required) {
                            return Err(ConvError::TypeMismatch {
                                expected: format!("{key} = `{required}`"),
                                got: actual.to_string(),
                            });
                        }
                    }
                }
                let variant_name = map
                    .get("variant")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| ConvError::TypeMismatch {
                        expected: ir_type.name.clone(),
                        got: "object without a `variant` tag".into(),
                    })?;
                let (idx, variant) = ir_type
                    .variants
                    .iter()
                    .enumerate()
                    .find(|(_, v)| v.name == variant_name)
                    .ok_or_else(|| ConvError::TypeMismatch {
                        expected: format!("a variant of `{}`", ir_type.name),
                        got: format!("unknown variant `{variant_name}`"),
                    })?;
                let payload = match map.get("fields") {
                    Some(J::Array(items)) => items.as_slice(),
                    None => &[],
                    Some(other) => return Err(ConvError::TypeMismatch {
                        expected: format!("an array of fields for `{variant_name}`"),
                        got: json_kind(other).into(),
                    }),
                };
                if payload.len() != variant.fields.len() {
                    return Err(ConvError::TypeMismatch {
                        expected: format!("{} fields for `{variant_name}`", variant.fields.len()),
                        got: format!("{} fields", payload.len()),
                    });
                }
                let mut fields = Vec::with_capacity(payload.len());
                for (raw, field) in payload.iter().zip(&variant.fields) {
                    let value = json_to_value(raw.clone(), &field.ty, types_by_id)?;
                    check_field_refinement(variant_name, field, &value)?;
                    fields.push(value);
                }
                return Ok(Value::Enum(crate::value::EnumValue::new(
                    ir_type.id,
                    ir_type.name.clone(),
                    idx as u32,
                    variant.name.clone(),
                    fields,
                )));
            }
            let mut fields = Vec::with_capacity(ir_type.fields.len());
            for field in &ir_type.fields {
                let raw = map
                    .get(&field.name)
                    .cloned()
                    .ok_or_else(|| ConvError::MissingField {
                        struct_name: ir_type.name.clone(),
                        field: field.name.clone(),
                    })?;
                let v = json_to_value(raw, &field.ty, types_by_id)?;
                check_field_refinement(&ir_type.name, field, &v)?;
                fields.push((field.name.clone(), v));
            }
            Ok(Value::Struct(StructValue::new(
                ir_type.id,
                ir_type.name.clone(),
                fields,
            )))
        }
        // `Unknown` accepts any JSON, lossy. Used as a graceful fallback.
        (Type::Unknown, json) => Ok(json_to_value_loose(json)),
        // Phase 33S3a — the opacity guarantee. A JSON value cannot
        // reconstruct a `Value::DbHandle` because the underlying
        // `Arc<DbHandleInner>` carries pointer identity into the
        // runtime's slotmap. Even when the JSON shape matches the
        // `value_to_json` sentinel (which exists for trace-debug
        // visibility), this path REFUSES to mint a handle from
        // JSON — that's what makes "you cannot fabricate a SQLite
        // connection in user code" a load-bearing language property
        // rather than a documentation claim. The only path to a
        // valid `Value::DbHandle` is the typed-Value dispatch
        // surface in `Runtime::call_tool` for `db_open` (33S3b).
        // A `Secret` has no JSON form: a tool result, a model reply, a
        // request body or a resumed job cannot mint one, so a secret's
        // text never arrives through a channel the trace records. The
        // only paths to a `Value::Secret` are the runtime's own
        // `secret(name)` and `random_token(bytes)`, decoded by
        // [`secret_tool_result_to_value`].
        (Type::Secret, _got) => Err(ConvError::TypeMismatch {
            expected: "Secret (only produced by `secret(name)` from std/secrets and `random_token(bytes)` from std/crypto)".into(),
            got: "JSON payload - a secret cannot be read from JSON".into(),
        }),
        (Type::DbHandle, _got) => Err(ConvError::TypeMismatch {
            expected: "DbHandle (only producible by the runtime's db_open dispatch path)".into(),
            got: "JSON payload — opaque handles cannot be reconstructed from JSON".into(),
        }),
        // Phase 33R5b-a — `Type::JsonValue`'s payload IS the JSON
        // shape, so the conversion is the natural identity:
        // wrap the input in an Arc. Unlike DbHandle there is NO
        // opacity gate here — the JsonValue type is a recoverable
        // wrapper around `serde_json::Value`, not a registry
        // index. This is what lets `json_parse` return a
        // `Result<JsonValue, String>` whose Ok payload round-
        // trips cleanly.
        (Type::JsonValue, json) => Ok(Value::JsonValue(Arc::new(json))),
        // Phase 33R5b-a — `Type::JsonBuilder` cannot be
        // reconstructed from JSON either; the type is constructed
        // ONLY by `json_object_new`'s typed-Value dispatch path.
        // Reject the conversion if anyone tries.
        (Type::JsonBuilder, _got) => Err(ConvError::TypeMismatch {
            expected: "JsonBuilder (only producible by the runtime's json_object_new dispatch path)".into(),
            got: "JSON payload — builders cannot be reconstructed from JSON".into(),
        }),
        (expected, got) => Err(ConvError::TypeMismatch {
            expected: type_label(expected),
            got: json_kind(&got).into(),
        }),
    }
}

/// An agent's argument named `name`, read back from the JSON a trace or a
/// held request wrote for it. A held request writes [`value_to_json`]'s
/// form; a trace writes the public form where the type has one (a choice
/// as its name, an `Option` as its value or `null`) and [`value_to_json`]'s
/// where it has none. Both are read here: [`json_to_value`] first, then the
/// public mapping's decoder. A route's own records (`path`, the caller as
/// `Caller`) have no public form and no entry in the type table; such a
/// record is read field by field and named as the server named it: the
/// caller as [`crate::caller_value`] builds it, any other after its
/// parameter. Replay and a server reading a held request back both read
/// here, so what one can read, the other can.
pub fn json_to_argument(
    name: &str,
    json: serde_json::Value,
    expected: &Type,
    types_by_id: &HashMap<DefId, &IrType>,
) -> Result<Value, ConvError> {
    match (expected, json) {
        // A route that lets anyone in is given its caller as an `Option`.
        (Type::Option(inner), json) if matches!(**inner, Type::RouteParams(_)) => {
            let tag = json.get("tag").and_then(|tag| tag.as_str()).map(str::to_string);
            match (json, tag.as_deref()) {
                (serde_json::Value::Null, _) | (_, Some("none")) => Ok(Value::OptionNone),
                (mut envelope, Some("some")) => {
                    let value = envelope.get_mut("value").map(serde_json::Value::take).unwrap_or_default();
                    Ok(Value::OptionSome(BoxedValue::new(json_to_argument(name, value, inner, types_by_id)?)))
                }
                (json, _) => Ok(Value::OptionSome(BoxedValue::new(json_to_argument(name, json, inner, types_by_id)?))),
            }
        }
        (Type::RouteParams(fields), serde_json::Value::Object(mut object)) => {
            let record = if *expected == Type::actor() { "actor" } else { name };
            let mut values = Vec::with_capacity(fields.len());
            for (field, field_ty) in fields {
                let json = object.remove(field).ok_or_else(|| ConvError::MissingField {
                    struct_name: name.to_string(),
                    field: field.clone(),
                })?;
                values.push((field.clone(), json_to_argument(field, json, field_ty, types_by_id)?));
            }
            Ok(Value::Struct(StructValue::new(DefId(0), record, values)))
        }
        (expected, json) => json_to_value(json.clone(), expected, types_by_id).or_else(|error| {
            crate::public_json::decode_public_json(&json, expected, types_by_id, crate::public_json::UnknownFields::Reject)
                .map_err(|_| error)
        }),
    }
}

/// The result of a runtime tool that produces a `Secret`, by the tool's
/// declared return type: `random_token(bytes) -> Secret` returns the
/// text, and `secret(name) -> Result<Secret, String>` returns
/// `{"tag": "ok", "ok": text}` or `{"tag": "err", "err": message}`.
/// The interpreter calls this only for the runtime's own secret tools,
/// whose recorded results carry `<redacted>` in place of the text.
pub fn secret_tool_result_to_value(json: serde_json::Value, return_ty: &Type) -> Result<Value, ConvError> {
    match (return_ty, json) {
        (Type::Secret, serde_json::Value::String(text)) => Ok(Value::Secret(corvid_crypto::Secret::from_text(text))),
        (Type::Result(ok, err), json) if **ok == Type::Secret && **err == Type::String => secret_read_result_to_value(json),
        (other, _) => Err(ConvError::TypeMismatch {
            expected: format!("{} (a tool that produces a secret)", other.display_name()),
            got: "a result that is not a secret tool's".into(),
        }),
    }
}

/// The `Result<Secret, String>` of `secret(name)`.
fn secret_read_result_to_value(mut json: serde_json::Value) -> Result<Value, ConvError> {
    let mismatch = || ConvError::TypeMismatch {
        expected: "Result<Secret, String>".into(),
        got: "a result that is not `secret(name)`'s".into(),
    };
    match json.get("tag").and_then(|tag| tag.as_str()) {
        // The secret takes the text's own buffer, so no copy lingers.
        Some("ok") => match json.get_mut("ok").map(std::mem::take) {
            Some(serde_json::Value::String(text)) => {
                Ok(Value::ResultOk(BoxedValue::new(Value::Secret(corvid_crypto::Secret::from_text(text)))))
            }
            _ => Err(mismatch()),
        },
        Some("err") => match json.get("err") {
            Some(serde_json::Value::String(message)) => {
                Ok(Value::ResultErr(BoxedValue::new(Value::String(Arc::from(message.as_str())))))
            }
            _ => Err(mismatch()),
        },
        _ => Err(mismatch()),
    }
}

/// Best-effort JSON → Value conversion when the expected type is unknown.
/// Used as a fallback path; never produces structs (no type_id available).
fn json_to_value_loose(json: serde_json::Value) -> Value {
    use serde_json::Value as J;
    match json {
        J::Null => Value::Nothing,
        J::Bool(b) => Value::Bool(b),
        J::Number(n) => {
            if let Some(i) = n.as_i64() {
                Value::Int(i)
            } else if let Some(f) = n.as_f64() {
                Value::Float(f)
            } else {
                Value::Nothing
            }
        }
        J::String(s) => Value::String(Arc::from(s)),
        J::Array(items) => Value::List(ListValue::new(items.into_iter().map(json_to_value_loose).collect::<Vec<_>>())),
        J::Object(_) => {
            // Without a type, we can't rebuild a Struct. Drop to Nothing
            // and let the interpreter surface a clean error if the value
            // is used.
            Value::Nothing
        }
    }
}

fn type_label(t: &Type) -> String {
    match t {
        Type::Int => "Int".into(),
        Type::Float => "Float".into(),
        Type::String => "String".into(),
        Type::Bool => "Bool".into(),
        Type::Nothing => "Nothing".into(),
        Type::Map(_, _) => "Map".into(),
        Type::Tensor { .. } => "Tensor".into(),
        Type::Struct(_) => "struct".into(),
        Type::ImportedStruct(imported) => imported.name.clone(),
        Type::List(elem) => format!("List<{}>", type_label(elem)),
        Type::Stream(inner) => format!("Stream<{}>", type_label(inner)),
        Type::Result(ok, err) => format!("Result<{}, {}>", type_label(ok), type_label(err)),
        Type::Option(inner) => format!("Option<{}>", type_label(inner)),
        Type::Weak(inner, effects) => {
            if effects.is_any() {
                format!("Weak<{}>", type_label(inner))
            } else {
                let effect_names: Vec<&'static str> = effects
                    .effects()
                    .into_iter()
                    .map(|effect| match effect {
                        corvid_ast::WeakEffect::ToolCall => "tool_call",
                        corvid_ast::WeakEffect::Llm => "llm",
                        corvid_ast::WeakEffect::Approve => "approve",
                        corvid_ast::WeakEffect::Human => "human",
                    })
                    .collect();
                format!("Weak<{}, {{{}}}>", type_label(inner), effect_names.join(", "))
            }
        }
        Type::Tainted(inner) | Type::Uncertain(inner) | Type::Grounded(inner) => format!("Grounded<{}>", type_label(inner)),
        Type::Partial(inner) => format!("Partial<{}>", type_label(inner)),
        Type::ResumeToken(inner) => format!("ResumeToken<{}>", type_label(inner)),
        Type::Upload(inner) => format!("Upload<{}>", type_label(inner)),
        Type::Page(inner) => format!("Page<{}>", type_label(inner)),
        Type::Response(inner) => format!("Response<{}>", type_label(inner)),
        Type::Conflict(row, _) => format!("Conflict<{}>", type_label(row)),
        Type::Ranked(item) => format!("Ranked<{}>", type_label(item)),
        Type::TraceId => "TraceId".into(),
        Type::DbHandle => "DbHandle".into(),
        Type::JsonValue => "JsonValue".into(),
        Type::JsonBuilder => "JsonBuilder".into(),
        Type::JsonError => "JsonError".into(),
        Type::Failure => "Failure".into(),
        Type::FailureKind => "FailureKind".into(),
        Type::RegexMatch => "RegexMatch".into(),
        Type::Segment => "Segment".into(),
        Type::TextChunk => "TextChunk".into(),
        Type::ModelOutputs(outputs) => outputs.type_name().into(),
        Type::Embedding(of) => format!("Embedding<{}>", of.model).into(),
        Type::Decimal => "Decimal".into(),
        Type::Duration => "Duration".into(),
        Type::Instant => "Instant".into(),
        Type::TimeZone => "TimeZone".into(),
        Type::ZonedTime => "ZonedTime".into(),
        Type::Currency => "Currency".into(),
        Type::Locale => "Locale".into(),
        Type::Bytes => "Bytes".into(),
        Type::Secret => "Secret".into(),
        Type::RouteParams(_) => "route path params".into(),
        Type::Function { .. } => "function".into(),
        Type::Unknown => "<unknown>".into(),
    }
}

fn resume_token_from_json(
    map: serde_json::Map<String, serde_json::Value>,
    inner_ty: &Type,
    types_by_id: &HashMap<DefId, &IrType>,
) -> Result<Value, ConvError> {
    if map.get("tag").and_then(|v| v.as_str()) != Some("resume_token") {
        return Err(ConvError::TypeMismatch {
            expected: "resume_token".into(),
            got: json_kind(&serde_json::Value::Object(map)).into(),
        });
    }
    let prompt_name = map
        .get("prompt")
        .and_then(|v| v.as_str())
        .ok_or_else(|| ConvError::TypeMismatch {
            expected: "resume token prompt".into(),
            got: "missing `prompt` field".into(),
        })?
        .to_string();
    let args = map
        .get("args")
        .and_then(|v| v.as_array())
        .map(|items| {
            items
                .iter()
                .cloned()
                .map(|raw| json_to_value(raw, &Type::Unknown, types_by_id))
                .collect::<Result<Vec<_>, _>>()
        })
        .transpose()?
        .unwrap_or_default();
    let delivered = map
        .get("delivered")
        .and_then(|v| v.as_array())
        .map(|items| {
            items
                .iter()
                .map(|raw| resume_chunk_from_json(raw, inner_ty, types_by_id))
                .collect::<Result<Vec<_>, _>>()
        })
        .transpose()?
        .unwrap_or_default();
    let provider_session = map
        .get("provider_session")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    Ok(Value::ResumeToken(ResumeTokenValue {
        prompt_name,
        args,
        delivered,
        provider_session,
    }))
}

/// A delivered chunk's cost in a resume token: a JSON number when it reads
/// back exactly, decimal text otherwise (`corvid_decimal::json_number`).
#[derive(serde::Serialize, serde::Deserialize)]
struct ChunkCost(#[serde(with = "corvid_decimal::json_number")] corvid_decimal::Decimal);

fn resume_chunk_from_json(
    raw: &serde_json::Value,
    inner_ty: &Type,
    types_by_id: &HashMap<DefId, &IrType>,
) -> Result<StreamChunk, ConvError> {
    let serde_json::Value::Object(map) = raw else {
        return Err(ConvError::TypeMismatch {
            expected: "resume token delivered chunk".into(),
            got: json_kind(raw).into(),
        });
    };
    let value_raw = map.get("value").cloned().ok_or_else(|| ConvError::TypeMismatch {
        expected: "resume token chunk value".into(),
        got: "missing `value` field".into(),
    })?;
    let value = json_to_value(value_raw, inner_ty, types_by_id)?;
    Ok(StreamChunk {
        value,
        // A number from a token written before exact money, or decimal
        // text for an amount no number holds (exact money XM-1).
        cost: match map.get("cost") {
            None | Some(serde_json::Value::Null) => corvid_decimal::Decimal::ZERO,
            Some(cost) => serde_json::from_value::<ChunkCost>(cost.clone())
                .map_err(|error| ConvError::TypeMismatch { expected: "a chunk's cost, as an amount".into(), got: error.to_string() })?
                .0,
        },
        confidence: map
            .get("confidence")
            .and_then(|v| v.as_f64())
            .unwrap_or(1.0),
        tokens: map.get("tokens").and_then(|v| v.as_u64()).unwrap_or(0),
    })
}

fn partial_from_json(
    map: serde_json::Map<String, serde_json::Value>,
    inner_ty: &Type,
    types_by_id: &HashMap<DefId, &IrType>,
) -> Result<Value, ConvError> {
    let (type_id, type_name, fields) = match inner_ty {
        Type::Struct(def_id) | Type::ImportedStruct(corvid_types::types::ImportedStructType { def_id, .. }) => {
            let ir_type = types_by_id
                .get(def_id)
                .copied()
                .ok_or(ConvError::UnknownStructType(*def_id))?;
            (ir_type.id, ir_type.name.clone(), ir_type.fields.as_slice())
        }
        other => {
            return Err(ConvError::TypeMismatch {
                expected: "Partial<struct>".into(),
                got: type_label(other),
            })
        }
    };

    let field_map = if map.get("tag").and_then(|v| v.as_str()) == Some("partial") {
        match map.get("fields") {
            Some(serde_json::Value::Object(fields)) => fields,
            _ => {
                return Err(ConvError::TypeMismatch {
                    expected: "Partial fields object".into(),
                    got: "missing `fields` field".into(),
                })
            }
        }
    } else {
        &map
    };

    let mut out = HashMap::new();
    for field in fields {
        let Some(raw) = field_map.get(&field.name) else {
            out.insert(field.name.clone(), PartialFieldValue::Streaming);
            continue;
        };
        let value = partial_field_from_json(raw.clone(), &field.ty, types_by_id)?;
        out.insert(field.name.clone(), value);
    }
    Ok(Value::Partial(PartialValue::new(type_id, type_name, out)))
}

fn partial_field_from_json(
    raw: serde_json::Value,
    field_ty: &Type,
    types_by_id: &HashMap<DefId, &IrType>,
) -> Result<PartialFieldValue, ConvError> {
    match raw {
        serde_json::Value::Object(map) => match map.get("tag").and_then(|v| v.as_str()) {
            Some("streaming") => Ok(PartialFieldValue::Streaming),
            Some("complete") => {
                let value = map
                    .get("value")
                    .cloned()
                    .ok_or_else(|| ConvError::TypeMismatch {
                        expected: "Partial complete value".into(),
                        got: "missing `value` field".into(),
                    })?;
                Ok(PartialFieldValue::Complete(json_to_value(
                    value,
                    field_ty,
                    types_by_id,
                )?))
            }
            _ => Ok(PartialFieldValue::Complete(json_to_value(
                serde_json::Value::Object(map),
                field_ty,
                types_by_id,
            )?)),
        },
        other => Ok(PartialFieldValue::Complete(json_to_value(
            other,
            field_ty,
            types_by_id,
        )?)),
    }
}

fn json_kind(j: &serde_json::Value) -> &'static str {
    match j {
        serde_json::Value::Null => "null",
        serde_json::Value::Bool(_) => "bool",
        serde_json::Value::Number(_) => "number",
        serde_json::Value::String(_) => "string",
        serde_json::Value::Array(_) => "array",
        serde_json::Value::Object(_) => "object",
    }
}

/// Whether `value` holds `field`'s refinement, and if not the value as
/// shown in a message. The one rule every check of a refinement uses:
/// decoding, building a record in code, assigning a field, and reading
/// a table row.
pub fn refinement_breach(field: &corvid_ir::IrField, value: &Value) -> Option<String> {
    refinement_breach_of(field.refinement.as_ref()?, value)
}

/// [`refinement_breach`] for any refinement, a parameter's included: the
/// value as shown in a message when `refinement` refuses it.
pub fn refinement_breach_of(refinement: &corvid_ast::Refinement, value: &Value) -> Option<String> {
    // A calc rule has to be run, which only the interpreter can do
    // (`Interpreter::hold_field`). Asked here, with no way to run it, the
    // value is refused whatever it is: never passed unchecked.
    if let Some(rule) = refinement.calc() {
        // The caller of the decode runs the rule on the decoded value,
        // and said so (`decode_holding_rules`).
        if corvid_public_json::caller_checks_calc_rules() {
            return None;
        }
        return Some(corvid_public_json::calc_rule_unchecked(&value_to_json(value).to_string(), &rule.name));
    }
    // A built-in rule on an `Option<T>` holds the value it holds, and
    // `None` always passes (`Type::ruled`).
    match value {
        Value::OptionNone => return None,
        Value::OptionSome(held) => return refinement_breach_of(refinement, &held.get()),
        _ => {}
    }
    // A list is shown by its length: its items may be large, and the
    // length is what the refinement measures.
    if let Value::List(list) = value {
        let length = list.len() as u64;
        return (!refinement.admits_length(length)).then(|| format!("a list of {length} items"));
    }
    // A `Decimal` is compared exactly, and shown as the number it is in
    // the program, `0.009`, as an `Int` is: the compiler's own message for
    // a constant outside the range shows it so.
    if let Value::Decimal(amount) = value {
        return (!refinement.admits_decimal(amount)).then(|| amount.to_string());
    }
    let admitted = match value {
        Value::Int(n) => refinement.admits_int(*n),
        Value::String(s) => refinement.admits_text(s),
        // Form/type mismatches are rejected at typecheck; anything
        // else reaching here has no value check.
        _ => true,
    };
    (!admitted).then(|| value_to_json(value).to_string())
}

/// Slice 50j — enforce a field's declared value refinement after
/// its structural decode. Violations render actionably (field,
/// value, refinement) because this exact string is what `with
/// repair N` feeds back to the model.
pub fn check_field_refinement(
    struct_name: &str,
    field: &corvid_ir::IrField,
    value: &Value,
) -> Result<(), ConvError> {
    if let Some(got) = refinement_breach(field, value) {
        return Err(ConvError::RefinementViolated {
            struct_name: struct_name.to_string(),
            field: field.name.clone(),
            // In words: this message is what `with repair N` sends back
            // to the model, and what a tool's author reads, and neither
            // reads the program's source. It is the wording a refused
            // request gets (`corvid_public_json::refinement_violation`).
            refinement: field
                .refinement
                .as_ref()
                .map(|r| {
                    let measured = match value {
                        Value::List(_) => corvid_ast::Measured::Items,
                        Value::String(_) => corvid_ast::Measured::Characters,
                        _ => corvid_ast::Measured::Number,
                    };
                    r.in_words(measured).unwrap_or_else(|| format!("a value {}", r.describe()))
                })
                .unwrap_or_default(),
            words: field.refinement.as_ref().and_then(|r| r.message()).map(str::to_string),
            got,
        });
    }
    Ok(())
}

#[derive(Debug, Clone)]
pub enum ConvError {
    TypeMismatch { expected: String, got: String },
    MissingField { struct_name: String, field: String },
    UnknownStructType(DefId),
    /// Slice 50j — a structurally valid field value violated its
    /// declared refinement. The message names the field, the value,
    /// and the refinement so the structured-output repair loop can
    /// feed the model an actionable correction.
    RefinementViolated {
        struct_name: String,
        field: String,
        refinement: String,
        /// The rule's `else "..."`, told in place of `refinement`.
        words: Option<String>,
        got: String,
    },
}

impl std::fmt::Display for ConvError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TypeMismatch { expected, got } => {
                write!(f, "expected `{expected}`, got `{got}`")
            }
            Self::MissingField { struct_name, field } => {
                write!(f, "field `{field}` missing on `{struct_name}`")
            }
            Self::RefinementViolated {
                struct_name,
                field,
                refinement: _,
                words: Some(words),
                got,
            } => write!(f, "field `{field}` on `{struct_name}`: {words} (this value is {got})"),
            Self::RefinementViolated {
                struct_name,
                field,
                refinement,
                words: None,
                got,
            } => {
                write!(
                    f,
                    "field `{field}` on `{struct_name}` must be {refinement}, and {got} is not"
                )
            }
            Self::UnknownStructType(id) => {
                write!(f, "no IR type registered for DefId({})", id.0)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn refinement_violation_rejects_decode_with_actionable_message() {
        use corvid_ir::{IrField, IrType};
        let ir_type = IrType {
            id: corvid_resolve::DefId(1),
            name: "Person".into(),
            fields: vec![
                IrField {
                    name: "age".into(),
                    ty: Type::Int,
                    refinement: Some(corvid_ast::Refinement::Between { min: 0, max: 150, message: None }),
                    label: None,
                    json_key: None,
                    span: corvid_ast::Span::new(0, 0),
                },
            ],
            variants: Vec::new(),
            span: corvid_ast::Span::new(0, 0),
        };
        let mut types_by_id = std::collections::HashMap::new();
        types_by_id.insert(ir_type.id, &ir_type);

        let ok = json_to_value(
            serde_json::json!({"age": 42}),
            &Type::Struct(ir_type.id),
            &types_by_id,
        );
        assert!(ok.is_ok(), "in-range value must decode: {ok:?}");

        let err = json_to_value(
            serde_json::json!({"age": 200}),
            &Type::Struct(ir_type.id),
            &types_by_id,
        )
        .expect_err("out-of-range value must refuse decode");
        let message = err.to_string();
        assert!(
            message == "field `age` on `Person` must be a number between 0 and 150, and 200 is not",
            "the violation must name field, refinement, and value (it feeds the repair loop): {message}"
        );
    }

    /// A `Decimal` field's range is held by the same one check, compared
    /// by digits: each bound decodes, one step past each is refused in
    /// the words a model can correct from.
    #[test]
    fn a_decimal_outside_its_range_is_refused_with_the_range_in_words() {
        use corvid_ir::{IrField, IrType};
        let decimal = |text: &str| corvid_decimal::Decimal::parse(text).unwrap();
        let ir_type = IrType {
            id: corvid_resolve::DefId(1),
            name: "Invoice".into(),
            fields: vec![IrField {
                name: "amount".into(),
                ty: Type::Decimal,
                refinement: Some(corvid_ast::Refinement::DecimalBetween { min: decimal("0.01"), max: decimal("100000"), message: None }),
                label: None,
                json_key: None,
                span: corvid_ast::Span::new(0, 0),
            }],
            variants: Vec::new(),
            span: corvid_ast::Span::new(0, 0),
        };
        let mut types_by_id = std::collections::HashMap::new();
        types_by_id.insert(ir_type.id, &ir_type);
        let read = |amount: &str| json_to_value(serde_json::json!({ "amount": amount }), &Type::Struct(ir_type.id), &types_by_id).map(|_| ()).map_err(|e| e.to_string());
        for inside in ["0.01", "100000", "100000.00"] {
            assert_eq!(read(inside), Ok(()), "{inside}");
        }
        assert_eq!(read("0.009"), Err("field `amount` on `Invoice` must be a number between 0.01 and 100000, and 0.009 is not".into()));
        assert_eq!(read("100000.01"), Err("field `amount` on `Invoice` must be a number between 0.01 and 100000, and 100000.01 is not".into()));
        // In code, the value is shown as the number it is.
        let rule = ir_type.fields[0].refinement.as_ref().unwrap();
        assert_eq!(refinement_breach_of(rule, &Value::Decimal(decimal("0.009"))).as_deref(), Some("0.009"));
        assert_eq!(refinement_breach_of(rule, &Value::Decimal(decimal("0.01"))), None);
    }

    /// A model's answer that breaks a rule with its author's words is told
    /// them, with the value it gave, so it corrects from what a person is
    /// told; the rule admits the same values.
    #[test]
    fn a_rule_with_the_authors_words_tells_a_model_them() {
        use corvid_ir::{IrField, IrType};
        let ir_type = IrType {
            id: corvid_resolve::DefId(1),
            name: "Order".into(),
            fields: vec![IrField {
                name: "quantity".into(),
                ty: Type::Int,
                refinement: Some(corvid_ast::Refinement::Between { min: 1, max: 99, message: Some("Order between 1 and 99".into()) }),
                label: None,
                json_key: None,
                span: corvid_ast::Span::new(0, 0),
            }],
            variants: Vec::new(),
            span: corvid_ast::Span::new(0, 0),
        };
        let mut types_by_id = std::collections::HashMap::new();
        types_by_id.insert(ir_type.id, &ir_type);
        let read = |quantity: i64| json_to_value(serde_json::json!({ "quantity": quantity }), &Type::Struct(ir_type.id), &types_by_id).map(|_| ()).map_err(|e| e.to_string());
        assert_eq!(read(99), Ok(()));
        assert_eq!(read(100), Err("field `quantity` on `Order`: Order between 1 and 99 (this value is 100)".into()));
    }

    /// A `Decimal` field's places are held by the same one check, counted
    /// as the value is written: `1.50` is kept and `1.500` is refused, a
    /// model's answer told so in the words it can correct from. Joined to
    /// a range, a value that breaks either is refused with both said.
    #[test]
    fn a_decimal_with_too_many_places_is_refused_with_the_places_in_words() {
        use corvid_ir::{IrField, IrType};
        let decimal = |text: &str| corvid_decimal::Decimal::parse(text).unwrap();
        let field = |name: &str, refinement| IrField { name: name.into(), ty: Type::Decimal, refinement: Some(refinement), label: None, json_key: None, span: corvid_ast::Span::new(0, 0) };
        let range = corvid_ast::DecimalRange { min: decimal("0.01"), max: decimal("100000") };
        let ir_type = IrType {
            id: corvid_resolve::DefId(1),
            name: "Invoice".into(),
            fields: vec![
                field("amount", corvid_ast::Refinement::AtMostPlaces { places: 2, range: Some(range), message: None }),
                field("units", corvid_ast::Refinement::AtMostPlaces { places: 0, range: None, message: None }),
            ],
            variants: Vec::new(),
            span: corvid_ast::Span::new(0, 0),
        };
        let mut types_by_id = std::collections::HashMap::new();
        types_by_id.insert(ir_type.id, &ir_type);
        let read = |amount: &str, units: &str| {
            json_to_value(serde_json::json!({ "amount": amount, "units": units }), &Type::Struct(ir_type.id), &types_by_id).map(|_| ()).map_err(|e| e.to_string())
        };
        for inside in ["0.01", "12.5", "1.50", "100000.00"] {
            assert_eq!(read(inside, "3"), Ok(()), "{inside}");
        }
        for outside in ["1.005", "1.500", "100000.01", "0.001"] {
            assert_eq!(read(outside, "3"), Err(format!("field `amount` on `Invoice` must be a number between 0.01 and 100000 with at most 2 decimal places, and {outside} is not")));
        }
        assert_eq!(read("1", "3.0"), Err("field `units` on `Invoice` must be an amount with no decimal places, and 3.0 is not".into()));
        // In code, the value is shown as the number it is, zeros and all.
        let rule = ir_type.fields[0].refinement.as_ref().unwrap();
        assert_eq!(refinement_breach_of(rule, &Value::Decimal(decimal("1.500"))).as_deref(), Some("1.500"));
        assert_eq!(refinement_breach_of(rule, &Value::Decimal(decimal("1.50"))), None);
        assert_eq!(refinement_breach_of(rule, &Value::Decimal(decimal("-1.50"))).as_deref(), Some("-1.50"));
        let whole = ir_type.fields[1].refinement.as_ref().unwrap();
        assert_eq!(refinement_breach_of(whole, &Value::Decimal(decimal("-3"))), None);
        assert_eq!(refinement_breach_of(whole, &Value::Int(7)), None);
    }


    #[test]
    fn primitives_roundtrip() {
        let cases = [
            (Value::Int(42), json!(42)),
            (Value::Float(1.5), json!(1.5)),
            (Value::String(Arc::from("hi")), json!("hi")),
            (Value::Bool(true), json!(true)),
            (Value::Nothing, json!(null)),
        ];
        let empty: HashMap<DefId, &IrType> = HashMap::new();
        for (v, j) in cases {
            assert_eq!(value_to_json(&v), j.clone());
            let typ = match &v {
                Value::Int(_) => Type::Int,
                Value::Float(_) => Type::Float,
                Value::String(_) => Type::String,
                Value::Bool(_) => Type::Bool,
                Value::Nothing => Type::Nothing,
                _ => unreachable!(),
            };
            assert_eq!(json_to_value(j, &typ, &empty).unwrap(), v);
        }
    }

    #[test]
    fn list_roundtrips() {
        let v = Value::List(ListValue::new(vec![Value::Int(1), Value::Int(2)]));
        let j = value_to_json(&v);
        assert_eq!(j, json!([1, 2]));
        let empty: HashMap<DefId, &IrType> = HashMap::new();
        let back = json_to_value(j, &Type::List(Box::new(Type::Int)), &empty).unwrap();
        assert_eq!(back, v);
    }

    #[test]
    fn struct_rebuilds_from_json() {
        // Build a fake IrType for `Decision { should_refund: Bool }`.
        let id = DefId(7);
        let ir_type = IrType {
            variants: Vec::new(),
            id,
            name: "Decision".into(),
            fields: vec![corvid_ir::IrField {
                name: "should_refund".into(),
                ty: Type::Bool,
                refinement: None,
                label: None,
                json_key: None,
                span: corvid_ast::Span::new(0, 0),
            }],
            span: corvid_ast::Span::new(0, 0),
        };
        let mut by_id = HashMap::new();
        by_id.insert(id, &ir_type);

        let json = json!({"should_refund": true});
        let v = json_to_value(json, &Type::Struct(id), &by_id).unwrap();
        match v {
            Value::Struct(s) => {
                assert_eq!(s.type_name(), "Decision");
                assert_eq!(s.type_id(), id);
                assert_eq!(s.get_field("should_refund").unwrap(), Value::Bool(true));
            }
            other => panic!("expected struct, got {other:?}"),
        }
    }

    #[test]
    fn missing_field_errors() {
        let id = DefId(1);
        let ir_type = IrType {
            variants: Vec::new(),
            id,
            name: "X".into(),
            fields: vec![corvid_ir::IrField {
                name: "needed".into(),
                ty: Type::Int,
                refinement: None,
                label: None,
                json_key: None,
                span: corvid_ast::Span::new(0, 0),
            }],
            span: corvid_ast::Span::new(0, 0),
        };
        let mut by_id = HashMap::new();
        by_id.insert(id, &ir_type);
        let err = json_to_value(json!({}), &Type::Struct(id), &by_id).unwrap_err();
        assert!(matches!(err, ConvError::MissingField { .. }));
    }
}
