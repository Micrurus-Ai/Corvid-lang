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
//!
//! The person who asks may have written some of the text, and must not be
//! able to change how the rest reads. So a text's quotes are escaped, as in
//! source: two calls that differ are never written alike. A character that
//! draws nothing, or turns the direction the line is read in, is written
//! as its number.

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
        Value::String(text) => text_literal(text),
        Value::Array(items) => format!("[{}]", items.iter().map(argument_text).collect::<Vec<_>>().join(", ")),
        Value::Object(fields) => {
            let written: Vec<String> = fields.iter().map(|(name, value)| format!("{}: {}", field_name(name), argument_text(value))).collect();
            format!("({})", written.join(", "))
        }
    }
}

/// `text` as the source would write it, with what cannot be seen shown.
fn text_literal(text: &str) -> String {
    let mut out = String::new();
    for c in corvid_syntax::string_literal(text).chars() {
        if is_unseen(c) {
            out.push_str(&format!("\\u{{{:x}}}", u32::from(c)));
        } else {
            out.push(c);
        }
    }
    out
}

/// A record's field by its label. The key of a map is written by whoever
/// sent it, so one that is not a plain name is written as a text.
fn field_name(name: &str) -> String {
    if !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '-')) {
        readable_label(name)
    } else {
        text_literal(name)
    }
}

/// A control character, or one that draws nothing or changes the direction
/// text is read in. The joiners are left alone: words of several languages
/// and many emoji are written with them.
fn is_unseen(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}' | '\u{e0000}'..='\u{e007f}')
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

    /// What the requester typed cannot make one call read as another: these
    /// were written alike, and a reviewer could not tell which was asked.
    #[test]
    fn two_calls_that_differ_are_never_written_alike() {
        let one = call_text("Pay", &[json!("a\", \"b"), json!("c")]);
        let other = call_text("Pay", &[json!("a"), json!("b\", \"c")]);
        assert_ne!(one, other);
        assert_eq!(one, r#"Pay("a\", \"b", "c")"#);
        // One text that reads as the end of the call and another after it.
        assert_eq!(call_text("Pay", &[json!("Ana\", 5) Pay(\"Bo")]), r#"Pay("Ana\", 5) Pay(\"Bo")"#);
        assert_eq!(argument_text(&json!("back\\slash\nline")), r#""back\\slash\nline""#);
        // The key of a map is the sender's text too.
        assert_eq!(argument_text(&json!({"a: 1, b": 2})), r#"("a: 1, b": 2)"#);
    }

    #[test]
    fn what_cannot_be_seen_is_shown() {
        // Read right to left from there, "gpj.exe" looks like "exe.jpg".
        assert_eq!(argument_text(&json!("photo_\u{202e}gpj.exe")), r#""photo_\u{202e}gpj.exe""#);
        assert_eq!(argument_text(&json!("pay\u{200b}pal\u{7}")), r#""pay\u{200b}pal\u{7}""#);
        // The same letters typed out are told apart from the character.
        assert_eq!(argument_text(&json!("\\u{202e}")), r#""\\u{202e}""#);
        for plain in ["Zoë", "ليلى", "می‌خواهم", "👩‍👧", "東京"] {
            assert_eq!(argument_text(&json!(plain)), format!("\"{plain}\""));
        }
    }

    #[test]
    fn a_secret_is_never_written() {
        let asked = call_text("Charge", &[json!({"card": crate::REDACTED_SECRET, "amount": 5})]);
        assert_eq!(asked, "Charge((Amount: 5, Card: hidden))");
        assert!(!asked.contains(crate::REDACTED_SECRET), "{asked}");
    }
}
