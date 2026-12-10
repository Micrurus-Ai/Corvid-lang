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

/// Whether any type of `ir` has a field refined by a calc: what decides
/// if a decoded value needs the walk at all.
pub fn has_calc_rules(ir: &corvid_ir::IrFile) -> bool {
    let ruled = |fields: &[IrField]| fields.iter().any(|field| field.refinement.as_ref().is_some_and(|r| r.calc().is_some()));
    ir.types.iter().any(|ty| ruled(&ty.fields) || ty.variants.iter().any(|variant| ruled(&variant.fields)))
}

/// Hold a value that was not built by the program's own code (decoded
/// from a request, a tool call, a model's reply, a stored row) to every
/// calc rule inside it: each record and variant it contains, however
/// deep, through lists, maps, options and results.
///
/// The decoders cannot run a calc, so they leave calc rules to this,
/// and say so by decoding in the mode that names it. The first refused
/// value is the error, as `RuleRefused` with the field and the message.
///
/// It blocks, on a thread of its own, so it may be called from where
/// the decoders are called: inside an async runtime or outside one.
pub fn hold_decoded(ir: &corvid_ir::IrFile, runtime: &corvid_runtime::Runtime, value: &Value) -> Result<(), InterpError> {
    if !has_calc_rules(ir) {
        return Ok(());
    }
    let cannot_start = |why: String| InterpError::new(InterpErrorKind::Other(format!("the rules of a decoded value could not be checked: {why}")), Span::new(0, 0));
    std::thread::scope(|scope| {
        let check = std::thread::Builder::new().name("corvid-calc-rules".into()).spawn_scoped(scope, || {
            let executor = tokio::runtime::Builder::new_current_thread().build().map_err(|e| e.to_string())?;
            Ok::<_, String>(executor.block_on(async {
                let mut interp = Interpreter::new(ir, runtime);
                interp.hold_rules_within(value).await
            }))
        });
        match check.map(|thread| thread.join()) {
            Ok(Ok(Ok(outcome))) => outcome,
            Ok(Ok(Err(why))) => Err(cannot_start(why)),
            Ok(Err(_)) => Err(cannot_start("the check stopped unexpectedly".into())),
            Err(e) => Err(cannot_start(e.to_string())),
        }
    })
}

impl<'ir> Interpreter<'ir> {
    /// Run every calc rule inside `value`, outermost first.
    fn hold_rules_within<'a>(&'a mut self, value: &'a Value) -> futures::future::BoxFuture<'a, Result<(), InterpError>> {
        Box::pin(async move {
            let span = Span::new(0, 0);
            // A value of a type this program does not know cannot be shown
            // to hold its rules, and is refused: never passed unchecked.
            let unknown = |what: &str| InterpError::new(InterpErrorKind::Other(format!("the rules of a decoded `{what}` could not be checked: its type is not in this program")), span);
            match value {
                Value::Struct(record) => {
                    let declared = self.types_by_id.get(&record.type_id()).copied().ok_or_else(|| unknown(record.type_name()))?;
                    for field in &declared.fields {
                        let Some(inner) = record.get_field(&field.name) else { continue };
                        if field.refinement.as_ref().is_some_and(|r| r.calc().is_some()) {
                            self.hold_field(&declared.name, field, &inner, span).await?;
                        }
                        self.hold_rules_within(&inner).await?;
                    }
                }
                Value::Enum(variant) => {
                    let declared = self.types_by_id.get(&variant.type_id()).copied().ok_or_else(|| unknown(variant.type_name()))?;
                    let shape = declared.variants.iter().find(|shape| shape.name == variant.variant_name()).ok_or_else(|| unknown(variant.variant_name()))?;
                    for (field, inner) in shape.fields.iter().zip(variant.fields_cloned()) {
                        if field.refinement.as_ref().is_some_and(|r| r.calc().is_some()) {
                            self.hold_field(&shape.name, field, &inner, span).await?;
                        }
                        self.hold_rules_within(&inner).await?;
                    }
                }
                Value::List(items) => {
                    for item in items.iter_cloned() {
                        self.hold_rules_within(&item).await?;
                    }
                }
                Value::Map(entries) => {
                    for (key, entry) in entries.entries_cloned() {
                        self.hold_rules_within(&key).await?;
                        self.hold_rules_within(&entry).await?;
                    }
                }
                Value::OptionSome(inner) | Value::ResultOk(inner) | Value::ResultErr(inner) => {
                    let inner = inner.get();
                    self.hold_rules_within(&inner).await?;
                }
                Value::Grounded(grounded) => {
                    let inner = grounded.inner.get();
                    self.hold_rules_within(&inner).await?;
                }
                // A scalar holds no record, so no rule.
                _ => {}
            }
            Ok(())
        })
    }
}

/// Decode a value and hold it to its calc rules, as one step. `decode`
/// runs with the decoders leaving calc rules to this function, which
/// runs them on what it returns before handing it on, so a value can
/// never be decoded that way and then used unchecked.
///
/// A decode error is `decode`'s own; a refused rule is the
/// [`InterpError`], with the field and the author's message.
pub fn decode_holding_rules<E>(
    ir: &corvid_ir::IrFile,
    runtime: &corvid_runtime::Runtime,
    decode: impl FnOnce() -> Result<Value, E>,
) -> Result<Result<Value, E>, InterpError> {
    let decoded = match corvid_public_json::leaving_calc_rules_to_the_caller(decode) {
        Ok(value) => value,
        Err(error) => return Ok(Err(error)),
    };
    hold_decoded(ir, runtime, &decoded)?;
    Ok(Ok(decoded))
}

/// [`decode_holding_rules`] for a decode that gives several values at
/// once, such as an action's inputs. `runtime` is the program's when the
/// caller has one; a rule only computes, so without one a plain runtime
/// is made, and only when the program has a rule to run.
pub fn decode_all_holding_rules<E>(
    ir: &corvid_ir::IrFile,
    runtime: Option<&corvid_runtime::Runtime>,
    decode: impl FnOnce() -> Result<Vec<Value>, E>,
) -> Result<Result<Vec<Value>, E>, InterpError> {
    let decoded = match corvid_public_json::leaving_calc_rules_to_the_caller(decode) {
        Ok(values) => values,
        Err(error) => return Ok(Err(error)),
    };
    if has_calc_rules(ir) {
        let plain;
        let runtime = match runtime {
            Some(runtime) => runtime,
            None => {
                plain = corvid_runtime::Runtime::builder().build();
                &plain
            }
        };
        for value in &decoded {
            hold_decoded(ir, runtime, value)?;
        }
    }
    Ok(Ok(decoded))
}
