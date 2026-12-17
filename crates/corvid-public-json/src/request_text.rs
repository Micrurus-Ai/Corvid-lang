//! Request text as public JSON: a path segment or query value becomes
//! the JSON its type's public mapping reads, and the decoder does the
//! rest. So a `Decimal` in a query is read by the `Decimal` parser, a
//! plain variant by its name, and an `Int` refuses `7.5`, each exactly
//! as in a JSON body, with no second parser to drift.

use corvid_types::text_parameters::TextShape;
use serde_json::{json, Value as J};

/// The public JSON for `raw` written as a value of `shape`, or why it
/// is not one, as "`raw` is not ...", in words the person who typed it
/// knows ("a whole number"), never a type's name: a form shows it under
/// the field and a command prints it.
pub fn request_text_json(raw: &str, shape: TextShape) -> Result<J, String> {
    let not = |what: &str| format!("`{raw}` is not {what}");
    Ok(match shape {
        // Digits with an optional minus: no `+`, spaces, point or exponent.
        TextShape::Int => {
            let digits = raw.strip_prefix('-').unwrap_or(raw);
            if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
                return Err(not("a whole number"));
            }
            J::from(raw.parse::<i64>().map_err(|_| not("a whole number this program can hold"))?)
        }
        TextShape::Float => {
            let value = raw.parse::<f64>().ok().filter(|f| f.is_finite() && !raw.starts_with('+'));
            J::from(value.ok_or_else(|| not("a number"))?)
        }
        TextShape::Bool => match raw {
            "true" => J::Bool(true),
            "false" => J::Bool(false),
            _ => return Err(not("`true` or `false`")),
        },
        TextShape::String | TextShape::Exact => J::String(raw.to_string()),
        // The decoder checks the name against the type's variants.
        TextShape::PlainVariant => json!({ "variant": raw, "fields": [] }),
    })
}

