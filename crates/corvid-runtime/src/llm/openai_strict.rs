//! A reply schema in the form OpenAI's strict structured outputs accept.
//!
//! Strict mode holds the model to the schema while it writes, but accepts
//! only a subset of JSON Schema: every property listed in `required`,
//! `additionalProperties: false` on every object, `anyOf` but not `oneOf`,
//! and no keywords such as `format`, `pattern`, `minItems` or `prefixItems`.
//! Corvid's schemas say more than that subset (an `Option` field may be
//! absent, a sum type is `oneOf`, an `Int` has `format: int64`), and a
//! schema outside it makes OpenAI refuse the request.
//!
//! So the schema is rewritten where the meaning survives: an optional
//! field becomes a required field that may be `null`, `oneOf` becomes
//! `anyOf` (Corvid's variants never overlap), a `const` becomes a
//! one-value `enum`, and keywords Corvid checks when it decodes the answer
//! (a 64-bit range, a decimal's pattern, a list's length) are left out.
//! Where it does not survive (a tuple's `prefixItems`, a map's value
//! schema), the schema is sent as it is with `strict: false`: the model
//! is shown the shape without being held to it. Either way Corvid decodes
//! the answer against the declared type, so the guarantee a program reads
//! is the same; strict mode only makes a refused answer rarer.

use serde_json::{json, Map, Value};

/// What OpenAI is sent for a reply schema.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct OpenAiSchema {
    pub schema: Value,
    pub strict: bool,
}

/// The schema OpenAI is sent for `schema`, which is already an object at
/// the top level ([`super::object_root::object_rooted`]).
pub(crate) fn for_openai(schema: &Value) -> OpenAiSchema {
    match strict(schema) {
        Some(schema) => OpenAiSchema { schema, strict: true },
        None => OpenAiSchema { schema: schema.clone(), strict: false },
    }
}

/// Keywords Corvid checks itself when it decodes the answer, so a schema
/// without them still means the same to a program.
const CHECKED_ON_DECODE: &[&str] = &[
    "format", "pattern", "minLength", "maxLength", "minimum", "maximum", "exclusiveMinimum",
    "exclusiveMaximum", "multipleOf", "minItems", "maxItems",
];

/// `schema` in strict mode's subset, or `None` when it cannot be said there.
fn strict(schema: &Value) -> Option<Value> {
    let object = schema.as_object()?;
    let mut out = Map::new();
    for (key, value) in object {
        match key.as_str() {
            key if CHECKED_ON_DECODE.contains(&key) => {}
            "type" | "description" | "title" | "enum" => {
                out.insert(key.to_string(), value.clone());
            }
            "const" => {
                out.insert("enum".into(), json!([value]));
                if let Some(kind) = json_type(value) {
                    out.entry("type").or_insert(json!(kind));
                }
            }
            "anyOf" | "oneOf" => {
                let choices = value.as_array()?.iter().map(strict).collect::<Option<Vec<_>>>()?;
                out.insert("anyOf".into(), Value::Array(choices));
            }
            "items" => {
                out.insert("items".into(), strict(value)?);
            }
            "properties" => {
                let required: Vec<&str> = object
                    .get("required")
                    .and_then(Value::as_array)
                    .map(|names| names.iter().filter_map(Value::as_str).collect())
                    .unwrap_or_default();
                let mut properties = Map::new();
                for (name, property) in value.as_object()? {
                    let property = strict(property)?;
                    let property = if required.contains(&name.as_str()) { property } else { may_be_null(property) };
                    properties.insert(name.clone(), property);
                }
                out.insert("required".into(), Value::Array(properties.keys().cloned().map(Value::String).collect()));
                out.insert("properties".into(), Value::Object(properties));
            }
            "required" => {}
            // Strict mode needs every object closed; a map's value schema
            // cannot be said there.
            "additionalProperties" if value == &json!(false) => {}
            _ => return None,
        }
    }
    let is_object = out.get("type") == Some(&json!("object"));
    if is_object {
        // An object with no properties at all is a map or a free-form
        // value, which strict mode cannot hold.
        if !out.contains_key("properties") {
            return None;
        }
        out.insert("additionalProperties".into(), json!(false));
    }
    if out.get("type") == Some(&json!("array")) && !out.contains_key("items") {
        return None;
    }
    Some(Value::Object(out))
}

/// `schema`, or `null`.
fn may_be_null(schema: Value) -> Value {
    match schema.get("type") {
        Some(Value::String(kind)) if !schema.as_object().is_some_and(|o| o.contains_key("enum")) => {
            let mut schema = schema.clone();
            schema["type"] = json!([kind, "null"]);
            schema
        }
        _ => json!({ "anyOf": [schema, { "type": "null" }] }),
    }
}

