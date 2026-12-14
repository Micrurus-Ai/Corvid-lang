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
//!
//! A tuple, which strict mode cannot say, is asked for as an object with a
//! required `item_0`, `item_1`, ... per position, so strict mode holds its
//! length and each position's type; [`answer_from_openai`] turns each back
//! into an array before anything else reads the answer. A sum type's
//! variant carries its fields as such a tuple, so this holds every variant
//! to its fields (live check, 2026-12-01: a non-strict model gave `Harsh`,
//! one field, three). A variant with no fields leaves its always-empty
//! `fields` out. Where the meaning still does not survive (a map's value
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

/// The key a tuple's position `index` is asked for under.
fn position(index: usize) -> String {
    format!("item_{index}")
}

/// Whether `schema` is an array that can only be empty, as a variant with
/// no fields carries.
fn always_empty(schema: &Value) -> bool {
    schema.get("type") == Some(&json!("array"))
        && schema.get("maxItems") == Some(&json!(0))
        && schema.get("items").is_none()
        && schema.get("prefixItems").is_none()
}

/// `schema` in strict mode's subset, or `None` when it cannot be said there.
fn strict(schema: &Value) -> Option<Value> {
    let object = schema.as_object()?;
    // A tuple: an object with a required key per position.
    if let Some(items) = object.get("prefixItems").and_then(Value::as_array) {
        if items.is_empty() {
            return None;
        }
        let mut properties = Map::new();
        for (index, item) in items.iter().enumerate() {
            properties.insert(position(index), strict(item)?);
        }
        let required: Vec<Value> = properties.keys().cloned().map(Value::String).collect();
        return Some(json!({ "type": "object", "properties": properties, "required": required, "additionalProperties": false }));
    }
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
                    // An optional array that can only be empty says nothing
                    // a closed object without it does not.
                    if always_empty(property) && !required.contains(&name.as_str()) {
                        continue;
                    }
                    // An optional property with one fixed value (a
                    // variant's `tag` and `type`) is asked for outright.
                    // Offered as "the value or null", a live model wrote
                    // `"tag": null`, which is not absent and is refused
                    // when the answer is decoded (live check, 2026-12-14).
                    let fixed = property.get("const").is_some();
                    let property = strict(property)?;
                    let property = if fixed || required.contains(&name.as_str()) { property } else { may_be_null(property) };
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

/// The answer to `schema`, a prompt's reply schema, within what OpenAI (or
/// a provider speaking its API) answered: each tuple asked for as an
/// object turned back into an array, then the root's wrapper taken off.
/// Traces, replay and decoding read the same value any other provider
/// answers.
pub(crate) fn answer_from_openai(schema: &Value, answered: Value) -> Result<Value, String> {
    let restored = restore_tuples(&super::object_root::object_rooted(schema), answered);
    super::object_root::answer_within(schema, restored)
}

/// `answer` with each tuple position `schema` describes, if answered as an
/// object of `item_N` keys, turned back into an array. Anything else is
/// left as it is, so an answer to a schema sent without strict mode passes
/// through unchanged.
fn restore_tuples(schema: &Value, answer: Value) -> Value {
    if let Some(items) = schema.get("prefixItems").and_then(Value::as_array) {
        return match answer {
            Value::Object(mut object) if (0..items.len()).all(|index| object.contains_key(&position(index))) && object.len() == items.len() => {
                Value::Array(
                    items.iter().enumerate().map(|(index, item)| restore_tuples(item, object.remove(&position(index)).unwrap_or(Value::Null))).collect(),
                )
            }
            Value::Array(values) => Value::Array(values.into_iter().zip(items.iter().chain(std::iter::repeat(&Value::Null))).map(|(value, item)| restore_tuples(item, value)).collect()),
            other => other,
        };
    }
    if let Some(choices) = schema.get("anyOf").or_else(|| schema.get("oneOf")).and_then(Value::as_array) {
        return match choices.iter().find(|choice| fits(choice, &answer)) {
            Some(choice) => restore_tuples(choice, answer),
            None => answer,
        };
    }
    match answer {
        Value::Object(object) => match schema.get("properties").and_then(Value::as_object) {
            Some(properties) => Value::Object(
                object.into_iter().map(|(key, value)| {
                    let value = match properties.get(&key) {
                        Some(property) => restore_tuples(property, value),
                        None => value,
                    };
                    (key, value)
                }).collect(),
            ),
            None => Value::Object(object),
        },
        Value::Array(values) => match schema.get("items") {
            Some(item) => Value::Array(values.into_iter().map(|value| restore_tuples(item, value)).collect()),
            None => Value::Array(values),
        },
        other => other,
    }
}

/// Whether `answer` is the one of a choice's shapes that `choice` is: its
/// kind of JSON value, and each fixed property (a variant's name) as
/// answered.
fn fits(choice: &Value, answer: &Value) -> bool {
    let kind_fits = match choice.get("type").and_then(Value::as_str) {
        Some("object") => answer.is_object(),
        Some("array") => answer.is_array(),
        Some("null") => answer.is_null(),
        Some("string") => answer.is_string(),
        Some("boolean") => answer.is_boolean(),
        Some("integer") | Some("number") => answer.is_number(),
        _ => true,
    };
    let fixed_fit = choice.get("properties").and_then(Value::as_object).is_none_or(|properties| {
        properties.iter().all(|(name, property)| match (property.get("const"), answer.get(name)) {
            (Some(fixed), Some(given)) if !given.is_null() => fixed == given,
            _ => true,
        })
    });
    kind_fits && fixed_fit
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
        // An optional property with one fixed value is asked for outright,
        // never as "the value or null": a live model answered `"tag": null`,
        // which is refused when the answer is decoded (2026-12-14).
        assert_eq!(ok["properties"]["tag"], json!({"enum": ["ok"], "type": "string"}));
        assert_eq!(ok["required"], json!(["ok", "tag"]));
    }

    /// The schemas Corvid's own builders write, a record of every common
    /// field kind, a `Result` and a sum type with a payload, are held
    /// strictly.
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
        let sent = for_openai(&sum);
        assert!(sent.strict, "a sum type is held strictly now: {}", sent.schema);
    }

    /// A variant's fields, a tuple, are asked for as an object strict mode
    /// holds, and the answer is turned back into the array Corvid reads.
    #[test]
    fn a_variants_fields_are_held_strictly_and_read_back_as_an_array() {
        use corvid_public_json::schema;
        let sum = schema::sum(vec![
            schema::variant("Tone", "Warm", vec![]),
            schema::variant("Tone", "Harsh", vec![json!({"type": "string"})]),
        ]);
        let sent = for_openai(&super::super::object_root::object_rooted(&sum));
        assert!(sent.strict, "{}", sent.schema);
        let harsh = &sent.schema["properties"]["value"]["anyOf"][1];
        assert_eq!(harsh["properties"]["fields"]["required"], json!(["item_0"]));
        assert_eq!(harsh["properties"]["fields"]["additionalProperties"], json!(false));
        let warm = &sent.schema["properties"]["value"]["anyOf"][0];
        assert!(warm["properties"].get("fields").is_none(), "a variant with no fields asks for none: {warm}");

        let answered = json!({"value": {"tag": "variant", "type": "Tone", "variant": "Harsh", "fields": {"item_0": "late"}}});
        assert_eq!(answer_from_openai(&sum, answered).unwrap(), json!({"tag": "variant", "type": "Tone", "variant": "Harsh", "fields": ["late"]}));
        let warm = json!({"value": {"tag": "variant", "type": "Tone", "variant": "Warm"}});
        assert_eq!(answer_from_openai(&sum, warm).unwrap(), json!({"tag": "variant", "type": "Tone", "variant": "Warm"}));
        // An answer to a schema sent without strict mode passes through.
        let plain = json!({"value": {"tag": "variant", "type": "Tone", "variant": "Harsh", "fields": ["late"]}});
        assert_eq!(answer_from_openai(&sum, plain).unwrap()["fields"], json!(["late"]));
    }

    /// A pair-map's `[key, value]` pairs are tuples too.
    #[test]
    fn a_pair_maps_pairs_are_held_strictly_and_read_back() {
        let pairs = json!({"type": "array", "items": {"type": "array", "prefixItems": [{"type": "integer"}, {"type": "string"}], "minItems": 2, "maxItems": 2}});
        let sent = for_openai(&super::super::object_root::object_rooted(&pairs));
        assert!(sent.strict, "{}", sent.schema);
        let answered = json!({"value": [{"item_0": 1, "item_1": "one"}, {"item_0": 2, "item_1": "two"}]});
        assert_eq!(answer_from_openai(&pairs, answered).unwrap(), json!([[1, "one"], [2, "two"]]));
    }

    /// A shape strict mode cannot say is sent as it is, not strictly.
    #[test]
    fn a_map_is_sent_without_strict_mode() {
        for value in [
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
