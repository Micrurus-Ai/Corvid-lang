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

/// The line that follows a typed prompt's own words for a local model, so
/// the model's probabilities agree with the constraint and its answer is
/// better, not only valid. The driver counts it against the model's
/// context, and the runtime sends it; both call this.
pub fn shape_instruction(schema: &Value) -> String {
    format!("\n\nAnswer with JSON of this shape: {schema}")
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
        Value::Object(object) if names_integer(object.get("type")) => whole_numbers_of_64_bits(schema),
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

/// Every integer Corvid reads is an `Int`, a whole number of 64 bits, which
/// its schema names `format: int64`. The grammar enforces the range itself,
/// so a model cannot write digits past it, inside any narrower range the
/// schema states. Another integer format is refused.
///
/// llguidance 1.9 reads every bound, and every integer `const` or `enum`
/// value, as an `f64`, and builds the range from it as an `i64`, negating
/// the lower end. `i64::MAX` comes back exact (2^63 saturates to it), but
/// nothing below `LOWEST_EXACT_BOUND` can be said: it rounds to `i64::MIN`,
/// whose negation overflows. So a model writes `Int`s from there up; the
/// 1,024 lowest are refused while generating, never written wrong. A stated
/// bound an `f64` would round is refused by name, so a range is never
/// widened. `an_int_is_held_to_64_bits` pins both ends.
fn whole_numbers_of_64_bits(schema: &mut Value) -> Result<(), String> {
    let Value::Object(object) = schema else { return Ok(()) };
    if let Some(format) = object.remove("format") {
        if format != "int64" {
            let format = format.as_str().map_or_else(|| format.to_string(), str::to_string);
            return Err(format!("its answer holds an integer of the `{format}` format, which cannot be enforced exactly while generating"));
        }
    }
    for bound in ["exclusiveMinimum", "exclusiveMaximum"] {
        if object.contains_key(bound) {
            return Err(format!("its answer holds an integer with an `{bound}`, which cannot be enforced exactly while generating"));
        }
    }
    for (bound, widest) in [("minimum", LOWEST_EXACT_BOUND), ("maximum", i64::MAX)] {
        let value = match object.get(bound) {
            None => widest,
            Some(stated) => {
                let stated = stated
                    .as_i64()
                    .ok_or_else(|| format!("its answer holds an integer whose `{bound}` is not a whole number of 64 bits"))?;
                if stated as f64 as i64 != stated {
                    return Err(format!("its answer holds an integer whose `{bound}` {stated} cannot be enforced exactly while generating"));
                }
                if bound == "minimum" { stated.max(LOWEST_EXACT_BOUND) } else { stated }
            }
        };
        object.insert(bound.to_string(), json!(value));
    }
    Ok(())
}

/// The lowest `Int` llguidance can enforce: -(2^63 - 1024), the `f64` next
/// above -2^63. Widening to `i64::MIN` is on the roadmap.
const LOWEST_EXACT_BOUND: i64 = i64::MIN + 1024;

/// Whether a schema's `type` is `integer`, alone or with `null`, as an
/// `Option<Int>` writes it.
fn names_integer(kind: Option<&Value>) -> bool {
    match kind {
        Some(Value::String(kind)) => kind == "integer",
        Some(Value::Array(kinds)) => kinds.iter().any(|kind| kind == "integer"),
        _ => false,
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
    /// and near misses it does not. Keys come in sorted order, as Corvid's
    /// JSON always writes them (vendor/llguidance/CORVID.md).
    #[test]
    fn each_shape_allows_its_values_and_nothing_else() {
        let record = constraint(json!({
            "type": "object",
            "properties": {"summary": {"type": "string"}, "stars": {"type": "integer"}, "note": {"type": ["string", "null"]}},
            "required": ["summary", "stars", "note"],
            "additionalProperties": false
        }));
        assert!(record.accepts(r#"{"note":null,"stars":4,"summary":"Good"}"#));
        assert!(record.accepts(r#"{"note":"fine","stars":-4,"summary":"Good"}"#));
        assert!(!record.accepts(r#"{"note":null,"stars":4.5,"summary":"Good"}"#), "an Int has no fraction");
        assert!(!record.accepts(r#"{"stars":4,"summary":"Good"}"#), "a field is missing");
        assert!(!record.accepts(r#"{"extra":1,"note":null,"stars":4,"summary":"Good"}"#), "no other field");
        assert!(!record.accepts(r#"{"note":null,"stars":"4","summary":"Good"}"#));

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
        assert!(result.accepts(r#"{"ok":3,"tag":"ok"}"#) && result.accepts(r#"{"err":"no","tag":"err"}"#));
        assert!(!result.accepts(r#"{"ok":"no","tag":"ok"}"#), "each branch keeps its own shape");
        assert!(!result.accepts(r#"{"ok":3,"tag":"maybe"}"#));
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
        let narrower = json!({"type": "integer", "format": "int32"});
        let reason = OutputConstraint::new(&narrower).unwrap_err();
        assert!(reason.contains("`int32`"), "{reason}");
    }

    /// An `Int` is held to 64 bits by the grammar, so a model cannot write
    /// a number Corvid would refuse to decode, alone or as an option.
    #[test]
    fn an_int_is_held_to_64_bits() {
        for schema in [json!({"type": "integer", "format": "int64"}), json!({"type": ["integer", "null"], "format": "int64"})] {
            let int = constraint(schema);
            assert!(int.accepts("9223372036854775807") && int.accepts("0"));
            assert!(!int.accepts("9223372036854775808"), "one past the largest is refused");
            assert!(!int.accepts("-9223372036854775809"));
            assert!(int.accepts("-9223372036854774784") && int.accepts("9223372036854775000"));
            assert!(!int.accepts("-9223372036854774785"), "below what llguidance can say, refused, not written wrong");
            assert!(!int.accepts("1.5"), "an Int is whole");
        }
        let stated = constraint(json!({"type": "integer", "minimum": 1, "maximum": 5}));
        assert!(stated.accepts("5") && !stated.accepts("6") && !stated.accepts("0"), "a stated range is kept");
        let rounded = json!({"type": "integer", "maximum": 9007199254740995_i64});
        let reason = OutputConstraint::new(&rounded).unwrap_err();
        assert!(reason.contains("9007199254740995"), "a bound an f64 would round is refused: {reason}");
        assert!(constraint(json!({"type": ["integer", "null"], "format": "int64"})).accepts("null"));
    }
}
