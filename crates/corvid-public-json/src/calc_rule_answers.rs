//! What a caller is told when a calc rule refuses a value it sent (calc
//! refinements, `docs/proposals/calc-refinements.md`).
//!
//! `corvid serve` and a built server's route runner both answer from here,
//! so a value a rule refuses reads the same whichever engine ran the rule.

use serde_json::{json, Value};

use crate::refused_input::{Refused, RefusedInput, Sent};

/// A value a calc rule refused, and where it sits in what was sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefusedByRule {
    /// The value's place in what was sent, named as the decoder names a
    /// place (`lines[1].sku`), never by the type that declares the field.
    pub path: String,
    /// The field the rule holds, by its declaring type (`Order.sku`).
    pub slot: String,
    /// The calc that refused the value.
    pub rule: String,
    /// The author's own words for the refusal, from `else "..."`.
    pub message: Option<String>,
    /// The value as public JSON text, a `Secret` redacted.
    pub found: String,
    /// What a page calls the field, as each engine says it where the rule
    /// runs, holding the field ([`corvid_ir::IrField::shown_label`]). `None`
    /// makes the entry's label from the path.
    pub label: Option<String>,
}

impl RefusedByRule {
    /// This refusal as one refused value of an input that was `sent` so.
    pub fn refused(&self, sent: Sent) -> Refused {
        Refused::by_own_rule(sent, self.path.clone(), self.slot.clone(), self.rule.clone(), self.message.as_deref(), self.found.clone())
            .shown_as(self.label.as_deref())
    }
}

/// The refusal of values calc rules refused in what was `sent`, under
/// `error` (`invalid_body`, `invalid_query`, `invalid_form`,
/// `invalid_input`): the first refusal as `detail` and in the keys beside
/// the list, and every refusal in `refused`. `None` when nothing
/// was refused.
pub fn rules_refused_input(error: &str, sent: Sent, every: &[RefusedByRule]) -> Option<RefusedInput> {
    RefusedInput::new(error, every.iter().map(|refused| refused.refused(sent)).collect())
}

/// The values calc rules refused in something that did not decode, each
/// with its place among the decoder's own refusals. The decoder's error
/// names the values it refused; these are the others, so one answer names
/// every refused value, whichever kind of rule refused it. Each engine
/// runs the rules its own way and puts what they refuse here; the merge,
/// and the choice of which refusal the answer's own keys describe, is
/// this one.
#[derive(Debug, Clone, Default)]
pub struct AlsoRefused(Vec<(usize, RefusedByRule)>);

impl AlsoRefused {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Add `refused`, a value read when the decoder had refused `after`
    /// values ([`crate::PassedOver::refused_before`]). Values are added in
    /// the order what was sent is read.
    pub fn push(&mut self, after: usize, refused: RefusedByRule) {
        self.0.push((after, refused));
    }

    /// Put each value among the values of `input`, a refused input that
    /// was `sent` so, where the order what was sent is read puts it. The
    /// list keeps at most [`crate::MOST_REFUSED`] values.
    ///
    /// When a value a rule refused is now the first, before everything
    /// the decoder refused, the answer's keys beside the list describe it:
    /// they describe the first entry. A decoder's refusal that names no
    /// value keeps the answer's keys: nothing in the list says what it
    /// says.
    pub fn add_to_input(&self, sent: Sent, input: &mut RefusedInput) {
        input.place_among(|refused| self.place(refused, sent));
    }

    /// The merge itself. `true` when a value a rule refused is now the
    /// first, before a value the decoder refused.
    fn place(&self, refused: &mut Vec<Refused>, sent: Sent) -> bool {
        let Some((first_after, _)) = self.0.first() else { return false };
        let decoders = std::mem::take(refused);
        let now_first = *first_after == 0 && !decoders.is_empty();
        let mut ours = self.0.iter().peekable();
        for (index, theirs) in decoders.into_iter().enumerate() {
            while let Some((_, ours)) = ours.next_if(|(after, _)| *after <= index) {
                refused.push(ours.refused(sent));
            }
            refused.push(theirs);
        }
        refused.extend(ours.map(|(_, ours)| ours.refused(sent)));
        refused.truncate(crate::MOST_REFUSED);
        now_first
    }
}

