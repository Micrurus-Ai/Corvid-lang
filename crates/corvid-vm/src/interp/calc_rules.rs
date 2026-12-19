//! Holding a value to its field's refinement where the interpreter makes
//! one: a range by the shared rule, a calc by running it (calc
//! refinements, `docs/proposals/calc-refinements.md`).
//!
//! A calc rule is a calc the program declares: `sku: String where
//! valid_sku`. Every value of the field satisfies it, so each place a
//! record or a variant is built, or a field assigned, comes here. The
//! rule runs under a budget of rounds and with little room to nest calls, so
//! a rule that loops or recurses on some value ends that run with an
//! error and can neither hang it nor overflow the interpreter's stack.

use super::{hold_refinement, BudgetUnit, Interpreter, BUDGETED_CALL_DEPTH};
use crate::conv::value_to_json;
use crate::errors::{InterpError, InterpErrorKind};
use crate::value::Value;
use corvid_ast::{CalcRule, Refinement, Span};
use corvid_ir::IrField;
use corvid_resolve::DefId;
use std::sync::atomic::AtomicU64;
use std::sync::Arc;

/// Rounds one rule may use on one value, when it runs in a program: one
/// for each function body entered and each pass of a loop, as native
/// code counts them (`corvid_runtime::ffi_bridge::rule_budget`).
const RULE_STEPS: u64 = CalcRule::ROUNDS;
/// Calls a rule may nest, when it runs in a program. A rule runs on
/// whatever thread the program is on, whose stack is not sized for deep
/// recursion as the compiler's evaluation thread is.
const RULE_CALL_DEPTH: u32 = CalcRule::CALL_DEPTH;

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
            .ok_or_else(|| InterpError::new(InterpErrorKind::Other(corvid_ast::calc_rule_not_compiled(&slot, &rule.name)), span))?;

        let mut sub = Interpreter::new(self.ir, self.runtime);
        sub.mock_tools = self.mock_tools.clone();
        // Inside the compiler's own evaluation the rule spends that
        // evaluation's steps and depth. In a program it gets its own.
        match &self.step_budget {
            Some(budget) => {
                sub.step_budget = Some(Arc::clone(budget));
                sub.budget_unit = self.budget_unit;
                sub.call_depth = self.call_depth + 1;
            }
            None => {
                sub.step_budget = Some(Arc::new(AtomicU64::new(RULE_STEPS)));
                sub.budget_unit = BudgetUnit::Rounds;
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
            Err(error) if matches!(error.kind, InterpErrorKind::StepLimit) => {
                Err(InterpError::new(InterpErrorKind::Other(corvid_ast::calc_rule_did_not_finish(&slot, &rule.name)), span))
            }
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
pub fn hold_decoded(ir: &corvid_ir::IrFile, runtime: &corvid_runtime::Runtime, value: &Value) -> Result<(), InterpError> {
    match hold_decoded_every(ir, runtime, value, "")?.into_iter().next() {
        Some(first) => Err(first.error),
        None => Ok(()),
    }
}

/// A value a calc rule refused, and where it sits in what was sent.
#[derive(Debug, Clone)]
pub struct RuleRefusal {
    /// The value's place in what was sent, named as the decoder names a
    /// place (`lines[1].sku`), never by the type that declares the field.
    pub path: String,
    /// The refusal, as `RuleRefused`.
    pub error: InterpError,
}

impl RuleRefusal {
    /// This refusal as an entry of a refusal's `refused` list, in the one
    /// shape every entry has: `path`, `message`, `found` and `rule`
    /// (docs/proposals/one-answer-for-every-refused-value.md). `message`
    /// is the author's own words when the rule has `else "..."`.
    pub fn entry(&self) -> serde_json::Value {
        match self.refused_by_rule() {
            Some(refused) => refused.entry(),
            None => serde_json::json!({ "path": self.path, "message": self.error.kind.to_string(), "found": "", "rule": "" }),
        }
    }

    /// This refusal in the shape every engine reports one in, when it is a
    /// rule's refusal.
    pub fn refused_by_rule(&self) -> Option<corvid_public_json::calc_rule_answers::RefusedByRule> {
        let InterpErrorKind::RuleRefused { slot, rule, message, value } = &self.error.kind else { return None };
        Some(corvid_public_json::calc_rule_answers::RefusedByRule {
            path: self.path.clone(),
            slot: slot.clone(),
            rule: rule.clone(),
            message: message.clone(),
            found: value.clone(),
        })
    }
}

/// Every value inside `value` that a calc rule refuses, in the order the
/// value is read, each at its path under `root`. At most
/// [`corvid_public_json::MOST_REFUSED`] are reported: past that the
/// check stops, so a hostile value cannot make it run rules without end.
/// An `Err` is a rule that could not be run, which is the server's
/// failure and not the sender's.
///
/// It blocks, on a thread of its own, so it may be called from where
/// the decoders are called: inside an async runtime or outside one.
pub fn hold_decoded_every(ir: &corvid_ir::IrFile, runtime: &corvid_runtime::Runtime, value: &Value, root: &str) -> Result<Vec<RuleRefusal>, InterpError> {
    if !has_calc_rules(ir) {
        return Ok(Vec::new());
    }
    on_a_thread_for_rules(|executor| {
        executor.block_on(async {
            let mut interp = Interpreter::new(ir, runtime);
            let mut path = root.to_string();
            let mut refused = Vec::new();
            interp.hold_rules_within(value, &mut path, &mut refused).await.map(|()| refused)
        })
    })
}

/// A check of decoded values that could not be made: the server's failure.
fn could_not_check(why: String) -> InterpError {
    InterpError::new(InterpErrorKind::Other(format!("the rules of a decoded value could not be checked: {why}")), Span::new(0, 0))
}

/// Run `check` on a thread of its own with an executor of its own, so
/// rules can be run from where the decoders are called: inside an async
/// runtime or outside one.
fn on_a_thread_for_rules<T: Send>(check: impl FnOnce(&tokio::runtime::Runtime) -> Result<T, InterpError> + Send) -> Result<T, InterpError> {
    std::thread::scope(|scope| {
        let check = std::thread::Builder::new().name("corvid-calc-rules".into()).spawn_scoped(scope, || {
            let executor = tokio::runtime::Builder::new_current_thread().build().map_err(|e| e.to_string())?;
            Ok::<_, String>(check(&executor))
        });
        match check.map(|thread| thread.join()) {
            Ok(Ok(Ok(outcome))) => outcome,
            Ok(Ok(Err(why))) => Err(could_not_check(why)),
            Ok(Err(_)) => Err(could_not_check("the check stopped unexpectedly".into())),
            Err(e) => Err(could_not_check(e.to_string())),
        }
    })
}

/// A value a calc rule refused in something the decoder refused too, and
/// its place among the decoder's refusals.
#[derive(Debug, Clone)]
struct Placed {
    /// How many of the decoder's refusals come before it, in the order
    /// what was sent is read.
    after: usize,
    refusal: RuleRefusal,
}

/// The values calc rules refused in something that did not decode. The
/// decoder's error names the values it refused; these are the others, so
/// one answer names every refused value, whichever kind of rule refused
/// it.
#[derive(Debug, Clone, Default)]
pub struct AlsoRefused(Vec<Placed>);

impl AlsoRefused {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The refusals, in the order what was sent is read.
    pub fn refusals(&self) -> impl Iterator<Item = &RuleRefusal> {
        self.0.iter().map(|placed| &placed.refusal)
    }

    /// Put an entry for each into `refused`, the decoder's own list of the
    /// values it refused, each where the order what was sent is read
    /// puts it. The list keeps at most
    /// [`corvid_public_json::MOST_REFUSED`] entries.
    pub fn add_to(&self, refused: &mut Vec<serde_json::Value>) {
        if self.0.is_empty() {
            return;
        }
        let decoders = std::mem::take(refused);
        let mut ours = self.0.iter().peekable();
        for (index, entry) in decoders.into_iter().enumerate() {
            while let Some(placed) = ours.next_if(|placed| placed.after <= index) {
                refused.push(placed.refusal.entry());
            }
            refused.push(entry);
        }
        refused.extend(ours.map(|placed| placed.refusal.entry()));
        refused.truncate(corvid_public_json::MOST_REFUSED);
    }

    /// [`AlsoRefused::add_to`] the `refused` list of `answer`, the body
    /// that answers a refused request; the list is made when the answer
    /// has none.
    pub fn add_to_answer(&self, answer: &mut serde_json::Value) {
        if self.0.is_empty() || !answer.is_object() {
            return;
        }
        let mut refused = match answer["refused"].take() {
            serde_json::Value::Array(entries) => entries,
            _ => Vec::new(),
        };
        self.add_to(&mut refused);
        answer["refused"] = serde_json::Value::Array(refused);
    }
}

/// Something that did not decode: the decoder's error, as it has always
/// been, and the values in what was sent that calc rules refuse.
#[derive(Debug, Clone)]
pub struct Undecoded<E> {
    pub error: E,
    pub by_rules: AlsoRefused,
}

/// Run the rule of each value a failed decode passed over, on the value
/// alone: what it holds was passed over, and is listed, in its own right.
/// A value the decoder refused is not among them, since it never decoded.
fn hold_passed_over(ir: &corvid_ir::IrFile, runtime: &corvid_runtime::Runtime, passed: &[corvid_public_json::PassedOver]) -> Result<AlsoRefused, InterpError> {
    if passed.is_empty() {
        return Ok(AlsoRefused::default());
    }
    on_a_thread_for_rules(|executor| {
        executor.block_on(async {
            let types: std::collections::HashMap<DefId, &corvid_ir::IrType> = ir.types.iter().map(|ty| (ty.id, ty)).collect();
            let mut interp = Interpreter::new(ir, runtime);
            let mut also = Vec::new();
            for one in passed {
                // The decoder read this JSON as the field's type a moment
                // ago, so it reads again; if it does not, the rule cannot
                // be run, and that is said.
                let value = corvid_public_json::leaving_calc_rules_to_the_caller(|| {
                    crate::public_json::decode_public_json(&one.raw, &one.field.ty, &types, corvid_public_json::UnknownFields::Ignore)
                })
                .map_err(|error| could_not_check(format!("`{}` did not read again as its type: {}", one.path, error.message())))?;
                let mut refused = Vec::new();
                hold_one(interp.hold_field(&one.owner, &one.field, &value, Span::new(0, 0)).await, &one.path, &mut refused)?;
                also.extend(refused.into_iter().map(|refusal| Placed { after: one.refused_before, refusal }));
            }
            Ok(AlsoRefused(also))
        })
    })
}

impl<'ir> Interpreter<'ir> {
    /// Run every calc rule inside `value`, outermost first, adding each
    /// value a rule refuses to `refused` at its place. `path` is where
    /// `value` sits, named as the decoder names it
    /// ([`corvid_public_json::push_path_key`]); it is left as it was found.
    fn hold_rules_within<'a>(&'a mut self, value: &'a Value, path: &'a mut String, refused: &'a mut Vec<RuleRefusal>) -> futures::future::BoxFuture<'a, Result<(), InterpError>> {
        use corvid_public_json::{push_path_key, MOST_REFUSED};
        Box::pin(async move {
            if refused.len() >= MOST_REFUSED {
                return Ok(());
            }
            let span = Span::new(0, 0);
            let mark = path.len();
            // A value of a type this program does not know cannot be shown
            // to hold its rules, and is refused: never passed unchecked.
            let unknown = |what: &str| InterpError::new(InterpErrorKind::Other(format!("the rules of a decoded `{what}` could not be checked: its type is not in this program")), span);
            match value {
                Value::Struct(record) => {
                    let declared = self.types_by_id.get(&record.type_id()).copied().ok_or_else(|| unknown(record.type_name()))?;
                    for field in &declared.fields {
                        if refused.len() >= MOST_REFUSED {
                            break;
                        }
                        let Some(inner) = record.get_field(&field.name) else { continue };
                        push_path_key(path, field.key());
                        if field.refinement.as_ref().is_some_and(|r| r.calc().is_some()) {
                            let held = self.hold_field(&declared.name, field, &inner, span).await;
                            hold_one(held, path, refused)?;
                        }
                        self.hold_rules_within(&inner, path, refused).await?;
                        path.truncate(mark);
                    }
                }
                Value::Enum(variant) => {
                    let declared = self.types_by_id.get(&variant.type_id()).copied().ok_or_else(|| unknown(variant.type_name()))?;
                    let shape = declared.variants.iter().find(|shape| shape.name == variant.variant_name()).ok_or_else(|| unknown(variant.variant_name()))?;
                    push_path_key(path, "fields");
                    let fields_mark = path.len();
                    for (position, (field, inner)) in shape.fields.iter().zip(variant.fields_cloned()).enumerate() {
                        if refused.len() >= MOST_REFUSED {
                            break;
                        }
                        path.push_str(&format!("[{position}]"));
                        if field.refinement.as_ref().is_some_and(|r| r.calc().is_some()) {
                            let held = self.hold_field(&shape.name, field, &inner, span).await;
                            hold_one(held, path, refused)?;
                        }
                        self.hold_rules_within(&inner, path, refused).await?;
                        path.truncate(fields_mark);
                    }
                    path.truncate(mark);
                }
                Value::List(items) => {
                    for (index, item) in items.iter_cloned().into_iter().enumerate() {
                        path.push_str(&format!("[{index}]"));
                        self.hold_rules_within(&item, path, refused).await?;
                        path.truncate(mark);
                    }
                }
                Value::Map(entries) => {
                    // As the decoder reads a map: an object by its text keys,
                    // or a list of `[key, value]` pairs.
                    for (index, (key, entry)) in entries.entries_cloned().into_iter().enumerate() {
                        if let Value::String(name) = &key {
                            push_path_key(path, &name.to_string());
                        } else {
                            path.push_str(&format!("[{index}][0]"));
                            self.hold_rules_within(&key, path, refused).await?;
                            path.truncate(mark);
                            path.push_str(&format!("[{index}][1]"));
                        }
                        self.hold_rules_within(&entry, path, refused).await?;
                        path.truncate(mark);
                    }
                }
                Value::OptionSome(inner) => {
                    let inner = inner.get();
                    self.hold_rules_within(&inner, path, refused).await?;
                }
                Value::ResultOk(inner) | Value::ResultErr(inner) => {
                    push_path_key(path, if matches!(value, Value::ResultOk(_)) { "ok" } else { "err" });
                    let inner = inner.get();
                    self.hold_rules_within(&inner, path, refused).await?;
                    path.truncate(mark);
                }
                Value::Grounded(grounded) => {
                    let inner = grounded.inner.get();
                    self.hold_rules_within(&inner, path, refused).await?;
                }
                // A scalar holds no record, so no rule.
                _ => {}
            }
            Ok(())
        })
    }
}

/// Keep a rule's refusal of the value at `path`; any other failure (a
/// rule that could not run) ends the check.
fn hold_one(held: Result<(), InterpError>, path: &str, refused: &mut Vec<RuleRefusal>) -> Result<(), InterpError> {
    match held {
        Ok(()) => Ok(()),
        Err(error) if matches!(error.kind, InterpErrorKind::RuleRefused { .. }) => {
            refused.push(RuleRefusal { path: path.to_string(), error });
            Ok(())
        }
        Err(error) => Err(error),
    }
}

/// What a decoded value's rules refused: the first refusal, as it has
/// always been reported, and every refusal with its place. A rule that
/// could not be run is `first` alone, with `every` empty: it is the
/// server's failure, and says nothing about what was sent.
#[derive(Debug, Clone)]
pub struct RulesRefused {
    pub first: InterpError,
    pub every: Vec<RuleRefusal>,
}

impl RulesRefused {
    fn from_check(outcome: Result<Vec<RuleRefusal>, InterpError>) -> Result<(), Self> {
        match outcome {
            Ok(every) => match every.first() {
                Some(first) => Err(Self { first: first.error.clone(), every }),
                None => Ok(()),
            },
            Err(first) => Err(Self { first, every: Vec::new() }),
        }
    }

    /// The `refused` list these refusals are, one entry each.
    pub fn refused_json(&self) -> serde_json::Value {
        serde_json::Value::Array(self.every.iter().map(RuleRefusal::entry).collect())
    }
}

impl std::fmt::Display for RulesRefused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(&self.first, f)
    }
}

