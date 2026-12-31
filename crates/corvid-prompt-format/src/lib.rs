//! JSON Schema generation for Corvid prompt return types.
//!
//! `schema_for(&Type, &types_by_id) -> serde_json::Value` builds the
//! JSON Schema fragment that LLM adapters embed in structured-output
//! requests (Anthropic via `tool_use`, OpenAI via
//! `response_format: json_schema`, future providers via their own
//! dialects). The schema is the language's contract with the model:
//! it tells the model what shape Corvid expects back.
//!
//! The schema describes the public JSON form, the one `T.to_json()`
//! writes and HTTP bodies use (`corvid_public_json`): an `Option` is
//! its value or `null`, a sum type is
//! `{"tag": "variant", "type": …, "variant": …, "fields": [...]}`. The
//! shape of each construct comes from `corvid_public_json::schema`,
//! which the published OpenAPI document shares, so what a model is
//! shown and what a frontend is shown cannot drift. Every type is
//! written inline (no `$ref`s), which providers' structured-output APIs
//! accept best.
//!
//! This logic used to live in `corvid-vm` because the interpreter
//! happened to need it first. It moved into its own crate so the
//! native code generator can reuse it without depending on the
//! interpreter, and so future providers' schema dialects have an
//! obvious place to live.
//!
//! The schema generator depends on `corvid-types` (the `Type` enum),
//! `corvid-ir` (struct field metadata), and `corvid-resolve`
//! (`DefId`). It does not depend on `corvid-runtime` — the runtime
//! crate stays type-agnostic by design.

use corvid_ir::IrType;
use corvid_resolve::DefId;
use corvid_public_json::schema;
use corvid_types::Type;
use serde_json::{json, Value};
use std::collections::HashMap;

/// Build a JSON Schema (Draft 2020-12 compatible subset) for `ty`.
///
/// `types_by_id` is consulted for struct types so the schema includes
/// nested object definitions inline (no `$ref`s — keeps things simple
/// and matches what providers' structured-output APIs accept best).
pub fn schema_for(ty: &Type, types_by_id: &HashMap<DefId, &IrType>) -> Value {
    schema_for_inner(ty, types_by_id, &mut Vec::new())
}

/// The schema a prompt's reply is requested with: none for a `String`,
/// which a model answers in plain text, and `schema_for` otherwise. Both
/// tiers ask this, so both send a model the same request.
pub fn reply_schema(ty: &Type, types_by_id: &HashMap<DefId, &IrType>) -> Option<Value> {
    (!matches!(ty, Type::String)).then(|| schema_for(ty, types_by_id))
}

/// The key a typed stream's answer lists its items under:
/// `{"items": [T, ...]}` (typed prompt streams TS-2).
pub const STREAM_ITEMS_KEY: &str = "items";

/// The item type of a prompt that streams items, if it does: the IR's
/// rule (`corvid_ir::streamed_item`), which decides how a streamed prompt
/// is answered too.
pub use corvid_ir::streamed_item;

/// A prompt's whole answer as its decoder reads it: a prompt that streams
/// items is answered `{"items": [...]}`, as [`prompt_reply_schema`] asks,
/// and read as its list; any other answer is read as it is. An answer to
/// a typed stream of another shape is refused by name, never read as one
/// item. Both tiers unwrap through this, so they refuse the same answers.
pub fn whole_answer_json(return_ty: &Type, json: Value) -> Result<Value, String> {
    match streamed_item(return_ty) {
        Some(_) => items_of_whole_answer(json),
        None => Ok(json),
    }
}

/// A prompt's whole answer written as [`whole_answer_json`] reads it: a
/// prompt that streams items gets its list back in `{"items": [...]}`, any
/// other answer is written as it is. What a recorded answer is stored as,
/// so a replay reads it back through the one rule.
pub fn into_whole_answer_json(return_ty: &Type, json: Value) -> Value {
    match streamed_item(return_ty) {
        Some(_) => {
            let mut map = serde_json::Map::new();
            map.insert(STREAM_ITEMS_KEY.to_string(), json);
            Value::Object(map)
        }
        None => json,
    }
}

