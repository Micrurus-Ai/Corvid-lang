//! Statement + block + approve tracking.
//!
//! Walks every statement in a block body, tracking control-flow
//! side effects (let-bind types, approve-stack additions, yield
//! legality, return type matches, effect-frontier bumps).
//!
//! Extracted from `checker.rs` as part of Phase 20i responsibility
//! decomposition.

use super::{Approval, Checker};
use crate::errors::{TypeError, TypeErrorKind};
use crate::types::Type;
use corvid_ast::{Block, Expr, Stmt, WeakEffect};
use corvid_resolve::Binding;

impl<'a> Checker<'a> {
    /// Check a body that answers a call: an agent's, a `calc`'s, a route's,
    /// a fixture's or a mock's.
    pub(super) fn check_block(&mut self, b: &Block) {
        self.check_block_then(b, |checker| checker.check_body_answers(b));
    }

    /// Check a body, then `after` as if it were the body's last lines: a
    /// test's assertions read the names its body bound.
    pub(super) fn check_block_then(&mut self, b: &Block, after: impl FnOnce(&mut Self)) {
        let single = self.single_writes(b);
        let outer_flow = self.flow_enter_body();
        self.check_statements(b, Some(&single));
        after(self);
        self.flow_leave_body(outer_flow);
    }

    pub(super) fn check_nested_block(&mut self, b: &Block) {
        self.check_statements(b, None);
    }

    fn check_statements(&mut self, b: &Block, single: Option<&std::collections::HashSet<corvid_resolve::LocalId>>) {
        // Save approval-stack depth so approvals don't leak out of this block.
        let saved_depth = self.approvals.len();
        // Bound lambdas put off until a statement, `(lambda, statement)`:
        // their calls read locals bound after them (`lambda_check.rs`).
        // Each keeps the names that held a value where it is written: a
        // lambda captures what its body reads when it is made, so a read
        // of a name bound after it has no value (`value_before_read.rs`).
        let mut waiting: Vec<(usize, usize, super::value_before_read::FlowState)> = Vec::new();
        for (i, stmt) in b.stmts.iter().enumerate() {
            while let Some(at) = waiting.iter().position(|(_, until, _)| *until == i) {
                let (lambda, _, written_at) = waiting.remove(at);
                self.note_bound_lambda_params(&b.stmts[lambda], &b.stmts[i..]);
                let now = self.flow_snapshot();
                self.flow_restore(written_at);
                self.check_stmt(&b.stmts[lambda]);
                self.flow_restore_adding(now);
            }
            if let Some(single) = single {
                self.record_constant(stmt, single);
            }
            if let Some(wait) = self.bound_lambda_waits(stmt, &b.stmts[i + 1..]) {
                waiting.push((i, i + 1 + wait, self.flow_snapshot()));
                continue;
            }
            self.note_bound_lambda_params(stmt, &b.stmts[i + 1..]);
            self.check_stmt(stmt);
        }
        self.approvals.truncate(saved_depth);
    }

