//! What a caller is told when a calc rule refuses a value it sent (calc
//! refinements, `docs/proposals/calc-refinements.md`).
//!
//! `corvid serve` and a built server's route runner both answer from here,
//! so a value a rule refuses reads the same whichever engine ran the rule.

use serde_json::{json, Value};

use crate::refused_input::{RefusedInput, Sent};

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
}

impl RefusedByRule {
    /// This refusal as one refused value of an input that was `sent` so.
    pub fn refused(&self, sent: crate::refused_input::Sent) -> crate::refused_input::Refused {
        crate::refused_input::Refused { path: self.path.clone(), under: None, sent, by: self.refused_by() }
    }

    /// The sentence a refusal is reported with: the author's message and
    /// the value, or that the value does not satisfy the rule.
    pub fn sentence(&self) -> String {
        crate::refused_input::own_rule_sentence(&self.slot, &self.rule, self.message.as_deref(), &self.found)
    }

    /// This refusal as what refused a value.
    fn refused_by(&self) -> crate::refused_input::RefusedBy {
        crate::refused_input::RefusedBy::OwnRule { slot: self.slot.clone(), name: self.rule.clone(), words: self.message.clone(), found: self.found.clone() }
    }

    /// This refusal as an entry of a refusal's `refused` list, in the one
    /// shape every entry has: `path`, `message`, `found` and `rule`
    /// (docs/proposals/one-answer-for-every-refused-value.md). `message`
    /// is the author's own words when the rule has `else "..."`.
    pub fn entry(&self) -> Value {
        crate::refused_input::entry_of(&self.path, &self.refused_by())
    }

    /// Make the keys of `answer` outside its `refused` list describe this
    /// refusal, the first of the list: its sentence as `detail`, its
    /// `field` and `rule`, and `message` when the author wrote one. `error`
    /// and `refused` are kept. The keys that describe a value its type
    /// refused (`path`, `expected`, `found`, and an action's `parameter`)
    /// are taken out: left in, they would describe a later entry.
    pub fn describe_as_first(&self, answer: &mut Value) {
        let Some(body) = answer.as_object_mut() else { return };
        let was = std::mem::take(body);
        if let Some(error) = was.get("error") {
            body.insert("error".into(), error.clone());
        }
        body.insert("detail".into(), json!(self.sentence()));
        body.insert("field".into(), json!(self.slot));
        body.insert("rule".into(), json!(self.rule));
        if let Some(message) = &self.message {
            body.insert("message".into(), json!(message));
        }
        const DESCRIBED_ANOTHER: [&str; 5] = ["path", "expected", "found", "parameter", "message"];
        for (key, value) in was {
            if !body.contains_key(&key) && !DESCRIBED_ANOTHER.contains(&key.as_str()) {
                body.insert(key, value);
            }
        }
    }
}

/// The body that answers values calc rules refused, under `error`
/// (`invalid_body`, `invalid_query`, `invalid_form`, `invalid_input`):
/// the first refusal's sentence as `detail`, its field, rule and message,
/// and every refusal in `refused`. `None` when nothing was refused.
///
/// This signature does not say where the values were sent, and nothing
/// written for a rule's refusal depends on it: [`Sent::Body`] stands in.
/// A caller that knows calls [`rules_refused_input`].
pub fn rules_refused(error: &str, every: &[RefusedByRule]) -> Option<Value> {
    rules_refused_input(error, Sent::Body, every).map(|input| input.to_json())
}