fn json_type(value: &Value) -> Option<&'static str> {
    Some(match value {
        Value::String(_) => "string",
        Value::Bool(_) => "boolean",
        Value::Number(number) if number.is_i64() || number.is_u64() => "integer",
        Value::Number(_) => "number",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_record_with_an_optional_field_and_an_int_is_held_strictly() {
        let schema = json!({
            "type": "object",
            "properties": {
                "stars": {"type": "integer", "format": "int64"},
                "note": {"type": ["string", "null"]},
                "tags": {"type": "array", "items": {"type": "string"}, "minItems": 1}
            },
            "required": ["stars", "tags"],
            "additionalProperties": false
        });
        let sent = for_openai(&schema);
        assert!(sent.strict);
        assert_eq!(sent.schema["required"], json!(["note", "stars", "tags"]));
        assert_eq!(sent.schema["properties"]["stars"], json!({"type": "integer"}));
        assert_eq!(sent.schema["properties"]["tags"], json!({"type": "array", "items": {"type": "string"}}));
        assert_eq!(sent.schema["additionalProperties"], json!(false));
    }

    #[test]
    fn an_optional_record_field_may_be_null() {
        let schema = json!({
            "type": "object",
            "properties": {"title": {"type": "string"}, "rating": {"type": "integer"}},
            "required": ["title"],
            "additionalProperties": false
        });
        let sent = for_openai(&schema);
        assert!(sent.strict);
        assert_eq!(sent.schema["properties"]["rating"]["type"], json!(["integer", "null"]));
    }

    #[test]
    fn a_choice_becomes_any_of_and_a_constant_an_enum() {
        let schema = json!({
            "type": "object",
            "properties": {"value": {"oneOf": [
                {"type": "object", "properties": {"tag": {"const": "ok"}, "ok": {"type": "integer"}}, "required": ["ok"], "additionalProperties": false},
                {"type": "object", "properties": {"tag": {"const": "err"}, "err": {"type": "string"}}, "required": ["err"], "additionalProperties": false}
            ]}},
            "required": ["value"],
            "additionalProperties": false
        });
        let sent = for_openai(&schema);
        assert!(sent.strict, "{}", sent.schema);
        let ok = &sent.schema["properties"]["value"]["anyOf"][0];
        assert_eq!(ok["properties"]["tag"], json!({"anyOf": [{"enum": ["ok"], "type": "string"}, {"type": "null"}]}));
        assert_eq!(ok["required"], json!(["ok", "tag"]));
    }

    /// The schemas Corvid's own builders write: a record of every common
    /// field kind and a `Result` are held strictly; a sum type with a
    /// payload, whose fields are a tuple, is not.
    #[test]
    fn the_schemas_corvid_writes_are_held_strictly_where_they_can_be() {
        use corvid_public_json::schema;
        let field = |name: &str, schema: Value, optional: bool| schema::RecordField { name: name.into(), schema, optional };
        let record = schema::record(vec![
            field("stars", schema::int(), false),
            field("note", schema::nullable(json!({"type": "string"})), true),
            field("tags", schema::list(json!({"type": "string"})), false),
            field("best", schema::nullable(schema::record(vec![field("x", schema::int(), false)])), true),
        ]);
        assert!(for_openai(&record).strict, "{}", for_openai(&record).schema);
        let result = super::super::object_root::object_rooted(&schema::result(schema::int(), json!({"type": "string"})));
        assert!(for_openai(&result).strict, "{}", for_openai(&result).schema);
        let sum = super::super::object_root::object_rooted(&schema::sum(vec![
            schema::variant("Tone", "Warm", vec![]),
            schema::variant("Tone", "Harsh", vec![json!({"type": "string"})]),
        ]));
        assert!(!for_openai(&sum).strict);
    }

    /// A shape strict mode cannot say is sent as it is, not strictly.
    #[test]
    fn a_tuple_or_a_map_is_sent_without_strict_mode() {
        for value in [
            json!({"type": "array", "prefixItems": [{"type": "string"}, {"type": "integer"}], "minItems": 2, "maxItems": 2}),
            json!({"type": "object", "additionalProperties": {"type": "integer"}}),
            json!({"not": {}}),
        ] {
            let schema = json!({"type": "object", "properties": {"value": value}, "required": ["value"], "additionalProperties": false});
            let sent = for_openai(&schema);
            assert!(!sent.strict, "{value}");
            assert_eq!(sent.schema, schema);
        }
    }
}
