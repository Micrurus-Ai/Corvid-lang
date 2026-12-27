//! `Type.field.check(value)` on the interpreter: asking a field's rule
//! before a value is stored (`docs/proposals/ask-a-rule-before-storing.md`).
//!
//! The rule is held by the one function that holds it where a record is
//! built or a row added ([`Interpreter::hold_field`]): a built-in rule by
//! the shared predicate, a calc rule by running it. There a broken rule
//! stops the run. Here the same stop becomes the call's answer,
//! `Err(Refused)`, so the two can never disagree about what a rule takes.

use super::Interpreter;
use crate::errors::{InterpError, InterpErrorKind};
use crate::value::{BoxedValue, StructValue, Value};
use corvid_ast::{Refinement, Span};
use corvid_ir::{IrExpr, IrField};
use std::sync::Arc;

impl<'ir> Interpreter<'ir> {
    /// `Ok(value)` when the field the call names takes `value`, and
    /// `Err(refused)` when its rule refuses it. `args` are the call's own
    /// two, written by lowering ([`corvid_ir::rule_check_field`]). A rule
    /// that could not be run is an error, as it is where a record is
    /// built: it is never an answer about the value.
    pub(super) async fn eval_rule_check(&mut self, value: Value, args: &[IrExpr], span: Span) -> Result<Value, InterpError> {
        let internal = |why: &str| InterpError::new(InterpErrorKind::Other(format!("internal: a rule was asked {why}")), span);
        let (owner, name) = corvid_ir::rule_check_field(corvid_types::BuiltinMethodKind::RuleCheck, args).ok_or_else(|| internal("without its field"))?;
        let owner = *self.types_by_id.get(&owner).ok_or_else(|| internal("of a type the program does not hold"))?;
        let field = owner.fields.iter().find(|field| field.name == name).ok_or_else(|| internal("of a field its type does not declare"))?;
        match self.hold_field(&owner.name, field, &value, span).await {
            Ok(()) => Ok(Value::ResultOk(BoxedValue::new(value))),
            Err(stop) => match refused(field, &stop.kind) {
                Some(refused) => Ok(Value::ResultErr(BoxedValue::new(refused))),
                None => Err(stop),
            },
        }
    }
}

/// The `Refused` record for the stop a held rule gave, when the stop is a
/// refused value: the field, the rule as the source writes it, the
/// sentence a refused input of that rule is told, from the one function
/// that words a rule's refusal ([`corvid_public_json::why_a_rule_refuses`]),
/// and the value as the stop shows it. `None` for any other stop.
fn refused(field: &IrField, stop: &InterpErrorKind) -> Option<Value> {
    let rule = field.refinement.as_ref()?;
    let found = match stop {
        InterpErrorKind::RefinementViolated { value, .. } | InterpErrorKind::RuleRefused { value, .. } => value,
        _ => return None,
    };
    Some(refused_value(&field.name, rule, field.ty.rule_measures(), found))
}

/// A `Refused` record, its fields the ones the checker types it by
/// ([`corvid_types::refused_fields`]).
pub(crate) fn refused_value(field: &str, rule: &Refinement, measured: corvid_ast::Measured, found: &str) -> Value {
    let spelled = rule.describe();
    let message = corvid_public_json::why_a_rule_refuses(rule, measured).message();
    let fields = corvid_types::refused_fields().map(|(name, _)| {
        let text = match name {
            "field" => field,
            "rule" => spelled.as_str(),
            "message" => message.as_str(),
            "found" => found,
            other => unreachable!("Refused field `{other}` has no runtime value"),
        };
        (name.to_string(), Value::String(Arc::from(text)))
    });
    Value::Struct(StructValue::new(corvid_types::REFUSED_TYPE_ID, "Refused", fields))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(value: &Value, field: &str) -> String {
        let Value::Struct(record) = value else { panic!("not a record: {value:?}") };
        match record.get_field(field) {
            Some(Value::String(text)) => text.to_string(),
            other => panic!("`{field}` is {other:?}"),
        }
    }

    /// The sentence is the one a refused input of the rule is told, and
    /// an author's own words replace it.
    #[test]
    fn a_refusal_carries_the_rule_as_written_and_the_sentence_a_person_reads() {
        let rule = Refinement::LenBetween { min: 2, max: 60, message: None };
        let refused = refused_value("name", &rule, corvid_ast::Measured::Characters, "\"A\"");
        assert_eq!(text(&refused, "field"), "name");
        assert_eq!(text(&refused, "rule"), "len_between(2, 60)");
        assert_eq!(text(&refused, "message"), "Write text of 2 to 60 characters.");
        assert_eq!(text(&refused, "found"), "\"A\"");

        let worded = Refinement::Between { min: 1, max: 99, message: Some("Order between 1 and 99".into()) };
        let refused = refused_value("quantity", &worded, corvid_ast::Measured::Number, "100");
        assert_eq!(text(&refused, "message"), "Order between 1 and 99");
        assert_eq!(text(&refused, "rule"), "between(1, 99)");
    }
}