/// The body that answers a value whose rules could not be run, under
/// `error`: what stopped the check, as `detail`. A route answers it as
/// the server's failure, `rule_not_checked`.
pub fn rules_not_checked(error: &str, detail: &str) -> Value {
    json!({ "error": error, "detail": detail })
}

/// The `error` a route answers with when a rule could not be run: the
/// server's failure, not the caller's.
pub const RULE_NOT_CHECKED: &str = "rule_not_checked";

#[cfg(test)]
mod tests {
    use super::*;

    fn refused(message: Option<&str>) -> RefusedByRule {
        RefusedByRule {
            path: "lines[1].sku".into(),
            slot: "Line.sku".into(),
            rule: "valid_sku".into(),
            message: message.map(Into::into),
            found: "\"ab\"".into(),
            label: None,
        }
    }

    #[test]
    fn a_refusal_names_the_field_the_rule_and_the_authors_words() {
        let body = rules_refused_input("invalid_body", Sent::Body, &[refused(Some("a SKU is three letters"))]).unwrap().to_json();
        assert_eq!(
            body,
            json!({
                "error": "invalid_body",
                "detail": "`lines[1].sku`: a SKU is three letters",
                "field": "Line.sku",
                "path": "lines[1].sku",
                "rule": "valid_sku",
                "message": "a SKU is three letters",
                "refused": [{ "path": "lines[1].sku", "in": "body", "label": "Sku", "message": "a SKU is three letters", "found": "\"ab\"", "rule": "valid_sku", "missing": false, "value": "ab" }],
            })
        );
    }

    /// A rule with no `else` says the value is not accepted, and names
    /// the calc only in `rule`, where a developer reads it: never in the
    /// words a person is shown.
    #[test]
    fn a_rule_without_words_is_named_only_in_the_rule_key() {
        let body = rules_refused_input("invalid_query", Sent::Query, &[refused(None)]).unwrap().to_json();
        assert_eq!(body["detail"], json!("`lines[1].sku`: This value is not accepted."));
        assert_eq!(body["message"], json!("This value is not accepted."));
        assert_eq!(body["refused"][0]["message"], json!("This value is not accepted."));
        assert_eq!((&body["rule"], &body["refused"][0]["rule"]), (&json!("valid_sku"), &json!("valid_sku")));
        assert!(rules_refused_input("invalid_query", Sent::Query, &[]).is_none());
    }

    /// A value the decoder refused at `path`.
    fn decoders(path: &str) -> Refused {
        Refused::by_decoder(Sent::Body, path, "Int", "a string", None)
    }

    fn places(input: &RefusedInput) -> Vec<String> {
        input.refused().iter().map(Refused::place).collect()
    }

    #[test]
    fn what_rules_refuse_is_put_among_the_decoders_refusals_in_reading_order() {
        let by_rule = |path: &str| RefusedByRule { path: path.into(), ..refused(None) };
        let mut also = AlsoRefused::default();
        assert!(also.is_empty());
        // Read before any decoder refusal, after the first, and after both.
        also.push(0, by_rule("day"));
        also.push(1, by_rule("code"));
        also.push(2, by_rule("note"));
        let mut input = RefusedInput::new("invalid_body", vec![decoders("title"), decoders("places")]).unwrap();
        also.add_to_input(Sent::Body, &mut input);
        assert_eq!(places(&input), ["day", "title", "code", "places", "note"]);

        // A refusal that names no value gets the list.
        let mut whole = RefusedInput::whole("invalid_body", "the body was not read");
        also.add_to_input(Sent::Body, &mut whole);
        assert_eq!(places(&whole), ["day", "code", "note"]);

        // Nothing added leaves the refusal as it was, and the list is capped.
        let mut untouched = RefusedInput::new("invalid_body", vec![decoders("title")]).unwrap();
        let before = untouched.clone();
        AlsoRefused::default().add_to_input(Sent::Body, &mut untouched);
        assert_eq!(untouched, before);
        let mut full = RefusedInput::new("invalid_body", (0..crate::MOST_REFUSED).map(|_| decoders("x")).collect()).unwrap();
        also.add_to_input(Sent::Body, &mut full);
        assert_eq!(full.refused().len(), crate::MOST_REFUSED);
    }

