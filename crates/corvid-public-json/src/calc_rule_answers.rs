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
}