/// Decode a value and hold it to its calc rules, as one step. `decode`
/// runs with the decoders leaving calc rules to this function, which
/// runs them on what it returns before handing it on, so a value can
/// never be decoded that way and then used unchecked.
///
/// A decode error is `decode`'s own; refused rules are [`RulesRefused`]:
/// every value a rule refused, at its place in what was sent.
///
/// When the decode fails, the rules are still run on each value that did
/// decode, and what they refuse comes with the error ([`Undecoded`]): the
/// answer names every refused value, not only those the decoder refused.
pub fn decode_holding_rules<E>(
    ir: &corvid_ir::IrFile,
    runtime: &corvid_runtime::Runtime,
    decode: impl FnOnce() -> Result<Value, E>,
) -> Result<Result<Value, Undecoded<E>>, RulesRefused> {
    let decoded = match corvid_public_json::leaving_calc_rules_and_listing_them(decode) {
        (Ok(value), _) => value,
        (Err(error), passed) => return undecoded(error, hold_passed_over(ir, runtime, &passed)),
    };
    RulesRefused::from_check(hold_decoded_every(ir, runtime, &decoded, ""))?;
    Ok(Ok(decoded))
}

/// A failed decode with what the rules refused beside it; a rule that
/// could not be run is the server's failure, as for a value that decoded.
fn undecoded<T, E>(error: E, held: Result<AlsoRefused, InterpError>) -> Result<Result<T, Undecoded<E>>, RulesRefused> {
    match held {
        Ok(by_rules) => Ok(Err(Undecoded { error, by_rules })),
        Err(first) => Err(RulesRefused { first, every: Vec::new() }),
    }
}

