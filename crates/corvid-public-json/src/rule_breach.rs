//! Whether a built-in rule refuses a value, and the value as a refusal
//! shows it: the one rule the interpreter and native code both read, so
//! `Type.field.check(value)` answers alike on both engines, and a record
//! that breaks its rule stops with the same words.
//!
//! The decoder of a request shows what it read in its own way, the text
//! that arrived, and is not this.

use corvid_ast::Refinement;

/// A value a built-in rule measures, as an engine reads it.
#[derive(Debug, Clone, Copy)]
pub enum RuleSubject<'a> {
    /// A whole number.
    Int(i64),
    /// Text.
    Text(&'a str),
    /// An exact decimal.
    Decimal(&'a corvid_decimal::Decimal),
    /// A list, by how many items it holds.
    Items(u64),
    /// Anything else, which no built-in rule measures.
    Unmeasured,
}

/// The value as a refusal shows it, when the built-in `rule` refuses
/// `subject`; `None` when it admits it, or does not measure it.
///
/// A list is shown by its length: its items may be large, and the length
/// is what the rule measures. A decimal is shown as the number it is in
/// the program, `0.009`, unquoted, as a whole number is. Text is shown as
/// JSON text, quoted.
pub fn rule_breach(rule: &Refinement, subject: RuleSubject<'_>) -> Option<String> {
    match subject {
        RuleSubject::Items(length) => (!rule.admits_length(length)).then(|| format!("a list of {length} items")),
        RuleSubject::Decimal(amount) => (!rule.admits_decimal(amount)).then(|| amount.to_string()),
        RuleSubject::Int(number) => (!rule.admits_int(number)).then(|| number.to_string()),
        RuleSubject::Text(text) => (!rule.admits_text(text)).then(|| serde_json::Value::from(text).to_string()),
        RuleSubject::Unmeasured => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_value_is_shown_as_the_interpreter_shows_it() {
        let length = Refinement::LenBetween { min: 2, max: 60, message: None };
        assert_eq!(rule_breach(&length, RuleSubject::Text("A")).as_deref(), Some("\"A\""));
        assert_eq!(rule_breach(&length, RuleSubject::Text("Ada")), None);
        assert_eq!(rule_breach(&length, RuleSubject::Items(1)).as_deref(), Some("a list of 1 items"));
        let range = Refinement::Between { min: 1, max: 50, message: None };
        assert_eq!(rule_breach(&range, RuleSubject::Int(500)).as_deref(), Some("500"));
        assert_eq!(rule_breach(&range, RuleSubject::Unmeasured), None);
    }
}
