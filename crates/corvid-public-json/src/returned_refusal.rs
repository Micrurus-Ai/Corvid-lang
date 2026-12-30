//! What a caller is told when an action, or a route that answers `json`,
//! returns a refusal: `Err(Refused)` or `Err(List<Refused>)`, the value
//! `Type.field.check(value)` gives for a value its field's rule refuses
//! (`docs/proposals/ask-a-rule-before-storing.md`).
//!
//! The program asked the rule and chose to answer the caller, so the
//! answer is the one a refused input gets: `400`, with an entry for each
//! refused value, written by the one writer of refusals
//! ([`RefusedInput`]). A page draws the form again from it, and an
//! assistant corrects its call from it, as each does for its own input.
//!
//! `corvid serve` and a built server both answer from here, reading the
//! returned value in its public JSON, which both write with one encoder.
//!
//! A check names the field whose rule was asked, by its Corvid name. The
//! person sees the field they filled in: the one of that name in the
//! request's own input ([`InputField`]), under its label and its JSON key.

use serde_json::Value;

use crate::refused_input::{error_code, Refused, RefusedInput, Sent, WhichRules, Why};
use crate::request_names::path_in_request_text;

/// One field of a request's input, as its form and its JSON body call it:
/// what a returned refusal of the field `name` is said about. A built
/// server carries these in its route table.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct InputField {
    /// The field's Corvid name.
    pub name: String,
    /// Its key in the public JSON, which is its control's name on a form.
    pub key: String,
    /// What a page calls it: its `shown as`, or the label made from its
    /// name.
    pub label: String,
    /// Whether it holds a `Decimal`, which is text in JSON: a check shows
    /// one as the number it is, `12.50`, and the answer gives it back as it
    /// is sent, `"12.50"`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub amount: bool,
}

impl InputField {
    /// `field` as a request's input has it.
    pub fn of(field: &corvid_ir::IrField) -> Self {
        Self { name: field.name.clone(), key: field.key().to_string(), label: field.shown_label(), amount: *field.ty.ruled().ungrounded() == corvid_types::Type::Decimal }
    }
}

/// The refusal a returned `Err` is answered with, when it is one:
/// `answer` is the returned value's public JSON, `{"tag": "err", "err":
/// ...}`, its error a `Refused` or a list of them, and `sent` is how the
/// request's input was sent and `input` its fields. Each entry names the
/// refused field as its `path`, by its key and label in `input` when the
/// input has a field of that name, and carries the rule, the sentence and what was found, as the
/// check gave them. `None` when `answer` is not a returned `Err`.
///
/// A list with nothing in it names no field: the request is refused as a
/// whole.
pub fn of_answer(answer: &Value, sent: Sent, input: &[InputField]) -> Option<RefusedInput> {
    if answer.get("tag").and_then(Value::as_str) != Some("err") {
        return None;
    }
    let error = answer.get("err")?;
    let refused: Vec<Refused> = match error {
        Value::Array(every) => every.iter().filter_map(|one| entry(one, sent, input)).collect(),
        one => entry(one, sent, input).into_iter().collect(),
    };
    let code = error_code(sent, WhichRules::BuiltIn);
    Some(RefusedInput::new(code, refused).unwrap_or_else(|| RefusedInput::whole(code, Why::NotAccepted.message())))
}