/// The list inside a typed stream's whole answer, `{"items": [...]}`.
/// Native code, which knows from the compiler that the prompt streams
/// items, asks this directly.
pub fn items_of_whole_answer(json: Value) -> Result<Value, String> {
    match json {
        Value::Object(mut map) if map.get(STREAM_ITEMS_KEY).is_some_and(Value::is_array) => Ok(map.remove(STREAM_ITEMS_KEY).unwrap_or_default()),
        other => Err(format!("a stream of items is answered as {{\"{}\": [...]}}, and the answer was {other}", STREAM_ITEMS_KEY)),
    }
}

/// The schema a prompt with this return type is requested with, the one
/// answer to "what does the model get asked for" that every tier reads:
/// - a prompt that streams items ([`streamed_item`]) is asked for every
///   item at once, as `{"items": [T, ...]}`, an object because every
///   provider's structured output mode needs one at the top level;
/// - any other stream is asked for as its item type is;
/// - any other type is asked for as [`reply_schema`] says: a `String` with
///   none, in plain text.
pub fn prompt_reply_schema(return_ty: &Type, types_by_id: &HashMap<DefId, &IrType>) -> Option<Value> {
    match (streamed_item(return_ty), return_ty) {
        (Some(item), _) => Some(stream_items_schema(schema_for(item, types_by_id))),
        (None, Type::Stream(inner)) => reply_schema(inner, types_by_id),
        (None, other) => reply_schema(other, types_by_id),
    }
}

/// The name of the type a prompt's reply is asked for, as the program
/// declares it (`Order`, `List<Order>`, `Stream<Order>`), or `None` for a
/// reply in plain text, which [`prompt_reply_schema`] asks with no schema.
/// Named from the declared type, never the schema, so two records with the
/// same fields keep their own names. A `Grounded<T>` is named as `T`: the
/// grounding is the runtime's, and the model is asked for `T`. Both tiers
/// name a reply type through this, for replay's message only: it is part
/// of no call's identity.
pub fn prompt_reply_type_name(return_ty: &Type, types_by_id: &HashMap<DefId, &IrType>) -> Option<String> {
    prompt_reply_schema(return_ty, types_by_id)?;
    let shown = match return_ty {
        Type::Grounded(inner) => inner.as_ref(),
        other => other,
    };
    Some(corvid_ir::type_name_among(types_by_id.values().copied(), shown))
}

/// `{"items": [item, ...]}`, the whole answer a typed stream is read from.
pub fn stream_items_schema(item: Value) -> Value {
    json!({
        "type": "object",
        "properties": { STREAM_ITEMS_KEY: { "type": "array", "items": item } },
        "required": [STREAM_ITEMS_KEY],
        "additionalProperties": false,
    })
}

/// JSON Schema for the compiler-known `JsonError` record. Prompt
/// schemas and the published OpenAPI document both use this one.
pub fn json_error_schema() -> Value {
    let fields = corvid_types::json_error_fields();
    let properties: serde_json::Map<String, Value> =
        fields.iter().map(|(name, _)| (name.to_string(), json!({ "type": "string" }))).collect();
    let required: Vec<&str> = fields.iter().map(|(name, _)| *name).collect();
    json!({
        "type": "object",
        "properties": properties,
        "required": required,
        "additionalProperties": false,
    })
}