/// [`rules_refused`] as the refused input it is, its values `sent` so.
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

    /// Put each value's entry into `refused`, the decoder's own list of
    /// the values it refused, where the order what was sent is read puts
    /// it. The list keeps at most [`crate::MOST_REFUSED`] entries.
    ///
    /// The value a rule refused is given back when it is now the first of
    /// the list, before everything the decoder refused: the answer's keys
    /// outside the list describe the first entry, so they must describe
    /// it ([`RefusedByRule::describe_as_first`]). A decoder's refusal that
    /// names no value keeps the answer's keys: nothing in the list says
    /// what it says.
    pub fn add_to(&self, refused: &mut Vec<Value>) -> Option<&RefusedByRule> {
        self.place(refused, RefusedByRule::entry)
    }

    /// [`AlsoRefused::add_to`] the values of `input`, a refused input that
    /// was `sent` so. When a value a rule refused is now the first, the
    /// answer's keys beside the list describe it.
    pub fn add_to_input(&self, sent: crate::refused_input::Sent, input: &mut crate::refused_input::RefusedInput) {
        input.place_among(|refused| self.place(refused, |ours| ours.refused(sent)).is_some());
    }

    /// The merge itself, over entries of any kind: `entry` makes one from
    /// a value a rule refused.
    fn place<T>(&self, refused: &mut Vec<T>, entry: impl Fn(&RefusedByRule) -> T) -> Option<&RefusedByRule> {
        let (first_after, first) = self.0.first()?;
        let decoders = std::mem::take(refused);
        let now_first = (*first_after == 0 && !decoders.is_empty()).then_some(first);
        let mut ours = self.0.iter().peekable();
        for (index, theirs) in decoders.into_iter().enumerate() {
            while let Some((_, ours)) = ours.next_if(|(after, _)| *after <= index) {
                refused.push(entry(ours));
            }
            refused.push(theirs);
        }
        refused.extend(ours.map(|(_, ours)| entry(ours)));
        refused.truncate(crate::MOST_REFUSED);
        now_first
    }

    /// [`AlsoRefused::add_to`] the `refused` list of `answer`, the body
    /// that answers a refused request; the list is made when the answer
    /// has none. When a value a rule refused is now the first of the list,
    /// the answer's other keys are made to describe it.
    pub fn add_to_answer(&self, answer: &mut Value) {
        if self.0.is_empty() || !answer.is_object() {
            return;
        }
        let mut refused = match answer["refused"].take() {
            Value::Array(entries) => entries,
            _ => Vec::new(),
        };
        let now_first = self.add_to(&mut refused);
        answer["refused"] = Value::Array(refused);
        if let Some(first) = now_first {
            first.describe_as_first(answer);
        }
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
        }
    }

    #[test]
    fn a_refusal_names_the_field_the_rule_and_the_authors_words() {
        let body = rules_refused("invalid_body", &[refused(Some("a SKU is three letters"))]).unwrap();
        assert_eq!(
            body,
            json!({
                "error": "invalid_body",
                "detail": "`Line.sku`: a SKU is three letters (this value is \"ab\", which `valid_sku` refuses)",
                "field": "Line.sku",
                "rule": "valid_sku",
                "message": "a SKU is three letters",
                "refused": [{ "path": "lines[1].sku", "message": "a SKU is three letters", "found": "\"ab\"", "rule": "valid_sku" }],
            })
        );
    }

    #[test]
    fn a_rule_without_words_is_named_in_the_entry() {
        let body = rules_refused("invalid_query", &[refused(None)]).unwrap();
        assert_eq!(body["detail"], json!("`Line.sku` must satisfy `valid_sku`, and this value does not: \"ab\""));
        assert!(body.get("message").is_none());
        assert_eq!(body["refused"][0]["message"], json!("must satisfy `valid_sku`"));
        assert!(rules_refused("invalid_query", &[]).is_none());
    }

    #[test]
    fn what_rules_refuse_is_put_among_the_decoders_refusals_in_reading_order() {
        let named = |list: &[Value]| list.iter().map(|entry| entry["path"].as_str().unwrap().to_string()).collect::<Vec<_>>();
        let entry = |path: &str| json!({ "path": path });
        let by_rule = |path: &str| RefusedByRule { path: path.into(), ..refused(None) };
        let mut also = AlsoRefused::default();
        assert!(also.is_empty());
        // Read before any decoder refusal, after the first, and after both.
        also.push(0, by_rule("day"));
        also.push(1, by_rule("code"));
        also.push(2, by_rule("note"));
        let mut refused = vec![entry("title"), entry("places")];
        also.add_to(&mut refused);
        assert_eq!(named(&refused), ["day", "title", "code", "places", "note"]);

        // An answer with no list gets one; an answer that is no object is left.
        let mut answer = json!({ "error": "invalid_body" });
        also.add_to_answer(&mut answer);
        assert_eq!(named(answer["refused"].as_array().unwrap()), ["day", "code", "note"]);
        let mut text = json!("refused");
        also.add_to_answer(&mut text);
        assert_eq!(text, json!("refused"));

        // Nothing added leaves the list as it was, and the list is capped.
        let mut untouched = vec![entry("title")];
        AlsoRefused::default().add_to(&mut untouched);
        assert_eq!(named(&untouched), ["title"]);
        let mut full: Vec<Value> = (0..crate::MOST_REFUSED).map(|_| entry("x")).collect();
        also.add_to(&mut full);
        assert_eq!(full.len(), crate::MOST_REFUSED);
    }

    /// What a decoder answers for one value not of its type, as a route's
    /// body and as one of an action's several parameters.
    fn decoders_answer(error: &str) -> Value {
        json!({
            "error": error,
            "parameter": "order",
            "path": "pairs",
            "expected": "Int",
            "found": "a string",
            "detail": "at `pairs`: expected Int, found a string",
            "refused": [{ "path": "pairs", "message": "must be Int", "found": "a string", "rule": "Int" }],
        })
    }

    #[test]
    fn the_keys_outside_the_list_describe_a_rules_refusal_when_it_is_first() {
        let mut also = AlsoRefused::default();
        also.push(0, refused(Some("a SKU is three letters")));
        let mut answer = decoders_answer("invalid_body");
        also.add_to_answer(&mut answer);
        // Exactly what the rule's refusal alone answers, with the list longer.
        let mut alone = rules_refused("invalid_body", &[refused(Some("a SKU is three letters"))]).unwrap();
        alone["refused"].as_array_mut().unwrap().push(decoders_answer("")["refused"][0].clone());
        assert_eq!(answer, alone);
        assert_eq!(answer["refused"][0]["path"], json!("lines[1].sku"));
        for key in ["path", "expected", "found", "parameter"] {
            assert!(answer.get(key).is_none(), "`{key}` described the second entry: {answer}");
        }

        // A rule without words of its own leaves no `message` behind.
        let mut also = AlsoRefused::default();
        also.push(0, refused(None));
        let mut answer = decoders_answer("invalid_input");
        answer["message"] = json!("another value's");
        also.add_to_answer(&mut answer);
        assert_eq!(answer["detail"], json!("`Line.sku` must satisfy `valid_sku`, and this value does not: \"ab\""));
        assert!(answer.get("message").is_none(), "{answer}");
        assert_eq!(answer["error"], json!("invalid_input"));
    }

    #[test]
    fn the_keys_outside_the_list_stay_the_decoders_when_its_refusal_is_first() {
        let mut also = AlsoRefused::default();
        also.push(1, refused(Some("a SKU is three letters")));
        also.push(1, refused(None));
        let mut answer = decoders_answer("invalid_body");
        also.add_to_answer(&mut answer);
        let mut expected = decoders_answer("invalid_body");
        expected["refused"] = json!([expected["refused"][0], refused(Some("a SKU is three letters")).entry(), refused(None).entry()]);
        assert_eq!(serde_json::to_string(&answer).unwrap(), serde_json::to_string(&expected).unwrap());

        // Several rules' refusals before the decoder's: the first of them.
        let mut also = AlsoRefused::default();
        also.push(0, RefusedByRule { slot: "Line.code".into(), ..refused(None) });
        also.push(0, refused(Some("a SKU is three letters")));
        let mut answer = decoders_answer("invalid_body");
        also.add_to_answer(&mut answer);
        assert_eq!(answer["field"], json!("Line.code"));
        assert_eq!(answer["refused"].as_array().unwrap().len(), 3);

        // A decoder's refusal that names no value keeps its own words.
        let mut whole = json!({ "error": "invalid_form", "detail": "form body is not form data" });
        also.add_to_answer(&mut whole);
        assert_eq!(whole["detail"], json!("form body is not form data"));
        assert!(whole.get("field").is_none(), "{whole}");
    }
}