    /// What a decoder answers for one value not of its type, in one of an
    /// action's several parameters.
    fn decoders_answer(error: &str) -> RefusedInput {
        let pairs = Refused::by_decoder(Sent::ActionParameter, "pairs", "Int", "a string", None).under("order");
        RefusedInput::new(error, vec![pairs]).unwrap()
    }

    #[test]
    fn the_keys_outside_the_list_describe_a_rules_refusal_when_it_is_first() {
        let mut also = AlsoRefused::default();
        also.push(0, refused(Some("a SKU is three letters")));
        let mut answer = decoders_answer("invalid_body");
        also.add_to_input(Sent::ActionParameter, &mut answer);
        let answer = answer.to_json();
        // Exactly what the rule's refusal alone answers, with the list longer.
        let mut alone = rules_refused_input("invalid_body", Sent::ActionParameter, &[refused(Some("a SKU is three letters"))]).unwrap().to_json();
        alone["refused"].as_array_mut().unwrap().push(decoders_answer("").to_json()["refused"][0].clone());
        // `detail` is made from the list, so it counts the value added.
        alone["detail"] = json!("`lines[1].sku`: a SKU is three letters (1 more value was refused.)");
        assert_eq!(answer, alone);
        assert_eq!(answer["refused"][0]["path"], json!("lines[1].sku"));
        assert_eq!(answer["path"], json!("lines[1].sku"));
        for key in ["expected", "found", "parameter"] {
            assert!(answer.get(key).is_none(), "`{key}` described the second entry: {answer}");
        }

        // A rule without words of its own says the first entry's sentence.
        let mut also = AlsoRefused::default();
        also.push(0, refused(None));
        let mut answer = decoders_answer("invalid_input");
        also.add_to_input(Sent::ActionParameter, &mut answer);
        let answer = answer.to_json();
        assert_eq!(answer["detail"], json!("`lines[1].sku`: This value is not accepted. (1 more value was refused.)"));
        assert_eq!(answer["message"], json!("This value is not accepted."), "{answer}");
        assert_eq!(answer["error"], json!("invalid_input"));
    }

    #[test]
    fn the_keys_outside_the_list_stay_the_decoders_when_its_refusal_is_first() {
        let sent = Sent::ActionParameter;
        let mut also = AlsoRefused::default();
        also.push(1, refused(Some("a SKU is three letters")));
        also.push(1, refused(None));
        let mut answer = decoders_answer("invalid_body");
        also.add_to_input(sent, &mut answer);
        let mut expected = decoders_answer("invalid_body").to_json();
        expected["refused"] = json!([expected["refused"][0], refused(Some("a SKU is three letters")).refused(sent).entry(), refused(None).refused(sent).entry()]);
        // The keys beside the list stay the decoder's; `detail` counts the rest.
        expected["detail"] = json!(format!("{} (2 more values were refused.)", expected["detail"].as_str().unwrap()));
        assert_eq!(serde_json::to_string(&answer.to_json()).unwrap(), serde_json::to_string(&expected).unwrap());

        // Several rules' refusals before the decoder's: the first of them.
        let mut also = AlsoRefused::default();
        also.push(0, RefusedByRule { slot: "Line.code".into(), ..refused(None) });
        also.push(0, refused(Some("a SKU is three letters")));
        let mut answer = decoders_answer("invalid_body");
        also.add_to_input(sent, &mut answer);
        let answer = answer.to_json();
        assert_eq!(answer["field"], json!("Line.code"));
        assert_eq!(answer["refused"].as_array().unwrap().len(), 3);

        // A decoder's refusal that names no value keeps its own words.
        let mut whole = RefusedInput::whole("invalid_form", "form body is not form data");
        also.add_to_input(Sent::Form, &mut whole);
        let whole = whole.to_json();
        assert_eq!(whole["detail"], json!("form body is not form data"));
        assert!(whole.get("field").is_none(), "{whole}");
    }
}
