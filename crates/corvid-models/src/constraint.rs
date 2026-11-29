//! Generation constrained to a declared type: a prompt's output schema,
//! the JSON Schema `corvid_public_json` builds from the type and hosted
//! providers receive, compiled with llguidance into a grammar that says,
//! at each step, which tokens keep the answer a valid prefix of a value of
//! the type. A schema it cannot enforce exactly is refused, never left
//! unconstrained.

use llguidance::api::TopLevelGrammar;
use llguidance::{Matcher, ParserFactory};
use serde_json::{json, Map, Value};
use toktrie::TokEnv;

/// A declared type's JSON form, ready to constrain generation.
#[derive(Debug, Clone)]
pub struct OutputConstraint {
    schema: Value,
}

impl OutputConstraint {
    /// The constraint for `schema`, or why it cannot be enforced exactly.
    pub fn new(schema: &Value) -> Result<Self, String> {
        let mut schema = schema.clone();
        exclusive_branches(&mut schema)?;
        exact_strings(&mut schema)?;
        let Value::Object(object) = &mut schema else {
            return Err("an output schema is an object".to_string());
        };
        // The compact JSON form, as the public JSON writes it; anything the
        // compiler cannot enforce is an error, never skipped.
        object.insert(
            "x-guidance".to_string(),
            json!({ "item_separator": ",", "key_separator": ":", "whitespace_flexible": false, "lenient": false }),
        );
        let constraint = OutputConstraint { schema };
        // Compiling checks every keyword, whatever the tokenizer.
        constraint.matcher(&toktrie::ApproximateTokEnv::single_byte_env())?;
        Ok(constraint)
    }

    /// A matcher over `tokens`: what is allowed next, and whether a value
    /// is complete.
    pub fn matcher(&self, tokens: &TokEnv) -> Result<Matcher, String> {
        let factory = ParserFactory::new_simple(tokens).map_err(|error| error.to_string())?;
        let grammar = TopLevelGrammar::from_json_schema(self.schema.clone());
        let parser = factory.create_parser(grammar).map_err(|error| cannot_enforce(&error.to_string()))?;
        let matcher = Matcher::new(Ok(parser));
        if let Some(error) = matcher.get_error() {
            return Err(cannot_enforce(&error));
        }
        Ok(matcher)
    }
}

impl OutputConstraint {
    /// Whether `text`, whole, is a value the constraint allows: fed a byte
    /// at a time, each allowed, ending where a value is complete.
    pub fn accepts(&self, text: &str) -> bool {
        let Ok(mut matcher) = self.matcher(&toktrie::ApproximateTokEnv::single_byte_env()) else { return false };
        let bytes: Vec<u32> = text.bytes().map(u32::from).collect();
        matches!(matcher.try_consume_tokens(&bytes), Ok(consumed) if consumed == bytes.len())
            && matcher.is_accepting().unwrap_or(false)
    }
}

fn cannot_enforce(reason: &str) -> String {
    format!("its answer's shape cannot be enforced while generating: {reason}")
}

/// A string the schema gives a `pattern` is held to the pattern, which is
/// its exact rule (`Decimal`, `Duration`, `Currency`, `Bytes`); its
/// `format` and `contentEncoding` only name it. A format with no pattern is
/// enforced only where the grammar's rule is Corvid's own: `date-time` is
/// RFC 3339, which an `Instant` reads. Any other is refused, never skipped.
fn exact_strings(schema: &mut Value) -> Result<(), String> {
    const SAME_AS_CORVID: [&str; 1] = ["date-time"];
    match schema {
        Value::Object(object) => {
            if object.contains_key("pattern") {
                object.remove("format");
                object.remove("contentEncoding");
            } else if let Some(format) = object.get("format").and_then(Value::as_str) {
                if !SAME_AS_CORVID.contains(&format) {
                    return Err(format!("its answer holds text of the `{format}` format, which cannot be enforced exactly while generating"));
                }
            }
            for value in object.values_mut() {
                exact_strings(value)?;
            }
            Ok(())
        }
        Value::Array(items) => items.iter_mut().try_for_each(exact_strings),
        _ => Ok(()),
    }
}

