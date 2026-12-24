//! Request text as public JSON: a path segment or query value becomes
//! the JSON its type's public mapping reads, and the decoder does the
//! rest. So a `Decimal` in a query is read by the `Decimal` parser, a
//! plain variant by its name, and an `Int` refuses `7.5`, each exactly
//! as in a JSON body, with no second parser to drift.

use corvid_types::text_parameters::TextShape;
use serde_json::{json, Value as J};

use crate::refusal_words::{Kind, Why};

/// The public JSON for `raw` written as a value of `shape`, or why it
/// is not one ([`Why`]): what the person who typed it is told to write,
/// in the one sentence a JSON body's value of that type is told.
pub fn request_text_json(raw: &str, shape: TextShape) -> Result<J, Why> {
    Ok(match shape {
        // Digits with one optional sign, the `+` taken as a `Float`'s is:
        // no spaces, point or exponent.
        TextShape::Int => {
            let signed = crate::number_text::without_a_leading_plus(raw).ok_or_else(|| Why::not_a_whole_number(raw))?;
            let digits = signed.strip_prefix('-').unwrap_or(signed);
            if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
                return Err(Why::not_a_whole_number(raw));
            }
            J::from(signed.parse::<i64>().map_err(|_| Why::not_a_whole_number(raw))?)
        }
        TextShape::Float => match crate::number_text::float(raw) {
            crate::number_text::FloatText::Holds(value) => J::from(value),
            _ => return Err(Why::not_a_float(raw)),
        },
        TextShape::Bool => match raw {
            "true" => J::Bool(true),
            "false" => J::Bool(false),
            _ => return Err(Why::NotA(Kind::TrueOrFalse)),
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
    fn an_int_is_digits_with_an_optional_sign() {
        assert_eq!(request_text_json("42", TextShape::Int), Ok(json!(42)));
        assert_eq!(request_text_json("-7", TextShape::Int), Ok(json!(-7)));
        // One leading `+` is a sign, as for a `Float`.
        assert_eq!(request_text_json("+7", TextShape::Int), Ok(json!(7)));
        assert_eq!(request_text_json("+9223372036854775807", TextShape::Int), Ok(json!(i64::MAX)));
        assert_eq!(request_text_json("+7.0", TextShape::Int), Err(Why::NotA(Kind::WholeNumberWithoutAPoint)));
        for bad in ["++7", "+-7", "-+7", "+", " 7", "7.0", "1e3", "", "-", "seven"] {
            assert!(request_text_json(bad, TextShape::Int).is_err(), "`{bad}`");
        }
        let overflow = request_text_json("9223372036854775808", TextShape::Int).unwrap_err();
        assert_eq!(overflow, Why::NotA(Kind::WholeNumberInRange));
        assert_eq!(overflow.message(), "Write a whole number between -9223372036854775808 and 9223372036854775807.");
    }

    /// Refused text says why, as what the type holds and never as a
    /// sentence: the one writer words it, as it words a JSON body's value.
    #[test]
    fn refused_text_says_why_and_words_nothing() {
        assert_eq!(request_text_json("four", TextShape::Int), Err(Why::NotA(Kind::WholeNumber)));
        assert_eq!(request_text_json("", TextShape::Int), Err(Why::NotA(Kind::WholeNumber)));
        assert_eq!(request_text_json("8.0", TextShape::Int), Err(Why::NotA(Kind::WholeNumberWithoutAPoint)));
        assert_eq!(request_text_json("two", TextShape::Float), Err(Why::NotA(Kind::Number)));
        assert_eq!(request_text_json("yes", TextShape::Bool), Err(Why::NotA(Kind::TrueOrFalse)));
    }

    #[test]
    fn a_float_is_finite_and_a_bool_is_spelled_out() {
        assert_eq!(request_text_json("2.5", TextShape::Float), Ok(json!(2.5)));
        for bad in ["NaN", "inf", "-Infinity", "+inf", "++2.5", "two"] {
            assert!(request_text_json(bad, TextShape::Float).is_err(), "`{bad}`");
        }
        // A leading `+` is a number's sign, as in `parse_float`.
        assert_eq!(request_text_json("+2.5", TextShape::Float), Ok(json!(2.5)));
        assert_eq!(request_text_json("true", TextShape::Bool), Ok(J::Bool(true)));
        assert!(request_text_json("1", TextShape::Bool).is_err());
    }

    #[test]
    fn a_float_too_near_zero_or_too_large_is_told_so() {
        for near_zero in ["1e-500", "-1e-500", "2e-324"] {
            assert_eq!(request_text_json(near_zero, TextShape::Float), Err(Why::NotA(Kind::NumberNotNearZero)), "`{near_zero}`");
        }
        for large in ["1e400", "-1e400"] {
            assert_eq!(request_text_json(large, TextShape::Float), Err(Why::NotA(Kind::NumberInRange)), "`{large}`");
        }
        for (zero, held) in [("0", 0.0), ("0.0", 0.0), ("0e5", 0.0), ("1e-320", 1e-320), ("5e-324", f64::from_bits(1))] {
            assert_eq!(request_text_json(zero, TextShape::Float), Ok(json!(held)), "`{zero}`");
        }
        assert_eq!(request_text_json("-0.0", TextShape::Float).map(|json| json.as_f64().map(f64::is_sign_negative)), Ok(Some(true)));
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
/// value of it: nothing was sent under a required name ([`Why::Missing`]),
/// or a name that holds one value was given more than once
/// ([`Why::GivenMoreThanOnce`]).
pub fn field_texts<'a>(given: &'a [String], shape: corvid_types::text_parameters::QueryFieldShape) -> Result<FieldTexts<'a>, Why> {
    use corvid_types::text_parameters::QueryFieldShape;
    let once = || -> Result<Option<&'a str>, Why> {
        match given {
            [] => Ok(None),
            [one] => Ok(Some(one.as_str())),
            _ => Err(Why::GivenMoreThanOnce),
        }
    };
    Ok(match shape {
        QueryFieldShape::One(_) => FieldTexts::One(once()?.ok_or(Why::Missing)?),
        // Empty text is an optional field left empty: a form sends every
        // control it draws, a blank one as empty text, and a person who
        // leaves an optional field blank has given no value. So it is
        // `None`, as a field left out is, whatever the type: `note=` is no
        // note, and `count=` is no count rather than text that is not a
        // number.
        QueryFieldShape::Optional(_) => once()?.filter(|text| !text.is_empty()).map_or(FieldTexts::Absent, FieldTexts::One),
        QueryFieldShape::Repeated(_) => FieldTexts::Many(given),
    })
}

/// The message a field whose type no request text can carry is refused
/// with; the checker refuses such a declaration, so this is a backstop.
pub fn field_cannot_be_text(source: &str, name: &str) -> String {
    format!("{source} param `{name}` has a type a query string cannot carry")
}

#[cfg(test)]
mod field_texts_tests {
    use super::*;

    use corvid_types::text_parameters::{QueryFieldShape, TextShape};

    #[test]
    fn a_field_is_read_by_its_shape() {
        let one = vec!["7".to_string()];
        let two = vec!["a".to_string(), "b".to_string()];
        assert_eq!(field_texts(&one, QueryFieldShape::One(TextShape::Int)), Ok(FieldTexts::One("7")));
        assert_eq!(field_texts(&[], QueryFieldShape::One(TextShape::Int)), Err(Why::Missing));
        assert_eq!(field_texts(&[], QueryFieldShape::Optional(TextShape::Int)), Ok(FieldTexts::Absent));
        assert_eq!(field_texts(&two, QueryFieldShape::Optional(TextShape::String)), Err(Why::GivenMoreThanOnce));
        assert_eq!(field_texts(&two, QueryFieldShape::One(TextShape::String)), Err(Why::GivenMoreThanOnce));
        assert_eq!(field_texts(&two, QueryFieldShape::Repeated(TextShape::String)), Ok(FieldTexts::Many(&two)));
    }

    /// A browser sends a blank control as empty text: under an optional
    /// field that is no value, as a field left out is, whatever its type.
    /// A required text field keeps empty text as text.
    #[test]
    fn empty_text_under_an_optional_field_is_left_out() {
        let empty = vec![String::new()];
        for text in [TextShape::String, TextShape::Int, TextShape::Exact, TextShape::PlainVariant] {
            assert_eq!(field_texts(&empty, QueryFieldShape::Optional(text)), Ok(FieldTexts::Absent), "{text:?}");
        }
        assert_eq!(field_texts(&empty, QueryFieldShape::One(TextShape::String)), Ok(FieldTexts::One("")));
        let spaces = vec![" ".to_string()];
        assert_eq!(field_texts(&spaces, QueryFieldShape::Optional(TextShape::String)), Ok(FieldTexts::One(" ")));
    }
}
