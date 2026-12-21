//! What an approval asks for, written for the person who reads it
//! (`docs/proposals/approver-page.md`, "Arguments in words").
//!
//! An approval's arguments are kept as the values the program passed. The
//! approver's page, the page after a decision and every sentence that
//! names the call write them through [`call_text`], so they read the same
//! wherever a person meets them, on `corvid serve` and a built server
//! alike. A plain value is written as the source writes it: `7`,
//! `"charged twice"`, `true`. A record is written as its fields, each by
//! the label its form shows, and never as JSON: `(Reason: "charged
//! twice", Amount: "12.50")`. A value that holds a secret was kept as
//! [`crate::REDACTED_SECRET`] and is written `hidden`, so a secret's text
//! is never on a page.

use crate::readable_label::readable_label;
use serde_json::Value;

/// What a secret's place says. The secret's text was never kept.
pub const HIDDEN_SECRET: &str = "hidden";

/// What is asked, written for a person: `CloseAsRefunded(7, "charged
/// twice")`, or with a record, `Refund(7, (Reason: "charged twice"))`.
pub fn call_text(action: &str, arguments: &[Value]) -> String {
    let written: Vec<String> = arguments.iter().map(argument_text).collect();
    format!("{action}({})", written.join(", "))
}

/// One value as a person reads it in a call.
pub fn argument_text(value: &Value) -> String {
    match value {
        Value::Null => "none".to_string(),
        Value::Bool(yes) => yes.to_string(),
        Value::Number(number) => number.to_string(),
        Value::String(text) if text == crate::REDACTED_SECRET => HIDDEN_SECRET.to_string(),
        Value::String(text) => format!("\"{text}\""),
        Value::Array(items) => format!("[{}]", items.iter().map(argument_text).collect::<Vec<_>>().join(", ")),
        Value::Object(fields) => {
            let written: Vec<String> = fields.iter().map(|(name, value)| format!("{}: {}", readable_label(name), argument_text(value))).collect();
            format!("({})", written.join(", "))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_plain_value_is_written_as_the_source_writes_it() {
        assert_eq!(call_text("CloseAsRefunded", &[json!(7), json!("charged twice")]), "CloseAsRefunded(7, \"charged twice\")");
        assert_eq!(call_text("Publish", &[]), "Publish()");
        assert_eq!(call_text("Flag", &[json!(true), json!(null), json!(2.5)]), "Flag(true, none, 2.5)");
    }

    /// A record read as JSON (`{"amount":"12.50","reason":"charged twice"}`)
    /// before; now as its fields, by their labels.
    #[test]
    fn a_record_is_written_as_its_fields_by_their_labels() {
        let asked = call_text("Refund", &[json!(7), json!({"reason": "charged twice", "amount_paid": "12.50"})]);
        assert_eq!(asked, "Refund(7, (Amount paid: \"12.50\", Reason: \"charged twice\"))");
        assert!(!asked.contains('{') && !asked.contains("\"reason\""), "{asked}");
        assert_eq!(argument_text(&json!([1, {"line": "a"}])), "[1, (Line: \"a\")]");
    }

    #[test]
    fn a_secret_is_never_written() {
        let asked = call_text("Charge", &[json!({"card": crate::REDACTED_SECRET, "amount": 5})]);
        assert_eq!(asked, "Charge((Amount: 5, Card: hidden))");
        assert!(!asked.contains(crate::REDACTED_SECRET), "{asked}");
    }
}