/// [`decode_holding_rules`] for a decode that gives several values at
/// once, such as an action's inputs. `places` names where each value sits
/// in what was sent: an action's parameter names, or nothing for one
/// value that is the whole input. `runtime` is the program's when the
/// caller has one; a rule only computes, so without one a plain runtime
/// is made, and only when the program has a rule to run.
pub fn decode_all_holding_rules<E>(
    ir: &corvid_ir::IrFile,
    runtime: Option<&corvid_runtime::Runtime>,
    places: &[String],
    decode: impl FnOnce() -> Result<Vec<Value>, E>,
) -> Result<Result<Vec<Value>, Undecoded<E>>, RulesRefused> {
    let (decoded, passed) = corvid_public_json::leaving_calc_rules_and_listing_them(decode);
    if has_calc_rules(ir) {
        let plain;
        let runtime = match runtime {
            Some(runtime) => runtime,
            None => {
                plain = corvid_runtime::Runtime::builder().build();
                &plain
            }
        };
        let decoded = match decoded {
            Ok(values) => values,
            Err(error) => return undecoded(error, hold_passed_over(ir, runtime, &passed)),
        };
        let mut every = Vec::new();
        for (index, value) in decoded.iter().enumerate() {
            let place = places.get(index).map_or("", String::as_str);
            match hold_decoded_every(ir, runtime, value, place) {
                Ok(refused) => every.extend(refused),
                failed => return Err(RulesRefused::from_check(failed).expect_err("a rule that could not run")),
            }
        }
        every.truncate(corvid_public_json::MOST_REFUSED);
        RulesRefused::from_check(Ok(every))?;
        return Ok(Ok(decoded));
    }
    Ok(decoded.map_err(|error| Undecoded { error, by_rules: AlsoRefused::default() }))
}