    pub(super) fn check_stmt(&mut self, s: &Stmt) {
        match s {
            Stmt::Let {
                name, ty, value, ..
            } => {
                // Slice 45q: the two known inference limits, made
                // visible. `[]` and bare `None` without an
                // annotation bind Unknown inner types; downstream
                // checks weaken silently.
                if ty.is_none() {
                    let construct_hint = match value {
                        corvid_ast::Expr::List { items, .. } if items.is_empty() => Some((
                            "an empty list literal `[]`".to_string(),
                            format!("{}: List<T> = []", name.name),
                        )),
                        corvid_ast::Expr::Ident { name: n, .. } if n.name == "None" => Some((
                            "a bare `None`".to_string(),
                            format!("{}: Option<T> = None", name.name),
                        )),
                        _ => None,
                    };
                    if let Some((construct, hint)) = construct_hint {
                        self.warnings.push(crate::errors::TypeWarning::new(
                            crate::errors::TypeWarningKind::InferenceNeedsAnnotation {
                                binding: name.name.clone(),
                                construct,
                                hint,
                            },
                            s.span(),
                        ));
                    }
                }
                let explicit_ty = ty.as_ref().map(|t| self.type_ref_to_type(t));
                // A local with a written function type, `f: (Int) -> Int =
                // fn (n) -> lookup(n)`, may hold a function that does
                // things: it is in the body that wrote the lambda, where
                // its calls count, as an unwritten type would be. When it
                // does, its type says so from here on, so it goes nowhere a
                // function type promises none.
                let admitting_ty = explicit_ty.as_ref().map(Type::admitting_function_effects);
                let value_ty = self.check_expr_as(value, admitting_ty.as_ref());
                let local_ty = match ty {
                    Some(_) if value_ty.holds_function_with_effects() => admitting_ty.expect("explicit let type already computed"),
                    Some(_) => explicit_ty.expect("explicit let type already computed"),
                    None => value_ty.clone(),
                };
                if !value_ty.is_assignable_to(&local_ty) {
                    self.errors.push(TypeError::new(
                        self.mismatch(&local_ty, &value_ty, format!("assignment to `{}`", name.name)),
                        value.span(),
                    ));
                }
                self.record_if_grounded_coercion(&value_ty, &local_ty, value.span());
                if let Some(Binding::Local(local_id)) = self.bindings.get(&name.span) {
                    self.update_weak_local_on_assignment(*local_id, value, &local_ty);
                    self.track_browser_model(*local_id, value);
                    self.note_same_place(*local_id, value);
                    self.note_amount_binding(*local_id, value, &local_ty);
                    self.bind_local(*local_id, &name.name, local_ty, name.span);
                }
            }
            Stmt::Return { value, status: Some(status), span } => {
                self.check_refusal_return(*status, value.as_ref(), *span);
                self.flow_end_path();
            }
            Stmt::Return { value, span, .. } => {
                let got = match value {
                    Some(e) => {
                        let expected = self.current_return.clone();
                        self.check_expr_as(e, expected.as_ref())
                    }
                    None => Type::Nothing,
                };
                if let Some(expected) = self.current_return.clone() {
                    // `return doc + note` or `return doc.replace("x", note)`
                    // from a `-> Grounded<T>` agent: say which value has no
                    // source.
                    let unsourced = match value {
                        Some(e) if matches!(expected, Type::Grounded(_)) => self.unsourced_operands.get(&e.span()).copied(),
                        _ => None,
                    };
                    if !got.is_assignable_to(&expected) {
                        self.errors.push(match unsourced {
                            Some(operand) => TypeError::new(
                                TypeErrorKind::OperandWithoutSource { expected: self.type_name(&expected) },
                                operand,
                            ),
                            // Two types with one name are told apart, as an
                            // argument's are.
                            None if self.only_effects_differ(&expected, &got) || self.same_name_apart(&expected, &got).is_some() => TypeError::new(
                                self.mismatch(&expected, &got, "the value returned".into()),
                                *span,
                            ),
                            None => TypeError::new(
                                TypeErrorKind::ReturnTypeMismatch {
                                    expected: self.type_name(&expected),
                                    got: self.type_name(&got),
                                },
                                *span,
                            ),
                        });
                    } else if matches!((&got, &expected), (Type::Stream(_), Type::Stream(_))) {
                        self.saw_stream_output = true;
                    }
                    if let Some(e) = value {
                        self.record_if_grounded_coercion(&got, &expected, e.span());
                    }
                }
                self.flow_end_path();
            }
            Stmt::If {
                cond,
                then_block,
                else_block,
                ..
            } => {
                let cond_ty = self.check_expr(cond);
                // D2: control-flow conditions accept `Grounded<Bool>` —
                // branching consumes the bool to pick a path, it does
                // not emit a laundered value, so contagion through `if`
                // is not required (and `&&` / `||` stay out of scope per
                // D1). D5: record the condition span when grounded so
                // IR lowering inserts a visible `UnwrapGrounded` at the
                // condition — the bool is destroyed by the branch, not
                // propagated, but `@grounded_pure` still has to see the
                // discard.
                //
                // Tainted methods TM-1: a `Tainted<Bool>` decides a branch
                // too. What it chooses may not hold a call that needs
                // approval, which `untrusted_branch` carries to the sink.
                if !matches!(cond_ty.bare(), Type::Bool | Type::Unknown) {
                    self.errors.push(TypeError::new(
                        TypeErrorKind::TypeMismatch {
                            expected: "Bool".into(),
                            got: self.type_name(&cond_ty),
                            context: "`if` condition".into(),
                        },
                        cond.span(),
                    ));
                }
                self.record_condition(cond_ty.untainted(), cond.span());
                let chosen_by_untrusted = matches!(cond_ty, Type::Tainted(_));
                let outer_branch = self.untrusted_branch;
                if chosen_by_untrusted {
                    self.untrusted_branch = Some(cond.span());
                }
                let entry_frontier = self.effect_frontier;
                let entry_weak_refresh = self.weak_refresh.clone();
                let entry_flow = self.flow_snapshot();

                self.effect_frontier = entry_frontier;
                self.weak_refresh = entry_weak_refresh.clone();
                self.check_block_inside(super::branch_bindings::BlockKind::If, then_block);
                let then_frontier = self.effect_frontier;
                let then_refresh = self.weak_refresh.clone();
                let then_flow = self.flow_snapshot();

                let (else_frontier, else_refresh) = if let Some(b) = else_block {
                    self.effect_frontier = entry_frontier;
                    self.weak_refresh = entry_weak_refresh.clone();
                    self.flow_restore(entry_flow);
                    self.check_block_inside(super::branch_bindings::BlockKind::Else, b);
                    let else_flow = self.flow_snapshot();
                    use super::value_before_read::Gap;
                    self.flow_join(vec![(then_flow, Gap::Then), (else_flow, Gap::Else)]);
                    (self.effect_frontier, self.weak_refresh.clone())
                } else {
                    use super::value_before_read::Gap;
                    self.flow_join(vec![(then_flow, Gap::IfFalse), (entry_flow, Gap::IfFalse)]);
                    (entry_frontier, entry_weak_refresh.clone())
                };

                self.effect_frontier = then_frontier.merge_max(else_frontier);
                self.weak_refresh =
                    self.merge_weak_refresh(&entry_weak_refresh, &then_refresh, &else_refresh);
                // A branch that can leave its block decides whether the
                // rest runs: after `if page.contains("x"): return`, what
                // follows runs only because of what the page said. So the
                // mark stays: to the end of the agent after a `return`,
                // and to the end of the enclosing loop after a `break` or
                // `continue`, where the loop takes it off. Otherwise it
                // ends with the branch.
                let leaves = |block: &Block| block_can_leave(block, true);
                if chosen_by_untrusted && !(leaves(then_block) || else_block.as_ref().is_some_and(leaves)) {
                    self.untrusted_branch = outer_branch;
                }
            }
            Stmt::Yield { value, span } => {
                let yielded = self.check_expr(value);
                if !self.in_agent_body {
                    self.errors
                        .push(TypeError::new(TypeErrorKind::YieldOutsideAgent, *span));
                    return;
                }
                match self.current_return.clone() {
                    Some(Type::Stream(inner)) => {
                        self.saw_stream_output = true;
                        if !yielded.is_assignable_to(&inner) {
                            self.errors.push(TypeError::new(
                                TypeErrorKind::YieldReturnTypeMismatch {
                                    expected: self.type_name(&inner),
                                    got: self.type_name(&yielded),
                                },
                                value.span(),
                            ));
                        }
                        self.record_if_grounded_coercion(&yielded, &inner, value.span());
                    }
                    Some(other) => {
                        self.errors.push(TypeError::new(
                            TypeErrorKind::YieldRequiresStreamReturn {
                                declared: self.type_name(&other),
                            },
                            *span,
                        ));
                    }
                    None => {
                        self.errors
                            .push(TypeError::new(TypeErrorKind::YieldOutsideAgent, *span));
                    }
                }
            }
            Stmt::For {
                var, iter, body, ..
            } => {
                let iter_ty = self.check_expr(iter);
                // Derive the loop variable's type from the iterable.
                // Lists iterate their element type; Strings iterate
                // chars (which Corvid currently models as String).
                //
                // An item of an untrusted or a grounded list is untrusted
                // or grounded itself. The wrapper was once dropped here:
                // the variable of a loop over a `Tainted<List<T>>` had no
                // type at all, so untrusted text read out of a list
                // reached a dangerous call's arguments unchecked.
                let untrusted = matches!(iter_ty, Type::Tainted(_));
                let unwrapped = iter_ty.untainted();
                let grounded = matches!(unwrapped, Type::Grounded(_));
                let uncertain = matches!(unwrapped, Type::Uncertain(_));
                let var_ty = match unwrapped.bare() {
                    Type::List(elem) => (**elem).clone(),
                    Type::Stream(elem) => (**elem).clone(),
                    Type::String => Type::String,
                    Type::Unknown => Type::Unknown,
                    _other => Type::Unknown,
                };
                let var_ty = match var_ty {
                    Type::Unknown => Type::Unknown,
                    item if grounded => crate::builtin_methods::grounded_method_result(item),
                    item if uncertain => item.uncertain(),
                    item => item,
                };
                let var_ty = match var_ty {
                    Type::Unknown => Type::Unknown,
                    item if untrusted && !matches!(item, Type::Tainted(_)) => Type::Tainted(Box::new(item)),
                    item => item,
                };
                // The body may run zero times: what it binds, the loop
                // variable too, has no value after the loop.
                let entry_flow = self.flow_enter_loop();
                if let Some(Binding::Local(local_id)) = self.bindings.get(&var.span) {
                    self.flow_give_value(*local_id);
                    self.local_types.insert(*local_id, var_ty);
                }
                // How many times the body runs is what the untrusted list
                // says, so the body is chosen by untrusted data (TM-1), as
                // a `while` on an untrusted condition is.
                let outer_branch = self.untrusted_branch;
                if untrusted {
                    self.untrusted_branch = Some(iter.span());
                }
                let entry_frontier = self.effect_frontier;
                let entry_weak_refresh = self.weak_refresh.clone();
                self.loop_depth += 1;
                self.check_block_inside(super::branch_bindings::BlockKind::For, body);
                self.loop_depth -= 1;
                self.flow_leave_loop(entry_flow, "`for` loop", false);
                // The influence of anything in the body ends with the loop,
                // unless the body can `return`: a `break` or `continue`
                // an untrusted value chose decides what the rest of the
                // loop does, and nothing after it.
                if !block_can_leave(body, false) {
                    self.untrusted_branch = outer_branch;
                }
                let body_frontier = self.effect_frontier;
                let body_refresh = self.weak_refresh.clone();
                self.effect_frontier = entry_frontier.merge_max(body_frontier);
                self.weak_refresh = self.merge_weak_refresh(
                    &entry_weak_refresh,
                    &entry_weak_refresh,
                    &body_refresh,
                );
            }
            Stmt::Parallel { arms, .. } => {
                for arm in arms {
                    // v1 rule: the RHS must be a call to a
                    // tool/prompt/agent/fn — the concurrent unit is
                    // the effectful call; wrap richer logic in an
                    // agent. Stream-returning calls are rejected
                    // (join semantics for streams are post-v1).
                    let is_call = matches!(&arm.call, corvid_ast::Expr::Call { .. });
                    if !is_call {
                        self.errors.push(TypeError::new(
                            TypeErrorKind::ParallelArmInvalid {
                                arm: arm.name.name.clone(),
                                message: "each arm must be `name = call(...)` — wrap richer logic in an agent and call it".into(),
                            },
                            arm.span,
                        ));
                    }
                    let ty = self.check_expr(&arm.call);
                    if matches!(ty.bare(), Type::Stream(_)) {
                        self.errors.push(TypeError::new(
                            TypeErrorKind::ParallelArmInvalid {
                                arm: arm.name.name.clone(),
                                message: "stream-returning calls cannot join in a parallel block (v1)".into(),
                            },
                            arm.span,
                        ));
                    }
                    if let Some(corvid_resolve::Binding::Local(id)) =
                        self.bindings.get(&arm.name.span)
                    {
                        self.flow_give_value(*id);
                        self.local_types.insert(*id, ty);
                    }
                }
                self.check_streams_two_arms_read(arms);
            }
            Stmt::Destructure {
                pattern,
                value,
                span,
            } => {
                let val_ty = self.check_expr(value);
                // Reuse the match machinery: types every binding
                // against the value's field types.
                self.check_pattern(pattern, &val_ty);
                // Statement-position destructuring must be
                // IRREFUTABLE — refutable shapes belong in `match`.
                if !self.pattern_is_irrefutable(pattern) {
                    self.errors.push(TypeError::new(
                        TypeErrorKind::StructLiteralInvalid {
                            type_name: match pattern {
                                corvid_ast::Pattern::Record { name, .. } => name.name.clone(),
                                _ => "<pattern>".into(),
                            },
                            message:
                                "destructuring patterns must be irrefutable (bare names and `..` only)"
                                    .into(),
                        },
                        *span,
                    ));
                }
            }
            Stmt::Atomic { body, span } => self.check_atomic(body, *span),
            Stmt::While { cond, body, .. } => {
                // Same Grounded<Bool> acceptance rule as `if`: the
                // branch consumes the bool, it does not launder it.
                let cond_ty = self.check_expr(cond);
                self.record_condition(cond_ty.untainted(), cond.span());
                if !matches!(cond_ty.bare(), Type::Bool | Type::Unknown) {
                    self.errors.push(TypeError::new(
                        TypeErrorKind::TypeMismatch {
                            expected: "Bool".into(),
                            got: self.type_name(&cond_ty),
                            context: "`while` condition".into(),
                        },
                        cond.span(),
                    ));
                }
                // As for `if` (TM-1): the body runs because of what an
                // untrusted value said. A `break` or `continue` stays
                // inside the loop; only a `return` decides what follows.
                let chosen_by_untrusted = matches!(cond_ty, Type::Tainted(_));
                let outer_branch = self.untrusted_branch;
                if chosen_by_untrusted {
                    self.untrusted_branch = Some(cond.span());
                }
                let entry_frontier = self.effect_frontier;
                let entry_weak_refresh = self.weak_refresh.clone();
                // A `while true` loop ends only at a `break`; any other
                // may run zero times.
                let forever = matches!(cond, Expr::Literal { value: corvid_ast::Literal::Bool(true), .. });
                let entry_flow = self.flow_enter_loop();
                self.loop_depth += 1;
                self.check_block_inside(super::branch_bindings::BlockKind::While, body);
                self.loop_depth -= 1;
                self.flow_leave_loop(entry_flow, "`while` loop", forever);
                // As for `for`: only a `return` in the body reaches past
                // the loop.
                if !block_can_leave(body, false) {
                    self.untrusted_branch = outer_branch;
                }
                let body_frontier = self.effect_frontier;
                let body_refresh = self.weak_refresh.clone();
                self.effect_frontier = entry_frontier.merge_max(body_frontier);
                self.weak_refresh = self.merge_weak_refresh(
                    &entry_weak_refresh,
                    &entry_weak_refresh,
                    &body_refresh,
                );
            }
            Stmt::Break { span } => {
                self.note_loop_exit();
                self.flow_break();
                if self.loop_depth == 0 {
                    self.errors.push(TypeError::new(
                        TypeErrorKind::LoopFlowOutsideLoop {
                            keyword: "break".into(),
                        },
                        *span,
                    ));
                }
            }
            Stmt::Continue { span } => {
                self.note_loop_exit();
                self.flow_end_path();
                if self.loop_depth == 0 {
                    self.errors.push(TypeError::new(
                        TypeErrorKind::LoopFlowOutsideLoop {
                            keyword: "continue".into(),
                        },
                        *span,
                    ));
                }
            }
            Stmt::Pass { .. } => {}
            Stmt::Approve { action, .. } => {
                self.check_approve(action);
                self.bump_effect(WeakEffect::Approve);
            }
            Stmt::Expr { expr, .. } => {
                let _ = self.check_expr(expr);
            }
            // Place assignment (45b): `x.field = v`, `xs[i] = v`,
            // compound `target op= value`. The parser guarantees the
            // target is an Ident / FieldAccess / Index; the checker
            // additionally requires the path's ROOT to be a local
            // variable so IR lowering has a stable base slot.
            Stmt::Assign {
                target, op, value, span,
            } => {
                self.note_amount_assignment(target, *op, value, *span);
                if let Expr::Ident { name, .. } = assignment_root(target) {
                    if let Some(Binding::Local(held_by)) = self.bindings.get(&name.span) {
                        self.forget_places_of(*held_by);
                    }
                }
                if let Some(reason) = self.assign_target_root_problem(target) {
                    self.errors.push(TypeError::new(
                        TypeErrorKind::InvalidAssignTarget { reason },
                        target.span(),
                    ));
                }
                let mut target_ty = self.check_expr(target);
                // Map store (45g): the READ type of m[k] is Option<V>
                // but the assignment SLOT is V — `m[k] = v` inserts or
                // updates, so the value must be a V, not an Option.
                let mut map_slot = false;
                if let Expr::Index { target: base, .. } = target {
                    match self.check_expr(base) {
                        Type::Map(_, val_ty) => {
                            target_ty = (*val_ty).clone();
                            map_slot = true;
                        }
                        // A list's slot holds what the list holds. Its READ
                        // is grounded when the index is, but only the choice
                        // of slot came from a source, so the slot of a
                        // `List<Int>` takes a plain `Int`.
                        Type::List(elem_ty) => target_ty = (*elem_ty).clone(),
                        _ => {}
                    }
                }
                // Compound on a map slot can't reuse check_binop (it
                // would see the Option<V> read type). Type the value
                // against the slot and apply the operator rule at the
                // type level: numeric slots take all five ops;
                // String/List take only `+`.
                //
                // A map of times takes the rule every operator has, which
                // knows what may stand beside each (an `Instant` moves by a
                // `Duration`).
                let times_in_a_map = map_slot && super::time::is_time(target_ty.bare());
                if map_slot && !times_in_a_map {
                    if let Some(op) = op {
                        let value_ty = self.check_expr_as(value, Some(&target_ty));
                        use corvid_ast::BinaryOp::{Add, Div, Mod, Mul, Sub};
                        let op_ok = match (&target_ty, op) {
                            (Type::Int | Type::Float, _) => true,
                            // A `Decimal` grows as it does in a local, a
                            // field or a list item: exactly.
                            (Type::Decimal, Add | Sub | Mul | Mod) => true,
                            (Type::String | Type::List(_), Add) => true,
                            _ => false,
                        };
                        if !op_ok && matches!((&target_ty, op), (Type::Decimal, Div)) {
                            // The error every other division of a `Decimal`
                            // gets: it is written with its rounding.
                            self.errors.push(TypeError::new(TypeErrorKind::DecimalDivisionNeedsRounding, s.span()));
                        } else if !op_ok {
                            // The operator as the source writes it.
                            let written = match op {
                                Add => "+=",
                                Sub => "-=",
                                Mul => "*=",
                                Div => "/=",
                                corvid_ast::BinaryOp::Mod => "%=",
                                _ => "this operator",
                            };
                            self.errors.push(TypeError::new(
                                TypeErrorKind::TypeMismatch {
                                    expected: format!("a compound operator a `{}` has", self.type_name(&target_ty)),
                                    got: written.to_string(),
                                    context: "map compound assignment".into(),
                                },
                                s.span(),
                            ));
                        }
                        // An `Int` stands beside a `Decimal` as it is, in
                        // every operator: `totals[k] *= boxes`.
                        let taken = if matches!((&target_ty, value_ty.bare()), (Type::Decimal, Type::Int)) { Type::Int } else { target_ty };
                        if !value_ty.is_assignable_to(&taken) {
                            self.errors.push(TypeError::new(
                                self.mismatch(&taken, &value_ty, "assignment target".into()),
                                value.span(),
                            ));
                        }
                        self.record_if_grounded_coercion(&value_ty, &taken, value.span());
                        return;
                    }
                }
                let result_ty = match op {
                    Some(op) if times_in_a_map => {
                        let value_ty = self.check_expr(value);
                        self.operator_on(*op, target, value, target_ty.clone(), value_ty, s.span())
                    }
                    // Compound: the operator's normal type rule runs on
                    // (target, value); `check_binop` re-checks both
                    // operands, which can duplicate a diagnostic on an
                    // already-invalid target — accepted trade-off to
                    // keep ONE operator type table.
                    Some(op) => self.check_binop(*op, target, value, s.span(), None),
                    None => self.check_expr_as(value, Some(&target_ty)),
                };
                if !result_ty.is_assignable_to(&target_ty) {
                    self.errors.push(TypeError::new(
                        self.mismatch(&target_ty, &result_ty, "assignment target".into()),
                        value.span(),
                    ));
                }
                self.record_if_grounded_coercion(&result_ty, &target_ty, value.span());
            }
        }
    }