/// `oneOf` asks for exactly one branch, which the grammar can only say as
/// `anyOf`. That is the same when no value fits two branches, which holds
/// for every sum type Corvid writes: its branches differ in the `const` of
/// a property every branch requires (`tag`, or `variant`). Any other
/// `oneOf` is refused.
fn exclusive_branches(schema: &mut Value) -> Result<(), String> {
    match schema {
        Value::Object(object) => {
            if let Some(Value::Array(branches)) = object.get("oneOf") {
                if !told_apart(branches) {
                    return Err(
                        "its answer is one of several shapes that a value could match more than one of".to_string()
                    );
                }
                let branches = object.remove("oneOf").expect("present");
                object.insert("anyOf".to_string(), branches);
            }
            for value in object.values_mut() {
                exclusive_branches(value)?;
            }
            Ok(())
        }
        Value::Array(items) => items.iter_mut().try_for_each(exclusive_branches),
        _ => Ok(()),
    }
}

/// Whether no value can fit two of `branches`: some property each requires
/// has a different `const` in every branch, or each pair of branches has
/// one requiring a property the other forbids (`Result` writes `ok` and
/// `err` this way, with no other property allowed).
fn told_apart(branches: &[Value]) -> bool {
    tagged(branches) || pairwise_forbidden(branches)
}

fn pairwise_forbidden(branches: &[Value]) -> bool {
    let required = |branch: &Value| -> Vec<String> {
        branch.get("required").and_then(Value::as_array).map(|r| r.iter().filter_map(Value::as_str).map(str::to_string).collect()).unwrap_or_default()
    };
    let forbids = |branch: &Value, key: &str| {
        branch.get("additionalProperties") == Some(&Value::Bool(false))
            && !branch.get("properties").and_then(Value::as_object).is_some_and(|p| p.contains_key(key))
    };
    let excludes = |a: &Value, b: &Value| required(a).iter().any(|key| forbids(b, key));
    branches.len() >= 2
        && branches.iter().enumerate().all(|(i, a)| {
            branches[i + 1..].iter().all(|b| excludes(a, b) || excludes(b, a))
        })
}