fn schema_for_inner(
    ty: &Type,
    types_by_id: &HashMap<DefId, &IrType>,
    visiting: &mut Vec<DefId>,
) -> Value {
    match ty {
        Type::Int => corvid_public_json::schema::int(),
        Type::Float => json!({ "type": "number" }),
        Type::String => json!({ "type": "string" }),
        Type::Bool => json!({ "type": "boolean" }),
        Type::Nothing => json!({ "type": "null" }),
        Type::Tensor { element, .. } => corvid_models::TensorValue::json_schema(*element),
        Type::Map(key, value) => {
            if matches!(**key, Type::String) {
                schema::text_keyed_map(schema_for_inner(value, types_by_id, visiting))
            } else {
                schema::pair_map(
                    schema_for_inner(key, types_by_id, visiting),
                    schema_for_inner(value, types_by_id, visiting),
                )
            }
        }
        Type::List(elem) => schema::list(schema_for_inner(elem, types_by_id, visiting)),
        Type::Stream(inner) => schema_for_inner(inner, types_by_id, visiting),
        Type::Option(inner) => schema::nullable(schema_for_inner(inner, types_by_id, visiting)),
        Type::Result(ok, err) => schema::result(
            schema_for_inner(ok, types_by_id, visiting),
            schema_for_inner(err, types_by_id, visiting),
        ),
        Type::Weak(inner, _) => json!({
            "type": "object",
            "properties": {
                "tag": { "const": "weak" },
                "value": schema_for_inner(inner, types_by_id, visiting),
            },
            "required": ["tag", "value"],
            "additionalProperties": false,
        }),
        Type::Grounded(inner) => schema_for_inner(inner, types_by_id, visiting),
        Type::Tainted(inner) | Type::Uncertain(inner) => schema_for_inner(inner, types_by_id, visiting),
        Type::Partial(inner) => partial_schema(inner, types_by_id, visiting),
        Type::ResumeToken(inner) => resume_token_schema(inner, types_by_id, visiting),
        // A declared record or sum type, of this file or brought in from
        // another: both name a declaration in the one table, and a type
        // from another file is asked for exactly as one of this file is.
        // An imported type used to be described as an object of any
        // shape, so a model was shown none of an imported choice's
        // options, and the line a missing recorded answer says to paste
        // held `{}` (market readiness, item 665).
        Type::Struct(_) | Type::ImportedStruct(_) => {
            let Some(ir_type) = corvid_ir::declared_type(ty, types_by_id) else {
                return json!({ "type": "object" });
            };
            let def_id = &ir_type.id;
            // Cycle guard: if we're already building this struct's schema
            // higher up the stack, emit an empty object placeholder. The
            // type system doesn't actually permit recursive types in
            // v0.5, so this is defensive only.
            if visiting.contains(def_id) {
                return json!({ "type": "object" });
            }
            visiting.push(*def_id);
            let schema = if !ir_type.variants.is_empty() {
                schema::sum(
                    ir_type
                        .variants
                        .iter()
                        .map(|variant| {
                            // A variant's fields travel by position, so
                            // each position says the name it was declared
                            // with, and the variant says how it is written:
                            // `Plan(goal)`. Without them a model sees only
                            // "a string" and cannot tell a goal from a title.
                            let payload = variant
                                .fields
                                .iter()
                                .map(|field| named(schema_for_inner(&field.ty, types_by_id, visiting), &field.name))
                                .collect();
                            let written = variant.fields.iter().map(|field| field.name.as_str()).collect::<Vec<_>>().join(", ");
                            let mut described = schema::variant(&ir_type.name, &variant.name, payload);
                            if !written.is_empty() {
                                described["description"] = json!(format!("{}({written})", variant.name));
                            }
                            described
                        })
                        .collect(),
                )
            } else {
                schema::record(
                    ir_type
                        .fields
                        .iter()
                        .map(|field| schema::RecordField {
                            name: field.key().to_string(),
                            schema: schema_for_inner(&field.ty, types_by_id, visiting),
                            optional: matches!(field.ty, Type::Option(_)),
                        })
                        .collect(),
                )
            };
            visiting.pop();
            schema
        }
        // A conflict has the sum-type shape, one alternative per case it
        // can be.
        Type::Conflict(row, cases) => schema::sum(
            cases
                .cases()
                .map(|case| {
                    let payload = case.field().map(|_| schema_for_inner(row, types_by_id, visiting)).into_iter().collect();
                    schema::variant("Conflict", case.name(), payload)
                })
                .collect(),
        ),
        Type::RouteParams(_) => json!({ "type": "object" }),
        // `Function` and `Unknown` shouldn't appear as prompt return
        // types in well-typed programs. Emit a permissive schema so the
        // adapter doesn't fail catastrophically; the type checker is the
        // real backstop.
        Type::Function { .. } => json!({}),
        // `TraceId` also shouldn't appear as a prompt return type;
        // if it does, fall back to string (traces are path-backed).
        Type::TraceId => json!({ "type": "string" }),
        // Phase 33S3a — `DbHandle` is structurally not a prompt
        // return type: it carries an Arc<rusqlite::Connection> the
        // model could never produce. Emit an empty permissive
        // schema so a hypothetical malformed prompt declaration
        // doesn't crash the format layer; the typechecker is the
        // real backstop and will surface the misuse upstream.
        Type::DbHandle => json!({}),
        // Phase 33R5b-a — `JsonValue` could conceivably be a
        // prompt return type (an LLM that emits structured JSON)
        // but the schema layer doesn't constrain its shape — by
        // design JsonValue is the dynamic-JSON path. Emit a
        // permissive schema; downstream prompt validation can
        // tighten if the prompt declares a typed shape.
        Type::JsonValue => json!({}),
        // Phase 33R5b-a — `JsonBuilder` is process-internal and
        // shouldn't appear as a prompt return type; emit a
        // permissive schema and let the typechecker enforce.
        Type::JsonBuilder => json!({}),
        Type::JsonError => json_error_schema(),
        // B03 — a `RegexMatch` points into one text the program
        // matched; a model has no such text to point into, so it is
        // not a prompt return type. Permissive, like `DbHandle`.
        Type::RegexMatch => json!({}),
        // Only a caught outage makes a `Failure`; a model cannot answer
        // one, and the checker refuses it as a prompt result.
        Type::Failure | Type::FailureKind => json!({}),
        // A chunk's offsets point into a text the program cut; a model has
        // no such text, so it is not a prompt result either.
        Type::TextChunk => json!({}),
        // Only asking a field's rule makes a `Refused`; a model cannot
        // answer one.
        Type::Refused => json!({}),
        // A transcript's segment: its fields from the one list the checker
        // types them by, `start` and `end` as their duration text.
        Type::Segment => schema::record(
            corvid_types::segment_fields()
                .into_iter()
                .map(|(name, ty)| schema::RecordField {
                    name: name.to_string(),
                    schema: schema_for_inner(&ty, types_by_id, visiting),
                    optional: false,
                })
                .collect(),
        ),
        // A model's outputs: an object with a field per output, each in a
        // tensor's form.
        Type::ModelOutputs(outputs) => schema::record(
            outputs
                .fields
                .iter()
                .map(|(name, ty)| schema::RecordField {
                    name: name.clone(),
                    schema: schema_for_inner(ty, types_by_id, visiting),
                    optional: false,
                })
                .collect(),
        ),
        // An embedding is a model's vector, not something a prompt is
        // shown or answers; nothing validates against this.
        Type::Embedding(_) => json!({ "not": {} }),
        // A model never produces or receives a secret: the checker
        // refuses a `Secret` in a prompt's parameters and return type.
        // Should one reach a schema anyway, nothing validates against it.
        Type::Secret => json!({ "not": {} }),
        // B06 — a model reads and writes these as their exact text, with
        // the schema every public projection shares, so an amount never
        // passes through a float on its way to or from a model.
        // `Bytes` likewise crosses as its base64url text.
        Type::Decimal
        | Type::Duration
        | Type::Instant
        | Type::TimeZone
        | Type::ZonedTime
        | Type::Currency
        | Type::Locale
        | Type::Bytes => {
            corvid_public_json::text_scalar::json_schema(ty).expect("a text-scalar type has a schema")
        }
        // Slice 51f — `Upload<Format>` and `Page<Item>` are
        // HTTP-boundary types, not prompt return types: an upload is
        // received bytes and a page is assembled by the server, so
        // neither is something a model produces. Emit permissive
        // schemas (an upload as a string handle, a page as an array of
        // its element schema); the typechecker is the real backstop.
        Type::Upload(_) => json!({ "type": "string" }),
        // The checker keeps a connector `Response` out of every prompt, so
        // no schema ever describes one; an empty schema keeps this total.
        Type::Response(_) => json!({}),
        // The checker refuses a `Ranked` as a prompt's result (a score is
        // measured, never claimed), so no schema describes one.
        Type::Ranked(_) => json!({}),
        Type::Page(inner) => schema::list(schema_for_inner(inner, types_by_id, visiting)),
        Type::Unknown => json!({}),
    }
}