    /// Walk to the root of an assignment-target path and report why it
    /// cannot be assigned through, if anything. Valid roots are local
    /// variables (params, loop vars, and bindings).
    fn assign_target_root_problem(&self, target: &Expr) -> Option<String> {
        match assignment_root(target) {
            Expr::Ident { name, .. } => match self.bindings.get(&name.span) {
                Some(Binding::Local(_)) => None,
                _ => Some(format!(
                    "the path's root `{}` must be a local variable                              (a binding, parameter, or loop variable)",
                    name.name
                )),
            },
            _ => Some("the path's root must be a local variable, not a call                          or literal expression".to_string()),
        }
    }

    pub(super) fn check_approve(&mut self, action: &Expr) {
        if let Expr::Call { callee, args, span } = action {
            self.call_being_checked = *span;
            if let Expr::FieldAccess { target, field, .. } = callee.as_ref() {
                if let Some((_, signature)) = crate::effects::python_call_target(
                    callee, self.file, self.symbols, self.bindings,
                ) {
                    let Expr::Ident { name, .. } = target.as_ref() else { unreachable!() };
                    let label = format!("{}.{}", name.name, field.name);
                    self.check_args_against_params(&label, &signature.params, args);
                    let approval = Approval { label, arity: args.len() };
                    self.approvals.push(approval.clone());
                    self.approvals_seen_in_agent.push(approval);
                } else {
                    self.errors.push(TypeError::new(
                        TypeErrorKind::InvalidQualifiedApproval,
                        callee.span(),
                    ));
                }
                return;
            }
            if let Expr::Ident { name, .. } = &**callee {
                let approval = Approval {
                    label: name.name.clone(),
                    arity: args.len(),
                };
                // `approvals` is the lexical-scope stack that gets
                // truncated on block exit (see `check_block`).
                // `approvals_seen_in_agent` is the body-wide audit
                // log that lets the dangerous-call diagnostic
                // discriminate "no approve at all" from "approve
                // exists but out of lexical scope" — see
                // `approval.token_lexical_only` in
                // `corvid-guarantees::GUARANTEE_REGISTRY`.
                self.approvals.push(approval.clone());
                self.approvals_seen_in_agent.push(approval);
            }
            // Always typecheck the args themselves for binding validity.
            for arg in args {
                let _ = self.check_expr(arg);
            }
        } else {
            let _ = self.check_expr(action);
        }
    }
}

/// Whether `block` holds a statement that leaves it early, at any depth:
/// a `return`, and with `loop_exits` a `break` or `continue` too. Used
/// for a branch an untrusted value chose (tainted methods TM-1), where an
/// early exit decides whether the code after the branch runs.
fn block_can_leave(block: &Block, loop_exits: bool) -> bool {
    let mut leaves = false;
    corvid_ast::visit::walk_block(
        block,
        &mut |stmt| {
            leaves |= match stmt {
                Stmt::Return { .. } => true,
                Stmt::Break { .. } | Stmt::Continue { .. } => loop_exits,
                _ => false,
            }
        },
        &mut |_| {},
    );
    leaves
}

/// An assignment through a field or an index writes the enclosing local.
pub(super) fn assignment_root(mut target: &Expr) -> &Expr {
    while let Expr::FieldAccess { target: inner, .. } | Expr::Index { target: inner, .. } = target {
        target = inner;
    }
    target
}
