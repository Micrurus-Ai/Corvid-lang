//! The JSON Schema shape of each construct in the public mapping.
//!
//! Two generators describe the public form: the published OpenAPI
//! document, which names declared types as `$ref` components, and the
//! schema a prompt shows a model, which writes every type inline. They
//! differ only in how a child type is written, so the shape of each
//! construct (a nullable value, a `Result`, a sum type's variant, a
//! record, a list, a map) lives here once and both call it with the
//! children they built. A change to the public mapping changes both.
//!
//! Each function matches what [`crate::decode`] accepts: an `Option`
//! field may be absent, a `Result`'s and a variant's `tag` is optional
//! but checked when present, and a variant's `fields` is an array of
//! exactly its payload.

use serde_json::{json, Map, Value};

/// An `Int`: a whole number of 64 bits, as OpenAPI's `int64` format
/// names it, so a reader knows a larger one is refused.
pub fn int() -> Value {
    json!({ "type": "integer", "format": "int64" })
}

/// Allow `null` alongside `schema`: added to a simple `type`, otherwise
/// the schema and `null` as alternatives.
pub fn nullable(schema: Value) -> Value {
    match schema.get("type") {
        Some(Value::String(kind)) => {
            let mut schema = schema.clone();
            schema["type"] = json!([kind, "null"]);
            schema
        }
        _ => json!({ "anyOf": [schema, { "type": "null" }] }),
    }
}

/// `Result<T, E>`: `{"tag": "ok", "ok": T}` or `{"tag": "err", "err": E}`.
pub fn result(ok: Value, err: Value) -> Value {
    json!({ "oneOf": [result_case("ok", ok), result_case("err", err)] })
}

/// One case of a `Result`, `"ok"` or `"err"`: `{"tag": case, case: value}`.
/// A server answers an `Ok` with the first and a returned `Err` with the
/// second, each under its own status.
pub fn result_case(case: &str, value: Value) -> Value {
    json!({
        "type": "object",
        "properties": { "tag": { "const": case }, case: value },
        "required": [case],
        "additionalProperties": false
    })
}

/// One variant of the sum type `type_name`, carrying `payload` in order.
pub fn variant(type_name: &str, variant_name: &str, payload: Vec<Value>) -> Value {
    let count = payload.len();
    let mut fields = json!({ "type": "array", "minItems": count, "maxItems": count });
    let mut required = vec!["variant"];
    if count > 0 {
        fields["prefixItems"] = Value::Array(payload);
        required.push("fields");
    }
    json!({
        "type": "object",
        "required": required,
        "properties": {
            "tag": { "const": "variant" },
            "type": { "const": type_name },
            "variant": { "const": variant_name },
            "fields": fields
        }
    })
}

/// A sum type as an answer writes it: exactly one of its variants, each
/// the object.
pub fn sum(variants: Vec<Value>) -> Value {
    json!({ "oneOf": variants })
}

/// A sum type as a request may send it: what [`crate::decode`] reads.
/// For a choice whose options all carry no data that is the option's
/// name, written first because it is the common form (what a form, a
/// person and a model write), and then the object for each option, which
/// is still read. A choice with any option that carries data has the one
/// form, the object, so its description is [`sum`]'s.
///
/// An answer writes the object alone ([`sum`]), so the two descriptions
/// of a plain choice differ. `schema_and_decoder` holds each to the
/// decoder and the encoder.
pub fn sum_sent(variants: Vec<Value>) -> Value {
    let answered = sum(variants);
    let Some(names) = plain_choice_names(&answered) else { return answered };
    let name = json!({ "type": "string", "enum": names });
    let Value::Object(mut answered) = answered else { unreachable!("`sum` writes an object") };
    let Some(Value::Array(objects)) = answered.remove("oneOf") else { unreachable!("`sum` writes `oneOf`") };
    json!({ "oneOf": std::iter::once(name).chain(objects).collect::<Vec<_>>() })
}

/// The option names of a plain choice, in order, when `schema` is a
/// [`sum`] whose every [`variant`] carries no data; `None` for any other
/// schema. Such a choice is the one the decoder (`is_plain_choice`)
/// reads from an option's name alone, so whoever writes an example from a
/// schema can write the name. It reads back what `variant` writes, and a
/// test holds that the two agree with the reader.
pub fn plain_choice_names(schema: &Value) -> Option<Vec<&str>> {
    let variants = schema.get("oneOf")?.as_array()?;
    if variants.is_empty() {
        return None;
    }
    variants
        .iter()
        .map(|one| {
            let properties = one.get("properties")?;
            let is_variant = properties.pointer("/tag/const")?.as_str()? == "variant";
            let no_data = properties.pointer("/fields/maxItems")?.as_u64()? == 0;
            properties.pointer("/variant/const")?.as_str().filter(|_| is_variant && no_data)
        })
        .collect()
}

/// The type's name when `schema` is a [`sum`] whose every [`variant`]
/// names the same type; `None` for any other schema. It reads back the
/// name `variant` writes, so whoever holds only a schema (a recorded
/// model call, for one) can say which type it is.
pub fn sum_type_name(schema: &Value) -> Option<&str> {
    let mut names = schema.get("oneOf")?.as_array()?.iter().map(|one| one.pointer("/properties/type/const").and_then(Value::as_str));
    let first = names.next()??;
    names.all(|name| name == Some(first)).then_some(first)
}