/// The request text for one value's public JSON: the reverse of
/// [`request_text_json`], which a connector uses to write a query
/// parameter exactly as a route reads one in. `None` for JSON that is
/// not one piece of request text (an object with fields, a list).
pub fn json_request_text(json: &J) -> Option<String> {
    Some(match json {
        J::String(text) => text.clone(),
        J::Number(number) => number.to_string(),
        J::Bool(flag) => flag.to_string(),
        // A plain variant: the variant's name.
        J::Object(object) => {
            let fields_empty = object.get("fields").map_or(true, |f| f.as_array().is_some_and(Vec::is_empty));
            match object.get("variant") {
                Some(J::String(name)) if fields_empty => name.clone(),
                _ => return None,
            }
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writing_then_reading_request_text_gives_back_the_json() {
        let cases = [
            (json!(42), TextShape::Int),
            (json!(-2.5), TextShape::Float),
            (json!(true), TextShape::Bool),
            (json!("19.90"), TextShape::Exact),
            (json!({ "variant": "Open", "fields": [] }), TextShape::PlainVariant),
        ];
        for (json, shape) in cases {
            let text = json_request_text(&json).unwrap_or_else(|| panic!("{json} is request text"));
            assert_eq!(request_text_json(&text, shape), Ok(json.clone()), "{text}");
        }
        assert_eq!(json_request_text(&json!({ "variant": "Done", "fields": [3] })), None, "a variant with fields");
        assert_eq!(json_request_text(&json!([1])), None);
    }

    #[test]
    fn an_int_is_digits_with_an_optional_minus() {
        assert_eq!(request_text_json("42", TextShape::Int), Ok(json!(42)));
        assert_eq!(request_text_json("-7", TextShape::Int), Ok(json!(-7)));
        for bad in ["+7", " 7", "7.0", "1e3", "", "-", "seven"] {
            assert!(request_text_json(bad, TextShape::Int).is_err(), "`{bad}`");
        }
        let overflow = request_text_json("9223372036854775808", TextShape::Int).unwrap_err();
        assert_eq!(overflow, "`9223372036854775808` is not a whole number this program can hold");
    }

    /// A refused value is said in words the person who typed it knows,
    /// never a type's name: they see it under a form's field and in a
    /// command's error.
    #[test]
    fn a_refused_value_is_said_without_a_types_name() {
        assert_eq!(request_text_json("four", TextShape::Int), Err("`four` is not a whole number".to_string()));
        assert_eq!(request_text_json("two", TextShape::Float), Err("`two` is not a number".to_string()));
        assert_eq!(request_text_json("yes", TextShape::Bool), Err("`yes` is not `true` or `false`".to_string()));
    }

    #[test]
    fn a_float_is_finite_and_a_bool_is_spelled_out() {
        assert_eq!(request_text_json("2.5", TextShape::Float), Ok(json!(2.5)));
        for bad in ["NaN", "inf", "+2.5", "two"] {
            assert!(request_text_json(bad, TextShape::Float).is_err(), "`{bad}`");
        }
        assert_eq!(request_text_json("true", TextShape::Bool), Ok(J::Bool(true)));
        assert!(request_text_json("1", TextShape::Bool).is_err());
    }

    #[test]
    fn exact_text_and_variants_pass_to_the_decoder_as_written() {
        assert_eq!(request_text_json("19.90", TextShape::Exact), Ok(json!("19.90")));
        assert_eq!(
            request_text_json("Open", TextShape::PlainVariant),
            Ok(json!({ "variant": "Open", "fields": [] }))
        );
    }
}

/// What a query field or form field was given, read by its shape: a text
/// type is required once, an `Option` of one may be left out, and a `List`
/// of one repeats the name. `corvid serve`, `corvid act` and a built
/// server's route runner read every named field through this one rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldTexts<'a> {
    /// The one value of a required or optional field.
    One(&'a str),
    /// An optional field left out.
    Absent,
    /// Every value of a repeated field, in order.
    Many(&'a [String]),
}

/// The values `given` under a field of `shape`, or why they are not a
/// value of it, worded for the field `name` of the request part `source`
/// (`query`, `form`, ...).
pub fn field_texts<'a>(
    given: &'a [String],
    shape: corvid_types::text_parameters::QueryFieldShape,
    source: &str,
    name: &str,
) -> Result<FieldTexts<'a>, String> {
    use corvid_types::text_parameters::QueryFieldShape;
    let once = || -> Result<Option<&'a str>, String> {
        match given {
            [] => Ok(None),
            [one] => Ok(Some(one.as_str())),
            _ => Err(format!("{source} param `{name}` is given {} times, but holds one value", given.len())),
        }
    };
    Ok(match shape {
        QueryFieldShape::One(_) => FieldTexts::One(once()?.ok_or_else(|| format!("missing {source} param `{name}`"))?),
        QueryFieldShape::Optional(_) => once()?.map_or(FieldTexts::Absent, FieldTexts::One),
        QueryFieldShape::Repeated(_) => FieldTexts::Many(given),
    })
}

/// The message a field value that is not of its type is refused with:
/// "query param `status`: `late` is not a whole number".
pub fn field_text_refused(source: &str, name: &str, problem: &str) -> String {
    format!("{source} param `{name}`: {problem}")
}

/// Why a value read from request text was refused, from the decoder's
/// located error: the text as it was sent when one text is at fault
/// ("`12` is not a number between 1 and 10"), or what the decoder
/// measured when the whole list is ("a list of 3 items is not a list of
/// 1 to 2 items"). A field left empty is called that ("an empty value is
/// not text of 1 to 80 characters"), where two backticks would say
/// nothing to the person who left it blank. `corvid serve` and a built
/// server's route runner both word a refused query, form or path field
/// by it.
pub fn decoded_text_refused(raw: Option<&str>, error: &crate::JsonDecodeError) -> String {
    match raw {
        Some("") => format!("an empty value is not {}", error.expected),
        Some(raw) => format!("`{raw}` is not {}", error.expected),
        None => format!("{} is not {}", error.found, error.expected),
    }
}

/// The `refused` entry for field `name` of request text from `source`
/// (`form`, `query`), refused with `sentence`, one of the sentences
/// this module words ([`field_texts`], [`field_text_refused`]): the same
/// `{path, message, found, rule}` a refused JSON value has, so a refusal
/// reads alike however the value was sent. `raw` is the text sent, when
/// one was; `rule` what refused it (the field's rule, or its type).
pub fn refused_text_entry(source: &str, name: &str, sentence: &str, raw: Option<&str>, rule: &str) -> J {
    if sentence == format!("missing {source} param `{name}`") {
        return json!({ "path": name, "message": "is required", "found": "nothing", "rule": rule });
    }
    let prefix = format!("{source} param `{name}`: ");
    let message = sentence.strip_prefix(&prefix).unwrap_or(sentence);
    json!({ "path": name, "message": message, "found": raw.unwrap_or("nothing"), "rule": rule })
}

/// The `refused` entry for field `name` whose value a `where` rule refused,
/// `error` being the rule's refusal and `raw` the one text sent (`None`
/// for a list, which the rule measures as a whole). What was found is that
/// text, or what the rule measured: "a list of 3 items", never one item.
pub fn refused_rule_entry(source: &str, name: &str, sentence: &str, raw: Option<&str>, error: &crate::JsonDecodeError) -> J {
    let rule = error.rule.as_deref().unwrap_or(&error.expected);
    refused_text_entry(source, name, sentence, Some(raw.unwrap_or(&error.found)), rule)
}

/// The message a field whose type no request text can carry is refused
/// with; the checker refuses such a declaration, so this is a backstop.
pub fn field_cannot_be_text(source: &str, name: &str) -> String {
    format!("{source} param `{name}` has a type a query string cannot carry")
}

#[cfg(test)]
mod field_texts_tests {
    use super::*;

    #[test]
    fn a_refused_text_is_worded_for_the_person_who_sent_it() {
        let error = |expected: &str, found: &str| crate::JsonDecodeError::new("customer", expected, found);
        let names = error("text of 1 to 80 characters", r#""""#);
        assert_eq!(decoded_text_refused(Some(""), &names), "an empty value is not text of 1 to 80 characters");
        assert_eq!(decoded_text_refused(Some("12"), &error("a number between 1 and 10", "12")), "`12` is not a number between 1 and 10");
        assert_eq!(
            decoded_text_refused(None, &error("a list of 1 to 2 items", "a list of 3 items")),
            "a list of 3 items is not a list of 1 to 2 items"
        );
        assert_eq!(
            field_text_refused("form", "customer", &decoded_text_refused(Some(""), &names)),
            "form param `customer`: an empty value is not text of 1 to 80 characters"
        );
    }
    use corvid_types::text_parameters::{QueryFieldShape, TextShape};

    #[test]
    fn a_field_is_read_by_its_shape() {
        let one = vec!["7".to_string()];
        let two = vec!["a".to_string(), "b".to_string()];
        assert_eq!(field_texts(&one, QueryFieldShape::One(TextShape::Int), "query", "id"), Ok(FieldTexts::One("7")));
        assert_eq!(field_texts(&[], QueryFieldShape::One(TextShape::Int), "query", "id"), Err("missing query param `id`".into()));
        assert_eq!(field_texts(&[], QueryFieldShape::Optional(TextShape::Int), "query", "id"), Ok(FieldTexts::Absent));
        assert_eq!(
            field_texts(&two, QueryFieldShape::Optional(TextShape::String), "query", "tag"),
            Err("query param `tag` is given 2 times, but holds one value".into())
        );
        assert_eq!(field_texts(&two, QueryFieldShape::Repeated(TextShape::String), "query", "tag"), Ok(FieldTexts::Many(&two)));
    }
}

#[cfg(test)]
mod refused_entry_tests {
    use super::*;

    /// A list refused as a whole is found as what the rule measured, never
    /// as its first item; one text is found as it was sent.
    #[test]
    fn a_list_refused_as_a_whole_is_found_as_measured() {
        let list = crate::JsonDecodeError::new("tags", "a list of 1 to 2 items", "a list of 3 items").by_rule("len_between(1, 2)");
        let entry = refused_rule_entry("form", "tags", "form param `tags`: a list of 3 items is not a list of 1 to 2 items", None, &list);
        assert_eq!(entry["found"], "a list of 3 items");
        assert_eq!(entry["rule"], "len_between(1, 2)");
        let one = crate::JsonDecodeError::new("quantity", "a number between 1 and 10", "12").by_rule("between(1, 10)");
        let entry = refused_rule_entry("form", "quantity", "form param `quantity`: `12` is not a number between 1 and 10", Some("12"), &one);
        assert_eq!((entry["found"].as_str(), entry["message"].as_str()), (Some("12"), Some("`12` is not a number between 1 and 10")));
    }
}
