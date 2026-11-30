//! A reply schema as a provider whose structured output needs an object
//! at the top level is sent it. OpenAI's strict JSON schema and
//! Anthropic's tool input both refuse any other root, so a prompt that
//! answers `Int`, `List<T>`, an option or a sum type is asked for
//! `{"value": ...}` and its answer is taken back out before anything
//! else sees it: traces, replay and decoding read the same value a model
//! with no such rule answers.

use serde_json::{json, Value};

/// The key the wrapped answer is held under.
const KEY: &str = "value";

/// Whether `schema` is already an object at the top level, with no
/// choice between shapes there.
fn is_object_root(schema: &Value) -> bool {
    schema.get("type").and_then(Value::as_str) == Some("object")
        && schema.get("anyOf").is_none()
        && schema.get("oneOf").is_none()
}

/// The schema such a provider is sent for `schema`.
pub(crate) fn object_rooted(schema: &Value) -> Value {
    if is_object_root(schema) {
        return schema.clone();
    }
    json!({
        "type": "object",
        "properties": { KEY: schema },
        "required": [KEY],
        "additionalProperties": false,
    })
}

/// The answer to `schema` within what such a provider answered: the
/// answer itself when the schema was sent as it is, else its `value`.
pub(crate) fn answer_within(schema: &Value, answered: Value) -> Result<Value, String> {
    if is_object_root(schema) {
        return Ok(answered);
    }
    match answered {
        Value::Object(mut object) if object.len() == 1 => {
            object.remove(KEY).ok_or_else(|| format!("the answer has no `{KEY}`"))
        }
        other => Err(format!("the answer is not `{{\"{KEY}\": ...}}`: {other}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_object_schema_is_sent_as_it_is_and_others_are_wrapped() {
        let record = json!({"type": "object", "properties": {"a": {"type": "integer"}}, "required": ["a"], "additionalProperties": false});
        assert_eq!(object_rooted(&record), record);
        assert_eq!(answer_within(&record, json!({"a": 1})).unwrap(), json!({"a": 1}));
        for schema in [
            json!({"type": "integer"}),
            json!({"type": "array", "items": {"type": "string"}}),
            json!({"anyOf": [{"type": "object"}, {"type": "null"}]}),
            json!({"type": "object", "anyOf": [{"properties": {}}]}),
        ] {
            let sent = object_rooted(&schema);
            assert_eq!(sent["type"], "object");
            assert_eq!(sent["properties"]["value"], schema);
            assert_eq!(answer_within(&schema, json!({"value": [1, 2]})).unwrap(), json!([1, 2]));
            assert!(answer_within(&schema, json!([1, 2])).is_err());
            assert!(answer_within(&schema, json!({"value": 1, "other": 2})).is_err());
        }
    }
}