/// One field of a record: its name, its schema, and whether it may be
/// left out (an `Option` field).
pub struct RecordField {
    pub name: String,
    pub schema: Value,
    pub optional: bool,
}

/// A record: an object with exactly its fields, each required unless it
/// is an `Option`.
pub fn record(fields: Vec<RecordField>) -> Value {
    let mut properties = Map::new();
    let mut required = Vec::new();
    for field in fields {
        if !field.optional {
            required.push(Value::String(field.name.clone()));
        }
        properties.insert(field.name, field.schema);
    }
    let mut schema = Map::new();
    schema.insert("type".into(), json!("object"));
    schema.insert("properties".into(), Value::Object(properties));
    if !required.is_empty() {
        schema.insert("required".into(), Value::Array(required));
    }
    schema.insert("additionalProperties".into(), json!(false));
    Value::Object(schema)
}

/// `List<T>`.
pub fn list(item: Value) -> Value {
    json!({ "type": "array", "items": item })
}

/// `Map<String, V>`: an object of values.
pub fn text_keyed_map(value: Value) -> Value {
    json!({ "type": "object", "additionalProperties": value })
}

/// `Map<K, V>` with any other key: an array of `[key, value]` pairs.
pub fn pair_map(key: Value, value: Value) -> Value {
    json!({
        "type": "array",
        "items": {
            "type": "array",
            "prefixItems": [key, value],
            "minItems": 2,
            "maxItems": 2
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_simple_type_becomes_nullable_in_place_and_a_composite_as_an_alternative() {
        assert_eq!(nullable(json!({"type": "integer"})), json!({"type": ["integer", "null"]}));
        let reference = json!({"$ref": "#/components/schemas/Card"});
        assert_eq!(nullable(reference.clone()), json!({"anyOf": [reference, {"type": "null"}]}));
    }

    #[test]
    fn a_variant_without_payload_does_not_require_fields() {
        let none = variant("Status", "Open", vec![]);
        assert_eq!(none["required"], json!(["variant"]));
        assert_eq!(none["properties"]["fields"], json!({"type": "array", "minItems": 0, "maxItems": 0}));
        let some = variant("Status", "Closed", vec![json!({"type": "string"})]);
        assert_eq!(some["required"], json!(["variant", "fields"]));
        assert_eq!(some["properties"]["fields"]["prefixItems"], json!([{"type": "string"}]));
    }

    /// A schema is a plain choice exactly when the reader takes the type
    /// from a name alone: the two are asked about the same types.
    #[test]
    fn a_schema_is_a_plain_choice_exactly_when_the_reader_takes_a_name() {
        use corvid_ast::Span;
        use corvid_ir::{IrEnumVariant, IrField, IrType};
        use corvid_resolve::DefId;
        use corvid_types::Type;
        let span = Span::new(0, 0);
        let option = |name: &str, data: bool| IrEnumVariant {
            name: name.into(),
            fields: if data { vec![IrField { name: "to".into(), ty: Type::Int, refinement: None, json_key: None, label: None, span }] } else { vec![] },
            status: None, span,
        };
        let choice = |variants: Vec<IrEnumVariant>| IrType { id: DefId(1), name: "Course".into(), fields: vec![], variants, span };
        let schema_of = |ty: &IrType| {
            sum(ty.variants.iter().map(|v| variant(&ty.name, &v.name, v.fields.iter().map(|_| int()).collect())).collect())
        };
        let plain = choice(vec![option("Starter", false), option("Main", false)]);
        let mixed = choice(vec![option("Starter", false), option("Main", true)]);
        for ty in [&plain, &mixed] {
            let schema = schema_of(ty);
            assert_eq!(plain_choice_names(&schema).is_some(), crate::decode::is_plain_choice(ty), "{schema}");
        }
        assert_eq!(plain_choice_names(&schema_of(&plain)), Some(vec!["Starter", "Main"]));
        // No other shape is one: a `Result`, a record, text.
        for other in [result(int(), int()), record(vec![]), json!({"type": "string"}), json!({"oneOf": []})] {
            assert_eq!(plain_choice_names(&other), None, "{other}");
        }
    }

    /// A sum type's schema says the type's name, read back from what
    /// `variant` writes; no other shape names one.
    #[test]
    fn a_sum_types_schema_names_its_type() {
        let course = sum(vec![variant("Course", "Starter", vec![]), variant("Course", "Main", vec![int()])]);
        assert_eq!(sum_type_name(&course), Some("Course"));
        let mixed = sum(vec![variant("Course", "Starter", vec![]), variant("Dish", "Soup", vec![])]);
        for other in [mixed, result(int(), int()), record(vec![]), json!({"type": "string"}), json!({"oneOf": []})] {
            assert_eq!(sum_type_name(&other), None, "{other}");
        }
    }

    #[test]
    fn an_option_field_is_not_required() {
        let schema = record(vec![
            RecordField { name: "title".into(), schema: json!({"type": "string"}), optional: false },
            RecordField { name: "note".into(), schema: json!({"type": ["string", "null"]}), optional: true },
        ]);
        assert_eq!(schema["required"], json!(["title"]));
        assert_eq!(schema["additionalProperties"], json!(false));
    }
}
