//! The order a request's schema properties are written in.
//!
//! A provider that holds a model to a schema while it writes has it write
//! an object's properties in the order the schema lists them. Corvid's JSON
//! objects keep their keys in alphabetical order, so a sum type's variant
//! was sent as `fields`, `tag`, `type`, `variant`: the model had to write a
//! variant's contents before saying which variant it was writing. Asked to
//! plan a goal or move a card, OpenAI's models began the contents of `Add`
//! and were then held to it (live check, 2026-12-15: `gpt-4o-mini` chose
//! the right variant for 2 messages of 5 this way, and 5 of 5 with the
//! name first).
//!
//! So a request is written with every property that can hold only one
//! value (a variant's `tag`, `type` and `variant`, a `Result`'s `tag`)
//! ahead of an object's other properties. The model says what it is
//! writing, then writes it. Nothing else about the request changes: the
//! same keys and values, and an answer is read the same way.

use serde::ser::{Serialize, SerializeMap, SerializeSeq, Serializer};
use serde_json::Value;

/// `value`, a request body, written with each object's one-valued
/// properties first.
pub(crate) struct NameBeforeContents<'a>(pub &'a Value);

impl Serialize for NameBeforeContents<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        Written { value: self.0, lists_properties: false }.serialize(serializer)
    }
}

impl std::fmt::Display for NameBeforeContents<'_> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&serde_json::to_string(self).map_err(|_| std::fmt::Error)?)
    }
}

/// A value on its way out, and whether it is a schema's `properties`: the
/// one object whose order a model writes in.
struct Written<'a> {
    value: &'a Value,
    lists_properties: bool,
}

/// Whether a property with this schema can hold only one value.
fn holds_one_value(schema: &Value) -> bool {
    schema.get("const").is_some() || schema.get("enum").and_then(Value::as_array).is_some_and(|values| values.len() == 1)
}

impl Serialize for Written<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self.value {
            Value::Object(object) => {
                let mut map = serializer.serialize_map(Some(object.len()))?;
                let mut write = |key: &String, value: &Value| {
                    // Inside `properties` each value is a property's schema,
                    // even one whose name is `properties`.
                    let lists_properties = !self.lists_properties && key == "properties";
                    map.serialize_entry(key, &Written { value, lists_properties })
                };
                if self.lists_properties {
                    for (key, value) in object.iter().filter(|(_, schema)| holds_one_value(schema)) {
                        write(key, value)?;
                    }
                    for (key, value) in object.iter().filter(|(_, schema)| !holds_one_value(schema)) {
                        write(key, value)?;
                    }
                } else {
                    for (key, value) in object {
                        write(key, value)?;
                    }
                }
                map.end()
            }
            Value::Array(values) => {
                let mut sequence = serializer.serialize_seq(Some(values.len()))?;
                for value in values {
                    sequence.serialize_element(&Written { value, lists_properties: false })?;
                }
                sequence.end()
            }
            other => other.serialize(serializer),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// The order `names` are first written in as keys.
    fn keys_written(text: &str, names: &[&str]) -> Vec<String> {
        let mut found: Vec<(usize, String)> = names.iter().map(|name| (text.find(&format!("\"{name}\":")).unwrap_or_else(|| panic!("`{name}` is not written in {text}")), name.to_string())).collect();
        found.sort();
        found.into_iter().map(|(_, name)| name).collect()
    }

    /// A sum type as Corvid's own builders write it and OpenAI is sent it:
    /// the model writes which variant it is before the variant's fields.
    #[test]
    fn a_variant_is_named_before_its_fields() {
        use corvid_public_json::schema;
        let step = schema::sum(vec![
            schema::variant("Step", "Plan", vec![json!({"type": "string"})]),
            schema::variant("Step", "Add", vec![schema::record(vec![schema::RecordField { name: "title".into(), schema: json!({"type": "string"}), optional: false }])]),
        ]);
        let sent = crate::llm::openai_strict::for_openai(&crate::llm::object_root::object_rooted(&step));
        assert!(sent.strict);
        let plan = &sent.schema["properties"]["value"]["anyOf"][0];
        // Corvid's JSON keeps keys in alphabetical order: contents first.
        assert_eq!(serde_json::to_string(plan).unwrap().find("\"fields\":").map(|at| at < serde_json::to_string(plan).unwrap().find("\"variant\":").unwrap()), Some(true));
        let written = NameBeforeContents(plan).to_string();
        assert_eq!(keys_written(&written, &["tag", "type", "variant", "fields"]), ["tag", "type", "variant", "fields"], "{written}");
    }

    /// A `Result` says `ok` or `err` before the value.
    #[test]
    fn a_result_says_which_it_is_before_its_value() {
        let ok = json!({"type": "object", "properties": {"ok": {"type": "integer"}, "tag": {"const": "ok"}}, "required": ["ok"]});
        assert_eq!(keys_written(&NameBeforeContents(&ok).to_string(), &["tag", "ok"]), ["tag", "ok"]);
    }

    /// Only the order changes: what is written reads back as the same value,
    /// and a property named `properties` is a property like any other.
    #[test]
    fn only_the_order_changes() {
        let body = json!({
            "model": "m",
            "messages": [{"role": "user", "content": "hi"}],
            "response_format": {"json_schema": {"schema": {
                "type": "object",
                "properties": {
                    "alpha": {"type": "string"},
                    "kind": {"enum": ["only"], "type": "string"},
                    "properties": {"type": "object", "properties": {"b": {"type": "integer"}, "z": {"const": 1}}},
                    "shade": {"enum": ["light", "dark"], "type": "string"}
                }
            }}}
        });
        let written = NameBeforeContents(&body).to_string();
        assert_eq!(serde_json::from_str::<Value>(&written).unwrap(), body);
        // A choice of several values is contents, not a name.
        assert_eq!(keys_written(&written, &["kind", "alpha", "shade"]), ["kind", "alpha", "shade"]);
        assert_eq!(keys_written(&written, &["z", "b"]), ["z", "b"]);
    }
}