fn tagged(branches: &[Value]) -> bool {
    let tags = |branch: &Value| -> Map<String, Value> {
        let required: Vec<&str> =
            branch.get("required").and_then(Value::as_array).map(|r| r.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
        branch
            .get("properties")
            .and_then(Value::as_object)
            .map(|properties| {
                properties
                    .iter()
                    .filter(|(name, _)| required.contains(&name.as_str()))
                    .filter_map(|(name, property)| property.get("const").map(|value| (name.clone(), value.clone())))
                    .collect()
            })
            .unwrap_or_default()
    };
    let all: Vec<Map<String, Value>> = branches.iter().map(tags).collect();
    let Some(first) = all.first() else { return false };
    first.keys().any(|key| {
        let values: Vec<&Value> = all.iter().filter_map(|tags| tags.get(key)).collect();
        values.len() == all.len() && values.iter().enumerate().all(|(i, a)| values[i + 1..].iter().all(|b| a != b))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn constraint(schema: Value) -> OutputConstraint {
        OutputConstraint::new(&schema).unwrap_or_else(|e| panic!("{schema}: {e}"))
    }

    /// The shapes `corvid_public_json` writes, each with values it allows
    /// and near misses it does not.
    #[test]
    fn each_shape_allows_its_values_and_nothing_else() {
        let record = constraint(json!({
            "type": "object",
            "properties": {"summary": {"type": "string"}, "stars": {"type": "integer"}, "note": {"type": ["string", "null"]}},
            "required": ["summary", "stars", "note"],
            "additionalProperties": false
        }));
        assert!(record.accepts(r#"{"summary":"Good","stars":4,"note":null}"#));
        assert!(record.accepts(r#"{"summary":"Good","stars":-4,"note":"fine"}"#));
        assert!(!record.accepts(r#"{"summary":"Good","stars":4.5,"note":null}"#), "an Int has no fraction");
        assert!(!record.accepts(r#"{"summary":"Good","stars":4}"#), "a field is missing");
        assert!(!record.accepts(r#"{"summary":"Good","stars":4,"note":null,"extra":1}"#), "no other field");
        assert!(!record.accepts(r#"{"summary":"Good","stars":"4","note":null}"#));

        let list = constraint(json!({"type": "array", "items": {"type": "boolean"}}));
        assert!(list.accepts("[]") && list.accepts("[true,false]"));
        assert!(!list.accepts("[true,1]"));

        let decimal = constraint(json!({"type": "string", "format": "decimal", "pattern": "^[+-]?[0-9]+(\\.[0-9]+)?$"}));
        assert!(decimal.accepts(r#""12.50""#) && decimal.accepts(r#""-3""#));
        assert!(!decimal.accepts(r#""12.""#) && !decimal.accepts(r#""ten""#), "the pattern is enforced");

        let duration = constraint(json!({"type": "string", "format": "duration",
            "pattern": "^[+-]?PT([0-9]+H([0-9]+M)?([0-9]+(\\.[0-9]{1,9})?S)?|[0-9]+M([0-9]+(\\.[0-9]{1,9})?S)?|[0-9]+(\\.[0-9]{1,9})?S)$"}));
        assert!(duration.accepts(r#""PT1H30M""#) && !duration.accepts(r#""P1D""#), "a Duration has no calendar units");
        let bytes = constraint(json!({"type": "string", "contentEncoding": "base64url", "pattern": "^[A-Za-z0-9_-]*={0,2}$"}));
        assert!(bytes.accepts(r#""3q2-7w""#) && !bytes.accepts(r#""3q2+7w""#));

        let map = constraint(json!({"type": "object", "additionalProperties": {"type": "number"}}));
        assert!(map.accepts(r#"{"a":1.5,"b":2}"#) && !map.accepts(r#"{"a":"x"}"#));
    }

    /// A sum type's branches differ in a required `const`, so `oneOf` is
    /// enforced exactly, as `Result` and variants are written.
    #[test]
    fn a_sum_type_allows_exactly_its_variants() {
        let result = constraint(json!({"oneOf": [
            {"type": "object", "properties": {"tag": {"const": "ok"}, "ok": {"type": "integer"}}, "required": ["tag", "ok"], "additionalProperties": false},
            {"type": "object", "properties": {"tag": {"const": "err"}, "err": {"type": "string"}}, "required": ["tag", "err"], "additionalProperties": false}
        ]}));
        assert!(result.accepts(r#"{"tag":"ok","ok":3}"#) && result.accepts(r#"{"tag":"err","err":"no"}"#));
        assert!(!result.accepts(r#"{"tag":"ok","ok":"no"}"#), "each branch keeps its own shape");
        assert!(!result.accepts(r#"{"tag":"maybe","ok":3}"#));
    }

    #[test]
    fn what_cannot_be_enforced_exactly_is_refused() {
        let overlapping = json!({"oneOf": [{"type": "integer"}, {"type": "number"}]});
        let reason = OutputConstraint::new(&overlapping).unwrap_err();
        assert!(reason.contains("more than one"), "{reason}");
        let unknown = json!({"type": "string", "format": "email"});
        let reason = OutputConstraint::new(&unknown).unwrap_err();
        assert!(reason.contains("`email`"), "a format Corvid does not read the same way is refused: {reason}");
        let instant = constraint(json!({"type": "string", "format": "date-time"}));
        assert!(instant.accepts(r#""2026-07-11T08:30:00Z""#) && !instant.accepts(r#""yesterday""#));
    }
}