fn resume_token_schema(
    inner: &Type,
    types_by_id: &HashMap<DefId, &IrType>,
    visiting: &mut Vec<DefId>,
) -> Value {
    json!({
        "type": "object",
        "properties": {
            "tag": { "const": "resume_token" },
            "prompt": { "type": "string" },
            "args": { "type": "array", "items": {} },
            "delivered": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "value": schema_for_inner(inner, types_by_id, visiting),
                        "cost": { "type": "number" },
                        "confidence": { "type": "number" },
                        "tokens": { "type": "integer" },
                    },
                    "required": ["value"],
                    "additionalProperties": false,
                }
            },
            "provider_session": { "type": ["string", "null"] },
        },
        "required": ["tag", "prompt", "delivered"],
        "additionalProperties": false,
    })
}

fn partial_schema(
    inner: &Type,
    types_by_id: &HashMap<DefId, &IrType>,
    visiting: &mut Vec<DefId>,
) -> Value {
    let Some(ir_type) = corvid_ir::declared_type(inner, types_by_id) else {
        return json!({ "type": "object" });
    };

    let mut properties = serde_json::Map::new();
    for field in &ir_type.fields {
        let field_schema = schema_for_inner(&field.ty, types_by_id, visiting);
        properties.insert(
            field.key().to_string(),
            json!({
                "oneOf": [
                    {
                        "type": "object",
                        "properties": {
                            "tag": { "const": "complete" },
                            "value": field_schema,
                        },
                        "required": ["tag", "value"],
                        "additionalProperties": false,
                    },
                    {
                        "type": "object",
                        "properties": {
                            "tag": { "const": "streaming" },
                        },
                        "required": ["tag"],
                        "additionalProperties": false,
                    }
                ]
            }),
        );
    }

    json!({
        "type": "object",
        "properties": properties,
        "additionalProperties": false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use corvid_ast::Span;
    use corvid_ir::{IrField, IrType as IrT};

    fn empty() -> HashMap<DefId, &'static IrT> {
        HashMap::new()
    }

    #[test]
    fn primitives_match_json_schema_types() {
        let by_id = empty();
        assert_eq!(schema_for(&Type::Int, &by_id), json!({"type": "integer", "format": "int64"}));
        assert_eq!(schema_for(&Type::Float, &by_id), json!({"type": "number"}));
        assert_eq!(schema_for(&Type::String, &by_id), json!({"type": "string"}));
        assert_eq!(schema_for(&Type::Bool, &by_id), json!({"type": "boolean"}));
        assert_eq!(schema_for(&Type::Nothing, &by_id), json!({"type": "null"}));
    }

    #[test]
    fn list_emits_array_with_items() {
        let by_id = empty();
        let s = schema_for(&Type::List(Box::new(Type::String)), &by_id);
        assert_eq!(s, json!({"type": "array", "items": {"type": "string"}}));
    }

    #[test]
    fn struct_emits_object_with_required_fields() {
        let id = DefId(11);
        let ir_type: IrT = IrT {
            variants: Vec::new(),
            id,
            name: "Decision".into(),
            fields: vec![
                IrField {
                    name: "should_refund".into(),
                    ty: Type::Bool,
                    refinement: None,
                    label: None,
                    json_key: None,
                    span: Span::new(0, 0),
                },
                IrField {
                    name: "reason".into(),
                    ty: Type::String,
                    refinement: None,
                    label: None,
                    json_key: None,
                    span: Span::new(0, 0),
                },
            ],
            span: Span::new(0, 0),
        };
        // Leak via Box::leak so the &'static reference works in this
        // narrow test scope without lifetime gymnastics.
        let leaked: &'static IrT = Box::leak(Box::new(ir_type));
        let mut by_id: HashMap<DefId, &IrT> = HashMap::new();
        by_id.insert(id, leaked);
        let s = schema_for(&Type::Struct(id), &by_id);
        let obj = s.as_object().unwrap();
        assert_eq!(obj["type"], "object");
        assert_eq!(obj["additionalProperties"], false);
        assert_eq!(
            obj["properties"]["should_refund"],
            json!({"type": "boolean"})
        );
        assert_eq!(obj["properties"]["reason"], json!({"type": "string"}));
        let required = obj["required"].as_array().unwrap();
        assert!(required.contains(&json!("should_refund")));
        assert!(required.contains(&json!("reason")));
    }

    #[test]
    fn nested_struct_inlines_subschema() {
        let inner_id = DefId(20);
        let outer_id = DefId(21);
        let inner: &'static IrT = Box::leak(Box::new(IrT {
            variants: Vec::new(),
            id: inner_id,
            name: "Order".into(),
            fields: vec![IrField {
                name: "id".into(),
                ty: Type::String,
                refinement: None,
                label: None,
                json_key: None,
                span: Span::new(0, 0),
            }],
            span: Span::new(0, 0),
        }));
        let outer: &'static IrT = Box::leak(Box::new(IrT {
            variants: Vec::new(),
            id: outer_id,
            name: "Wrap".into(),
            fields: vec![IrField {
                name: "order".into(),
                ty: Type::Struct(inner_id),
                refinement: None,
                label: None,
                json_key: None,
                span: Span::new(0, 0),
            }],
            span: Span::new(0, 0),
        }));
        let mut by_id: HashMap<DefId, &IrT> = HashMap::new();
        by_id.insert(inner_id, inner);
        by_id.insert(outer_id, outer);
        let s = schema_for(&Type::Struct(outer_id), &by_id);
        let order_schema = &s["properties"]["order"];
        assert_eq!(order_schema["type"], "object");
        assert_eq!(order_schema["properties"]["id"], json!({"type": "string"}));
    }

    /// The schema describes the public form the reply is read in: an
    /// `Option` is the value or `null` and may be left out of a record, a
    /// `Result` is `{"tag": "ok", "ok": …}`, and a sum type names its
    /// variants with `tag`, `type` and positional `fields`.
    #[test]
    fn schemas_describe_the_public_json_form() {
        let by_id = empty();
        assert_eq!(
            schema_for(&Type::Option(Box::new(Type::Int)), &by_id),
            json!({"type": ["integer", "null"], "format": "int64"})
        );
        let result = schema_for(&Type::Result(Box::new(Type::Int), Box::new(Type::String)), &by_id);
        assert_eq!(result["oneOf"][0]["properties"]["ok"], json!({"type": "integer", "format": "int64"}));
        assert_eq!(result["oneOf"][0]["required"], json!(["ok"]));
        assert_eq!(result["oneOf"][1]["properties"]["err"], json!({"type": "string"}));

        let record_id = DefId(41);
        let sum_id = DefId(42);
        let sum: &'static IrT = Box::leak(Box::new(IrT {
            id: sum_id,
            name: "Severity".into(),
            fields: Vec::new(),
            variants: vec![
                corvid_ir::IrEnumVariant { name: "Low".into(), fields: Vec::new(), status: None, span: Span::new(0, 0) },
                corvid_ir::IrEnumVariant {
                    name: "High".into(),
                    fields: vec![IrField { name: "reason".into(), ty: Type::String, refinement: None, label: None, json_key: None, span: Span::new(0, 0) }],
                    status: None, span: Span::new(0, 0),
                },
            ],
            span: Span::new(0, 0),
        }));
        let record: &'static IrT = Box::leak(Box::new(IrT {
            id: record_id,
            name: "Verdict".into(),
            variants: Vec::new(),
            fields: vec![
                IrField { name: "summary".into(), ty: Type::String, refinement: None, label: None, json_key: None, span: Span::new(0, 0) },
                IrField {
                    name: "assignee".into(),
                    ty: Type::Option(Box::new(Type::String)),
                    refinement: None,
                    label: None,
                    json_key: None,
                    span: Span::new(0, 0),
                },
                IrField { name: "severity".into(), ty: Type::Struct(sum_id), refinement: None, label: None, json_key: None, span: Span::new(0, 0) },
            ],
            span: Span::new(0, 0),
        }));
        let mut by_id: HashMap<DefId, &IrT> = HashMap::new();
        by_id.insert(record_id, record);
        by_id.insert(sum_id, sum);
        let s = schema_for(&Type::Struct(record_id), &by_id);
        assert_eq!(s["required"], json!(["summary", "severity"]));
        assert_eq!(s["properties"]["assignee"], json!({"type": ["string", "null"]}));
        let high = &s["properties"]["severity"]["oneOf"][1];
        assert_eq!(high["properties"]["tag"], json!({"const": "variant"}));
        assert_eq!(high["properties"]["type"], json!({"const": "Severity"}));
        assert_eq!(high["properties"]["variant"], json!({"const": "High"}));
        // A variant's field travels by position, so the position says the
        // name it was declared with, and the variant says how it is written.
        // A model shown only "a string" took a goal for a title (live
        // check, 2026-12-14).
        assert_eq!(high["properties"]["fields"]["prefixItems"], json!([{"type": "string", "description": "reason"}]));
        assert_eq!(high["description"], json!("High(reason)"));
        assert_eq!(s["properties"]["severity"]["oneOf"][0].get("description"), None, "a variant with no fields needs no more than its name");
        assert_eq!(high["required"], json!(["variant", "fields"]));
        assert_eq!(s["properties"]["severity"]["oneOf"][0]["required"], json!(["variant"]));
    }

    #[test]
    fn partial_struct_schema_marks_each_field_complete_or_streaming() {
        let id = DefId(30);
        let ir_type: &'static IrT = Box::leak(Box::new(IrT {
            variants: Vec::new(),
            id,
            name: "Plan".into(),
            fields: vec![
                IrField {
                    name: "title".into(),
                    ty: Type::String,
                    refinement: None,
                    label: None,
                    json_key: None,
                    span: Span::new(0, 0),
                },
                IrField {
                    name: "ready".into(),
                    ty: Type::Bool,
                    refinement: None,
                    label: None,
                    json_key: None,
                    span: Span::new(0, 0),
                },
            ],
            span: Span::new(0, 0),
        }));
        let mut by_id: HashMap<DefId, &IrT> = HashMap::new();
        by_id.insert(id, ir_type);

        let s = schema_for(&Type::Partial(Box::new(Type::Struct(id))), &by_id);
        assert_eq!(s["type"], "object");
        assert_eq!(s["additionalProperties"], false);
        assert!(s.get("required").is_none());

        let title_states = s["properties"]["title"]["oneOf"].as_array().unwrap();
        assert_eq!(title_states[0]["properties"]["tag"], json!({"const": "complete"}));
        assert_eq!(title_states[0]["properties"]["value"], json!({"type": "string"}));
        assert_eq!(title_states[1]["properties"]["tag"], json!({"const": "streaming"}));

        let ready_states = s["properties"]["ready"]["oneOf"].as_array().unwrap();
        assert_eq!(ready_states[0]["properties"]["value"], json!({"type": "boolean"}));
    }

    /// A type brought in from another file is described as the type it
    /// is: lowering gives it an id in the same table a type of this file
    /// has. It used to be an object of any shape wherever it stood
    /// (readiness item 665). Only a type the table does not hold is still
    /// that.
    #[test]
    fn an_imported_type_is_described_as_its_declaration() {
        let span = Span::new(0, 0);
        let field = |name: &str, ty: Type| IrField { name: name.into(), ty, refinement: None, label: None, json_key: None, span };
        let genre: &'static IrT = Box::leak(Box::new(IrT {
            id: DefId(50),
            name: "Genre".into(),
            fields: Vec::new(),
            variants: vec![
                corvid_ir::IrEnumVariant { name: "Fiction".into(), fields: Vec::new(), status: None, span },
                corvid_ir::IrEnumVariant { name: "Poetry".into(), fields: Vec::new(), status: None, span },
            ],
            span,
        }));
        let shelf: &'static IrT = Box::leak(Box::new(IrT {
            id: DefId(51),
            name: "Shelf".into(),
            // Inside its own file the choice is a type of that file.
            fields: vec![field("genre", Type::Struct(DefId(50))), field("label", Type::String)],
            variants: Vec::new(),
            span,
        }));
        let by_id: HashMap<DefId, &IrT> = HashMap::from([(genre.id, genre), (shelf.id, shelf)]);
        let imported = |id: u32, name: &str| {
            Type::ImportedStruct(corvid_types::types::ImportedStructType { module_path: "kinds.cor".into(), def_id: DefId(id), name: name.into() })
        };
        let wrap: [fn(Type) -> Type; 5] = [
            |ty| ty,
            |ty| Type::Option(Box::new(ty)),
            |ty| Type::List(Box::new(ty)),
            |ty| Type::Result(Box::new(ty), Box::new(Type::String)),
            |ty| Type::Partial(Box::new(ty)),
        ];
        for (id, name) in [(50, "Genre"), (51, "Shelf")] {
            for wrap in wrap {
                assert_eq!(schema_for(&wrap(imported(id, name)), &by_id), schema_for(&wrap(Type::Struct(DefId(id))), &by_id), "{name}");
            }
        }
        // Under another name in the importing file, it is still asked for
        // by the name it is declared with.
        let renamed = schema_for(&imported(50, "Kind"), &by_id);
        assert_eq!(schema::plain_choice_names(&renamed), Some(vec!["Fiction", "Poetry"]));
        assert_eq!(schema::sum_type_name(&renamed), Some("Genre"));

        let unknown = schema_for(&imported(99, "External"), &by_id);
        assert_eq!(unknown, json!({ "type": "object" }));
    }
}

/// `schema`, saying the name its value was declared with, for a reader
/// (a model) that is shown the schema and nothing else. A schema that
/// already describes itself is left as it is.
fn named(mut schema: serde_json::Value, name: &str) -> serde_json::Value {
    if let Some(object) = schema.as_object_mut() {
        object.entry("description").or_insert_with(|| json!(name));
    }
    schema
}
