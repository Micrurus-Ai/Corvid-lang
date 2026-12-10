//! Holding a value to its field's refinement where the interpreter makes
//! one: a range by the shared rule, a calc by running it (calc
//! refinements, `docs/proposals/calc-refinements.md`).
//!
//! A calc rule is a calc the program declares: `sku: String where
//! valid_sku`. Every value of the field satisfies it, so each place a
//! record or a variant is built, or a field assigned, comes here. The
//! rule runs under a step budget and with little room to nest calls, so
//! a rule that loops or recurses on some value ends that run with an
//! error and can neither hang it nor overflow the interpreter's stack.

use super::{hold_refinement, Interpreter, BUDGETED_CALL_DEPTH};
use crate::conv::value_to_json;
use crate::errors::{InterpError, InterpErrorKind};
use crate::value::Value;
use corvid_ast::{Refinement, Span};
use corvid_ir::IrField;
use corvid_resolve::DefId;
use std::sync::atomic::AtomicU64;
use std::sync::Arc;

/// Steps one rule may use on one value, when it runs in a program.
const RULE_STEPS: u64 = 1_000_000;
/// Calls a rule may nest, when it runs in a program. A rule runs on
/// whatever thread the program is on, whose stack is not sized for deep
/// recursion as the compiler's evaluation thread is.
const RULE_CALL_DEPTH: u32 = 16;

impl<'ir> Interpreter<'ir> {
    /// Stop the run when `value` breaks `field`'s refinement. `owner` is
    /// the record or variant the field belongs to.
    pub(super) async fn hold_field(&mut self, owner: &str, field: &IrField, value: &Value, span: Span) -> Result<(), InterpError> {
        let Some(rule) = field.refinement.as_ref().and_then(Refinement::calc) else {
            return hold_refinement(owner, field, value, span);
        };
        let slot = format!("{owner}.{}", field.name);
        let problem = |why: String| InterpError::new(InterpErrorKind::Other(format!("`{slot}`: the rule `{}` {why}", rule.name)), span);
        let calc = rule
            .def_id
            .and_then(|id| self.agents_by_id.get(&DefId(id)).copied())
            .ok_or_else(|| problem("is not in the compiled program".into()))?;

        let mut sub = Interpreter::new(self.ir, self.runtime);
        sub.mock_tools = self.mock_tools.clone();
        // Inside the compiler's own evaluation the rule spends that
        // evaluation's steps and depth. In a program it gets its own.
        match &self.step_budget {
            Some(budget) => {
                sub.step_budget = Some(Arc::clone(budget));
                sub.call_depth = self.call_depth + 1;
            }
            None => {
                sub.step_budget = Some(Arc::new(AtomicU64::new(RULE_STEPS)));
                sub.call_depth = BUDGETED_CALL_DEPTH.saturating_sub(RULE_CALL_DEPTH);
            }
        }
        sub.bind_params(calc, vec![value.clone()])?;
        match sub.run_body(calc).await {
            Ok(Value::Bool(true)) => Ok(()),
            Ok(Value::Bool(false)) => Err(InterpError::new(
                InterpErrorKind::RuleRefused { slot, rule: rule.name.clone(), message: rule.message.clone(), value: value_to_json(value).to_string() },
                span,
            )),
            Ok(other) => Err(problem(format!("gave a {}, not a Bool", other.type_name()))),
            // Inside the compiler's evaluation, a spent budget means "not
            // known here" for the whole expression, and stays that.
            Err(error) if matches!(error.kind, InterpErrorKind::StepLimit) && self.step_budget.is_some() => Err(error),
            Err(error) if matches!(error.kind, InterpErrorKind::StepLimit) => Err(problem(format!(
                "did not finish for this value: it needs more than {RULE_STEPS} steps, or nests more than {RULE_CALL_DEPTH} calls"
            ))),
            Err(error) => Err(error),
        }
    }
}
