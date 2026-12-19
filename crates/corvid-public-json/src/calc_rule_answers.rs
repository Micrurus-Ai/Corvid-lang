//! What a caller is told when a calc rule refuses a value it sent (calc
//! refinements, `docs/proposals/calc-refinements.md`).
//!
//! `corvid serve` and a built server's route runner both answer from here,
//! so a value a rule refuses reads the same whichever engine ran the rule.

use serde_json::{json, Value};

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
    /// The sentence a refusal is reported with: the author's message and
    /// the value, or that the value does not satisfy the rule.
    pub fn sentence(&self) -> String {
        let (before, after) = corvid_ast::calc_rule_refusal(&self.slot, &self.rule, self.message.as_deref());
        format!("{before}{}{after}", self.found)
    }

    /// This refusal as an entry of a refusal's `refused` list, in the one
    /// shape every entry has: `path`, `message`, `found` and `rule`
    /// (docs/proposals/one-answer-for-every-refused-value.md). `message`
    /// is the author's own words when the rule has `else "..."`.
    pub fn entry(&self) -> Value {
        let message = self.message.clone().unwrap_or_else(|| format!("must satisfy `{}`", self.rule));
        json!({ "path": self.path, "message": message, "found": self.found, "rule": self.rule })
    }
}

/// The body that answers values calc rules refused, under `error`
/// (`invalid_body`, `invalid_query`, `invalid_form`, `invalid_input`):
/// the first refusal's sentence as `detail`, its field, rule and message,
/// and every refusal in `refused`. `None` when nothing was refused.
pub fn rules_refused(error: &str, every: &[RefusedByRule]) -> Option<Value> {
    let first = every.first()?;
    let mut body = json!({ "error": error, "detail": first.sentence(), "field": first.slot, "rule": first.rule });
    if let Some(message) = &first.message {
        body["message"] = json!(message);
    }
    body["refused"] = Value::Array(every.iter().map(RefusedByRule::entry).collect());
    Some(body)
}

/// The values calc rules refused in something that did not decode, each
/// as its entry of the `refused` list and with its place among the
/// decoder's own refusals. The decoder's error names the values it
/// refused; these are the others, so one answer names every refused
/// value, whichever kind of rule refused it. Each engine runs the rules
/// its own way and puts what they refuse here; the merge is this one.
#[derive(Debug, Clone, Default)]
pub struct AlsoRefused(Vec<(usize, Value)>);

impl AlsoRefused {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Add `entry`, the [`RefusedByRule::entry`] of a value read when the
    /// decoder had refused `after` values
    /// ([`crate::PassedOver::refused_before`]). Entries are added in the
    /// order what was sent is read.
    pub fn push(&mut self, after: usize, entry: Value) {
        self.0.push((after, entry));
    }

    /// Put each entry into `refused`, the decoder's own list of the
    /// values it refused, where the order what was sent is read puts it.
    /// The list keeps at most [`crate::MOST_REFUSED`] entries.
    pub fn add_to(&self, refused: &mut Vec<Value>) {
        if self.0.is_empty() {
            return;
        }
        let decoders = std::mem::take(refused);
        let mut ours = self.0.iter().peekable();
        for (index, entry) in decoders.into_iter().enumerate() {
            while let Some((_, ours)) = ours.next_if(|(after, _)| *after <= index) {
                refused.push(ours.clone());
            }
            refused.push(entry);
        }
        refused.extend(ours.map(|(_, entry)| entry.clone()));
        refused.truncate(crate::MOST_REFUSED);
    }

    /// [`AlsoRefused::add_to`] the `refused` list of `answer`, the body
    /// that answers a refused request; the list is made when the answer
    /// has none.
    pub fn add_to_answer(&self, answer: &mut Value) {
        if self.0.is_empty() || !answer.is_object() {
            return;
        }
        let mut refused = match answer["refused"].take() {
            Value::Array(entries) => entries,
            _ => Vec::new(),
        };
        self.add_to(&mut refused);
        answer["refused"] = Value::Array(refused);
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
        let mut also = AlsoRefused::default();
        assert!(also.is_empty());
        // Read before any decoder refusal, after the first, and after both.
        also.push(0, entry("day"));
        also.push(1, entry("code"));
        also.push(2, entry("note"));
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
}