/// One `Refused` in its public JSON, as one refused value.
fn entry(refused: &Value, sent: Sent, input: &[InputField]) -> Option<Refused> {
    let text = |key: &str| refused.get(key).and_then(Value::as_str);
    let name = text("field")?;
    let asked = input.iter().find(|field| field.name == name);
    // A flag is the field's Corvid name; any other caller sent its key.
    let path = asked.filter(|_| sent != Sent::Flag).map_or_else(|| name.to_string(), |field| path_in_request_text(&field.key));
    let found = text("found")?;
    let refused = Refused::returned(sent, path, text("rule")?, text("message")?, found).shown_as(asked.map(|field| field.label.as_str()));
    Some(if asked.is_some_and(|field| field.amount) && corvid_decimal::Decimal::parse(found).is_ok() { refused.of_value(Value::from(found)) } else { refused })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn refused(field: &str, rule: &str, message: &str, found: &str) -> Value {
        json!({ "field": field, "rule": rule, "message": message, "found": found })
    }

    #[test]
    fn a_returned_refusal_is_one_entry_naming_the_field() {
        let answer = json!({ "tag": "err", "err": refused("name", "len_between(2, 60)", "Write text of 2 to 60 characters.", "\"A\"") });
        let body = of_answer(&answer, Sent::ActionParameter, &[]).unwrap().to_json();
        assert_eq!(body["error"], "invalid_input");
        assert_eq!(body["detail"], "`name`: Write text of 2 to 60 characters.");
        // Beside the list, the first entry's own, as for any refused input.
        assert_eq!((&body["path"], &body["rule"], &body["message"]), (&json!("name"), &json!("len_between(2, 60)"), &json!("Write text of 2 to 60 characters.")));
        assert_eq!(
            body["refused"],
            json!([{
                "path": "name",
                "in": "body",
                "label": "Name",
                "message": "Write text of 2 to 60 characters.",
                "found": "\"A\"",
                "rule": "len_between(2, 60)",
                "missing": false,
                "value": "A",
            }])
        );
    }

    #[test]
    fn a_returned_list_names_every_field_in_order() {
        let answer = json!({ "tag": "err", "err": [
            refused("name", "not_blank", "Write text that is not blank.", "\" \""),
            refused("points", "between(1, 9)", "Write a number between 1 and 9.", "30"),
        ] });
        let input = of_answer(&answer, Sent::ActionParameter, &[]).unwrap();
        let paths: Vec<&str> = input.refused().iter().map(|one| one.path.as_str()).collect();
        assert_eq!(paths, ["name", "points"]);
        assert_eq!(input.detail(), "`name`: Write text that is not blank. (1 more value was refused.)");
        assert_eq!(input.to_json()["refused"][1]["value"], json!(30));
    }

    /// The person reads the name on the form they sent, and a page finds
    /// the control by its key, whichever type's rule the program asked. A
    /// field the input does not have is named as the check names it.
    #[test]
    fn a_refused_field_is_named_as_the_requests_input_names_it() {
        let input = [
            InputField { name: "title".into(), key: "title".into(), label: "Book title".into(), amount: false },
            InputField { name: "captcha".into(), key: "cf-turnstile-response".into(), label: "Are you a person?".into(), amount: false },
        ];
        let answer = json!({ "tag": "err", "err": [refused("title", "r", "m", "1"), refused("captcha", "r", "m", "1"), refused("shelf_mark", "r", "m", "1")] });
        let body = of_answer(&answer, Sent::Form, &input).unwrap().to_json();
        let named: Vec<_> = body["refused"].as_array().unwrap().iter().map(|one| (one["path"].clone(), one["label"].clone())).collect();
        assert_eq!(
            named,
            [
                (json!("title"), json!("Book title")),
                (json!("[\"cf-turnstile-response\"]"), json!("Are you a person?")),
                (json!("shelf_mark"), json!("Shelf mark")),
            ]
        );
    }

    /// An amount is text in JSON, so that none of its digits is lost, and a
    /// refused one is given back so. As the number a check shows, `12.0`
    /// came back as a number and `12.50` not at all.
    #[test]
    fn a_refused_amount_is_given_back_as_the_text_it_was_sent_as() {
        let input = [InputField { name: "amount".into(), key: "amount".into(), label: "Amount".into(), amount: true }];
        let value = |found: &str, input: &[InputField]| of_answer(&json!({ "tag": "err", "err": refused("amount", "r", "m", found) }), Sent::ActionParameter, input).unwrap().to_json()["refused"][0].get("value").cloned();
        for sent in ["12.0", "12.50", "0.5", "100000.000000000000000001"] {
            assert_eq!(value(sent, &input), Some(json!(sent)), "{sent}");
        }
        // Text the program put there is no amount, and a number of another
        // kind of field is a number.
        assert_eq!(value("\"none\"", &input), Some(json!("none")));
        assert_eq!(value("30", &[]), Some(json!(30)));
    }

    /// What was found is shown as JSON only when it is JSON written just
    /// so: a list is shown by its length, and a number the JSON reader
    /// would write differently is not carried as another number.
    #[test]
    fn what_was_found_is_carried_only_when_it_is_that_json() {
        let shown = |found: &str| of_answer(&json!({ "tag": "err", "err": refused("tags", "r", "m", found) }), Sent::ActionParameter, &[]).unwrap().to_json()["refused"][0].clone();
        assert_eq!(shown("a list of 3 items").get("value"), None);
        assert_eq!(shown("100000.000000000000000001").get("value"), None);
        assert_eq!(shown("0.5")["value"], json!(0.5));
        assert_eq!(shown("a list of 3 items")["found"], "a list of 3 items");
    }

    #[test]
    fn an_empty_list_refuses_the_request_as_a_whole() {
        let body = of_answer(&json!({ "tag": "err", "err": [] }), Sent::ActionParameter, &[]).unwrap().to_json();
        assert_eq!(body, json!({ "error": "invalid_input", "detail": "This value is not accepted." }));
    }

    #[test]
    fn an_answer_that_is_no_returned_error_is_no_refusal() {
        assert!(of_answer(&json!({ "tag": "ok", "ok": 3 }), Sent::ActionParameter, &[]).is_none());
        assert!(of_answer(&json!(3), Sent::ActionParameter, &[]).is_none());
    }

    /// The code is the one a refused input sent the same way has.
    #[test]
    fn the_code_follows_how_the_input_was_sent() {
        let answer = json!({ "tag": "err", "err": refused("name", "r", "m", "1") });
        let code = |sent| of_answer(&answer, sent, &[]).unwrap().error().to_string();
        assert_eq!(code(Sent::ActionParameter), "invalid_input");
        assert_eq!(code(Sent::Body), "invalid_body");
        assert_eq!(code(Sent::Form), "invalid_form");
        assert_eq!(code(Sent::Query), "invalid_query");
    }
}
