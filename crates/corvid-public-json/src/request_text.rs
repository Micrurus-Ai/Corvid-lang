//! Request text as public JSON: a path segment or query value becomes
//! the JSON its type's public mapping reads, and the decoder does the
//! rest. So a `Decimal` in a query is read by the `Decimal` parser, a
//! plain variant by its name, and an `Int` refuses `7.5`, each exactly
//! as in a JSON body, with no second parser to drift.

use std::collections::HashMap;

use corvid_types::action_input::form_own_field;
use corvid_types::text_parameters::TextShape;
use serde_json::{json, Value as J};

use crate::decode::not_declared;
use crate::refusal_words::{holds_nul, Kind, Why};
use crate::refused_input::{Refused, Sent};
use crate::UnknownFields;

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
        TextShape::String if holds_nul(raw) => return Err(Why::NotA(Kind::TextWithoutNul)),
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
    fn text_with_a_nul_character_is_refused() {
        assert_eq!(request_text_json("ab\0cd", TextShape::String), Err(Why::NotA(Kind::TextWithoutNul)));
        assert_eq!(request_text_json("ab\u{1}cd", TextShape::String), Ok(json!("ab\u{1}cd")));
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

/// The text a refusal of a field's texts is about: for a repeated field
/// the first one that does not `read` as an item, which reading the list
/// stopped at, and for any other field the first one sent.
pub fn refused_text<'a>(given: &'a [String], repeated: bool, reads: impl Fn(&str) -> bool) -> Option<&'a str> {
    let refused = if repeated { given.iter().find(|text| !reads(text)) } else { None };
    refused.or(given.first()).map(String::as_str)
}

/// The refusal of each field of a posted form that nobody declared, by
/// name, up to [`crate::MOST_REFUSED`]: what a JSON body's undeclared key
/// is refused with, so a mistake is told however it was sent
/// (docs/proposals/one-input-says-one-thing.md). `owner` is what declares
/// the form's fields, a record or an action with one field for each of its
/// parameters, and `declares` whether it declares a name.
///
/// The fields a form carries for the server are let through
/// ([`corvid_types::action_input::FORM_OWN_FIELDS`]), and no other. With
/// [`UnknownFields::Ignore`] none is refused: a query's, since a link
/// gathers parameters nobody declared (`utm_source`) and the person who
/// follows it cannot take them out; and a verified delivery's, whose
/// provider adds fields without notice, as its JSON body's are not.
///
/// Both servers list these after every refused field the form declares:
/// the first refusal is what `detail` says and what a page starts at, and
/// a person can act on a field the form shows them, not on this one.
pub fn undeclared_fields(given: &HashMap<String, Vec<String>>, sent: Sent, unknown: UnknownFields, owner: &str, declares: impl Fn(&str) -> bool) -> Vec<Refused> {
    if unknown == UnknownFields::Ignore {
        return Vec::new();
    }
    let mut names: Vec<&str> = given.keys().map(String::as_str).filter(|name| !declares(name) && form_own_field(name).is_none()).collect();
    names.sort_unstable();
    names.truncate(crate::MOST_REFUSED);
    names.into_iter().map(|name| Refused::from_decoder(sent, &not_declared(name, owner, name))).collect()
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

    #[test]
    fn a_forms_undeclared_field_is_refused_as_a_json_bodys_key_is() {
        let given = |names: &[&str]| -> HashMap<String, Vec<String>> { names.iter().map(|name| (name.to_string(), vec!["hunter2".to_string()])).collect() };
        let sent = given(&["title", "extra", "a b", "corvid_csrf", "corvid_form", "corvid_back"]);
        for form in [Sent::Form, Sent::ActionForm] {
            let refused = undeclared_fields(&sent, form, UnknownFields::Reject, "Book", |name| name == "title");
            assert_eq!(refused.iter().map(Refused::place).collect::<Vec<_>>(), ["a b", "extra"], "by name, without the form's own fields");
            assert_eq!(refused[1].message(), "This is not a field of what is expected here.");
            assert_eq!(refused[1].rule(), "no field (`Book` declares no `extra`)");
            assert_eq!(refused[1].label(), "Extra");
            assert!(refused.iter().all(|one| !one.entry().to_string().contains("hunter2")), "what was typed is not said back");
        }
        assert_eq!(undeclared_fields(&sent, Sent::Query, UnknownFields::Ignore, "Book", |name| name == "title"), []);
        let many: Vec<String> = (0..crate::MOST_REFUSED * 2).map(|n| format!("f{n}")).collect();
        let many = given(&many.iter().map(String::as_str).collect::<Vec<_>>());
        assert_eq!(undeclared_fields(&many, Sent::Form, UnknownFields::Reject, "Book", |_| false).len(), crate::MOST_REFUSED);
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
