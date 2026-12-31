//! Which native calls can raise an outage, and which `try` forms native
//! code catches exactly (recoverable failures TE-3).
//!
//! A tool call and a prompt call are the native calls that can fail with
//! an outage: the runtime holds the outage instead of stopping (see the
//! runtime's `ffi_bridge/outage.rs`). An agent can fail when it can reach
//! one. The expansion pass (`dup_drop/propagation.rs`) hoists each call
//! that can fail into its own statement, followed by a test that unwinds
//! by an ordinary `return`, so the ownership pass releases what is live.
//!
//! A failing call inside a `match` arm or guard is lifted into an agent
//! of its own (`outage_lift.rs`), and its call is checked after the
//! `match`. A `parallel for` is hoisted and tested like a failing call:
//! its body is lifted into an agent the runtime runs for each item, and
//! the first failed item's outage is raised at the join.
//! Some calls still cannot be hoisted: one in a lambda body or a
//! `parallel` statement runs inside a construct the IR has no statement
//! form for. Such a call is
//! followed by a test that stops the program on an outage, which is what
//! native code always did. A `try` that can reach one would then stop
//! where the interpreter catches, so native lowering refuses that `try`
//! by name, and so does the tier picker. Both use this module, so they
//! cannot disagree.

use corvid_ir::{IrBlock, IrCallKind, IrExpr, IrExprKind, IrFile, IrStmt};
use corvid_resolve::DefId;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Default, Clone)]
pub struct OutagePlan {
    /// Agents that can raise an outage to their caller.
    pub fallible: HashSet<DefId>,
    /// Agents in which an outage cannot unwind exactly, with the reason,
    /// for the refusal of a `try` that reaches them.
    blocked: HashMap<DefId, String>,
    names: HashMap<DefId, String>,
    /// Whether outages must be held instead of stopping the program at the
    /// call: some `try` in the program catches them natively, or the
    /// program runs arms at once, whose failure is raised at the join and
    /// whose cancellation unwinds an arm (native parallel arms NP-3c).
    pub catches: bool,
    /// Whether this is a library build, whose host reads a failure as the
    /// call's status (library failures LF-1): an `approve` the approver
    /// refuses is then a failure that unwinds, not a trap.
    pub library: bool,
    /// Whether a call through a closure can fail: in a library, where a
    /// lambda's failure is held (LF-4b), and in any program with a lambda
    /// lifted into a checked call, whose outage a `try` catches (TE-3f).
    /// Which closure runs is not known where it is called.
    closures_can_fail: bool,
    /// Each prompt whose route has guards, with its arms in order: the
    /// agent its guard was lifted into (`route_lift`), or `None` for `_`
    /// (native prompt routes GR-1).
    pub routes: HashMap<DefId, Vec<Option<(DefId, String)>>>,
    /// Each `adversarial:` prompt, with the three prompts a call to it
    /// becomes (native prompt clauses NC-8).
    pub adversarial: HashMap<DefId, AdversarialStages>,
    /// Each record or sum type with a refined field, whose construction
    /// can fail (library failures LF-3c). A refinement on a type it does
    /// not constrain is counted too, which costs only a test.
    refined_constructors: HashSet<DefId>,
    /// The agents compiled to hold a stop as a library's code does: each
    /// calc a `show_each` draws its rows with, and every function it
    /// reaches (docs/proposals/one-row-that-cannot-be-shown.md). A stop in
    /// one is held only while a row is drawn; anywhere else it ends the
    /// program as before.
    held: HashSet<DefId>,
    /// Each function that draws one row of a `show_each`
    /// (`shown_rows`), with the name of the calc it calls. Its call of the
    /// calc is not tested: the function takes a held stop itself.
    pub row_draws: HashMap<DefId, String>,
    /// The agent being planned, expanded or lowered now, which decides
    /// whether a stop in it is held ([`OutagePlan::holds`]).
    current: std::cell::Cell<Option<DefId>>,
    /// Whether a function a row reaches calls a function value, so every
    /// function value holds its stops (`shown_rows::function_values_held`).
    function_values_held: bool,
    /// Whether a lambda's body, which may become such a value, is being
    /// planned now ([`OutagePlan::as_function_value`]).
    in_function_value: std::cell::Cell<bool>,
}

/// A lambda's body an [`OutagePlan`] answers for, as a function value
/// that holds its stops, until this is dropped.
pub struct AsFunctionValue<'a> {
    plan: &'a OutagePlan,
    outer: bool,
}

impl Drop for AsFunctionValue<'_> {
    fn drop(&mut self) {
        self.plan.in_function_value.set(self.outer);
    }
}

/// The agent an [`OutagePlan`] answers for until this is dropped.
pub struct Within<'a> {
    plan: &'a OutagePlan,
    outer: Option<DefId>,
}

impl Drop for Within<'_> {
    fn drop(&mut self) {
        self.plan.current.set(self.outer);
    }
}

/// The pipeline an `adversarial:` prompt names: the prompt that proposes
/// from the call's arguments, the one that challenges the proposal, and
/// the one that adjudicates between them.
#[derive(Debug, Clone)]
pub struct AdversarialStages {
    /// The `adversarial:` prompt's own name, the verdict is recorded under.
    pub prompt: String,
    pub proposer: AdversarialStage,
    pub challenger: AdversarialStage,
    pub adjudicator: AdversarialStage,
}

/// One prompt of an adversarial pipeline.
#[derive(Debug, Clone)]
pub struct AdversarialStage {
    pub def_id: DefId,
    pub name: String,
    pub return_ty: corvid_types::Type,
}

/// Each `adversarial:` prompt whose three stage prompts are declared.
fn adversarial_stages(ir: &IrFile) -> HashMap<DefId, AdversarialStages> {
    let stage = |def_id: DefId| {
        ir.prompts.iter().find(|prompt| prompt.id == def_id).map(|prompt| AdversarialStage {
            def_id,
            name: prompt.name.clone(),
            return_ty: prompt.return_ty.clone(),
        })
    };
    ir.prompts
        .iter()
        .filter_map(|prompt| {
            let spec = prompt.adversarial.as_ref()?;
            Some((
                prompt.id,
                AdversarialStages {
                    prompt: prompt.name.clone(),
                    proposer: stage(spec.proposer_def_id)?,
                    challenger: stage(spec.challenger_def_id)?,
                    adjudicator: stage(spec.adjudicator_def_id)?,
                },
            ))
        })
        .collect()
}

impl OutagePlan {
    pub fn for_file(ir: &IrFile) -> OutagePlan {
        Self::build(ir, false)
    }

    /// The plan for a library build, in which an `approve` can fail.
    pub fn for_library(ir: &IrFile) -> OutagePlan {
        Self::build(ir, true)
    }

    fn build(ir: &IrFile, library: bool) -> OutagePlan {
        let mut plan = OutagePlan {
            names: ir.agents.iter().map(|agent| (agent.id, agent.name.clone())).collect(),
            library,
            routes: route_arms(ir),
            adversarial: adversarial_stages(ir),
            closures_can_fail: library || has_lifted_lambda(ir),
            held: crate::shown_rows::held_functions(ir),
            function_values_held: crate::shown_rows::function_values_held(ir),
            row_draws: crate::shown_rows::row_draws(ir),
            refined_constructors: ir
                .types
                .iter()
                .filter(|ty| {
                    ty.fields.iter().chain(ty.variants.iter().flat_map(|variant| &variant.fields))
                        .any(|field| field.refinement.is_some())
                })
                .map(|ty| ty.id)
                .collect(),
            ..OutagePlan::default()
        };
        // Both sets only grow, so this reaches a fixed point.
        loop {
            let mut changed = false;
            for agent in &ir.agents {
                // The plan is being built, so it answers for this agent
                // without a guard borrowing it.
                plan.current.set(Some(agent.id));
                // A row's function takes its calc's held stop itself, so a
                // call of it never fails.
                if plan.row_draws.contains_key(&agent.id) {
                    continue;
                }
                if !plan.fallible.contains(&agent.id)
                    && (plan.tests_on_entry(agent) || plan.block_can_fail(&agent.body))
                {
                    plan.fallible.insert(agent.id);
                    changed = true;
                }
            }
            for agent in &ir.agents {
                plan.current.set(Some(agent.id));
                if !plan.blocked.contains_key(&agent.id) {
                    if let Some(reason) = plan.block_reason(&agent.body) {
                        plan.blocked.insert(agent.id, reason);
                        changed = true;
                    }
                }
            }
            plan.current.set(None);
            if !changed {
                let mut catches = ir.agents.iter().any(|agent| block_runs_arms(&agent.body));
                corvid_ir::for_each_expr(ir, &mut |_, e| catches |= plan.catches_natively(e) || runs_fan_out(e));
                plan.catches = catches;
                return plan;
            }
        }
    }

    /// Answer for `agent` until the guard is dropped: whether a stop in it
    /// is held, and so which of its operations can fail.
    pub fn within(&self, agent: DefId) -> Within<'_> {
        Within { plan: self, outer: self.current.replace(Some(agent)) }
    }

    /// Whether a stop in pure code in the agent answered for now is held
    /// and unwinds by ordinary returns: everywhere in a library build, and
    /// in a function a `show_each` row reaches.
    pub fn holds(&self) -> bool {
        self.library || self.in_function_value.get() || self.current.get().is_some_and(|agent| self.held.contains(&agent))
    }

    /// Answer for a lambda's body as a function value until the guard is
    /// dropped: one that holds its stops when a row calls function values,
    /// since which value runs is not known where it is called. Otherwise
    /// it answers as the agent that writes the lambda does.
    pub fn as_function_value(&self) -> AsFunctionValue<'_> {
        AsFunctionValue { plan: self, outer: self.in_function_value.replace(self.in_function_value.get() || self.function_values_held) }
    }

    /// Whether `agent` holds its stops, as [`OutagePlan::holds`] answers
    /// inside it.
    pub fn holds_in(&self, agent: DefId) -> bool {
        self.library || self.held.contains(&agent)
    }

    /// Whether this call can raise an outage.
    pub fn call_can_fail(&self, kind: &IrCallKind) -> bool {
        match kind {
            IrCallKind::Tool { .. } | IrCallKind::Prompt { .. } => true,
            IrCallKind::Agent { def_id } => self.fallible.contains(def_id),
            // Which closure runs is not known where it is called, and a
            // lambda's failure is held in a library (LF-4b).
            IrCallKind::ClosureLocal { .. } | IrCallKind::ClosureValue { .. } => self.closures_can_fail || self.holds(),
            _ => false,
        }
    }

    /// Whether `expr` is an operation other than a call to Corvid code that can fail, counted as a
    /// call that can fail in a library build (library failures LF-3): its
    /// failure is held and unwinds to the host instead of trapping. A
    /// binary keeps trapping, and so does an operation the expansion cannot
    /// hoist (in a lambda, a `match` arm or a guard) until LF-4.
    pub fn traps(&self, expr: &IrExpr) -> bool {
        use corvid_ast::{BinaryOp, UnaryOp};
        if !self.holds() {
            return false;
        }
        match &expr.kind {
            // `Int` arithmetic that overflows or divides by zero, and a
            // `Float` answer that is not a finite number.
            // A grounded number's operator is decided by the number: it is
            // lowered on the number it holds, which fails as one does.
            IrExprKind::BinOp { op: BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div | BinaryOp::Mod, .. }
                if *held_number(&expr.ty) == corvid_types::Type::Float =>
            {
                true
            }
            // Only an `Int` answer is decided here: a `Decimal` or time
            // answer goes on to the arm below, which holds it too.
            IrExprKind::BinOp { op: BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div | BinaryOp::Mod, .. }
            | IrExprKind::UnOp { op: UnaryOp::Neg, .. }
                if *held_number(&expr.ty) == corvid_types::Type::Int =>
            {
                true
            }
            // A list read out of bounds (LF-3b); a map's lookup is an
            // `Option` and never fails.
            IrExprKind::Index { target, .. } => matches!(target.ty, corvid_types::Type::List(_)),
            // Decimal and time arithmetic and methods, which the runtime
            // computes and which fail on bad input (LF-3c).
            IrExprKind::BinOp { left, .. } if runtime_valued(&left.ty) || runtime_valued(&expr.ty) => true,
            IrExprKind::UnOp { operand, .. } if runtime_valued(&operand.ty) => true,
            IrExprKind::BuiltinMethod { receiver, .. } if runtime_valued(&receiver.ty) => true,
            // A record or variant built with a value outside its field's
            // `where` refinement (LF-3c).
            IrExprKind::Call {
                kind: IrCallKind::StructConstructor { def_id } | IrCallKind::EnumConstructor { def_id, .. },
                ..
            } => self.refined_constructors.contains(def_id),
            // A model, tokenizer, `embed`, `speak` or `draw` call, whose
            // runtime error is held in a library (native local models NL-5).
            IrExprKind::Call {
                kind:
                    IrCallKind::Model { .. }
                    | IrCallKind::Tokenizer { .. }
                    | IrCallKind::Embed { .. }
                    | IrCallKind::Speak { .. }
                    | IrCallKind::Draw { .. },
                ..
            } => true,
            // Text cut by an empty separator or into chunks smaller than
            // one character (LF-3c), and a value with no JSON form, such
            // as a NaN Float, written as JSON (LF-2).
            IrExprKind::BuiltinMethod {
                kind: corvid_types::BuiltinMethodKind::StringSplit
                    | corvid_types::BuiltinMethodKind::StringChunks
                    | corvid_types::BuiltinMethodKind::JsonEncode,
                ..
            } => true,
            // A tensor built from values that do not fit its shape, or a
            // shape past the Int range (LF-3c).
            IrExprKind::BuiltinMethod { kind, .. }
                if kind.tensor_constructor_element().is_some() || *kind == corvid_types::BuiltinMethodKind::TensorShape =>
            {
                true
            }
            // `abs` or `pow` on an Int overflowing, `pow` given a negative
            // exponent, or `sqrt` of a negative number.
            IrExprKind::BuiltinMethod { kind, .. } if crate::number_method_can_stop(*kind) => true,
            // A Float that is NaN, infinite or outside Int range (LF-3c).
            IrExprKind::BuiltinMethod { kind, .. } => {
                expr.ty == corvid_types::Type::Int
                    && matches!(
                        kind,
                        corvid_types::BuiltinMethodKind::FloatToIntTruncated
                            | corvid_types::BuiltinMethodKind::FloatFloor
                            | corvid_types::BuiltinMethodKind::FloatCeil
                            | corvid_types::BuiltinMethodKind::FloatRound
                    )
            }
            _ => false,
        }
    }

    /// Whether `agent`'s refined parameters are checked with the failure
    /// held, in a library build (library failures LF-3c): the expansion
    /// tests the slot as the body's first statement, so a parameter outside
    /// its refinement unwinds by an ordinary return that releases the
    /// parameters, and lowering holds the check's failure.
    pub fn checks_parameters_on_entry(&self, agent: &corvid_ir::IrAgent) -> bool {
        self.holds_in(agent.id) && agent.params.iter().any(|param| param.refinement.is_some())
    }

    /// Whether `agent`'s body begins by testing for a held failure, so one
    /// held as it began unwinds before anything runs, wherever failures are
    /// held (a library build, or an agent a shown row reaches): a
    /// refined parameter's (LF-3c), and, for every agent the program
    /// declares, calls nested past the limit both engines share
    /// (`corvid_runtime::call_depth`), counted as it begins. An arm the
    /// compiler lifted is not counted, so it has no such test.
    pub fn tests_on_entry(&self, agent: &corvid_ir::IrAgent) -> bool {
        self.holds_in(agent.id) && (self.checks_parameters_on_entry(agent) || !crate::outage_lift::is_lifted_arm(&agent.name))
    }

    /// Whether the assignment `stmt` can fail in a library build (library
    /// failures LF-3c): `Int` or `Float` arithmetic in a compound
    /// assignment, a list index out of bounds, a map key a compound
    /// assignment needs but the map lacks, or a value outside a record
    /// field's `where` refinement. The expansion tests the slot after each
    /// such assignment, and lowering holds its failures, both from this one
    /// answer.
    pub fn assignment_can_fail(&self, stmt: &IrStmt) -> bool {
        use corvid_ast::BinaryOp;
        use corvid_types::Type;
        let IrStmt::Assign { root_ty, path, op, value, .. } = stmt else { return false };
        if !self.holds() {
            return false;
        }
        let integer_arithmetic = matches!(value.ty, Type::Int | Type::Float)
            && matches!(op, Some(BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div | BinaryOp::Mod));
        if crate::native_local_compound(stmt) {
            return integer_arithmetic;
        }
        if crate::native_record_assignment(stmt) {
            // A nested path can end at any record's field, so any refined
            // type in the program counts; a test costs one load.
            let refined = match root_ty {
                Type::Struct(id) if path.len() == 1 => self.refined_constructors.contains(id),
                _ => !self.refined_constructors.is_empty(),
            };
            return integer_arithmetic || refined;
        }
        if crate::native_indexed_assignment(stmt).is_some() {
            // A list index can be out of bounds; a map's compound
            // assignment needs the key to be there.
            return matches!(root_ty, Type::List(_)) || op.is_some();
        }
        false
    }

    /// Whether evaluating `expr` can raise an outage anywhere inside it.
    pub fn can_fail(&self, expr: &IrExpr) -> bool {
        let mut found = false;
        corvid_ir::for_each_subexpr(expr, &mut |e| found |= self.op_can_fail(e));
        found
    }

    /// Whether this one node, ignoring its children, can raise an outage:
    /// a call that can, a list method whose callback can, a fan-out, a
    /// stream fan-out, whose sources can fail, or a table operation, whose
    /// database can fail (`DatabaseFailed`, an outage the interpreter's
    /// `try` catches). The expansion pass hoists and tests each.
    pub fn op_can_fail(&self, expr: &IrExpr) -> bool {
        match &expr.kind {
            IrExprKind::Call { kind, .. } => self.call_can_fail(kind),
            IrExprKind::TableOp { .. } | IrExprKind::TableQuery { .. } => true,
            // Stream fan-out reads its sources to their end, and a source
            // can fail at any item (`stream_fan_out`).
            IrExprKind::StreamSplitBy { .. }
            | IrExprKind::StreamMerge { .. }
            | IrExprKind::StreamOrderedBy { policy: corvid_ir::StreamMergePolicy::Sorted, .. } => true,
            _ => runs_fan_out(expr),
        }
    }

    /// Whether `expr` can raise an outage, or, in a library build, fail at
    /// an operation that would otherwise trap: what a `match` arm or guard
    /// must be lifted into an agent for, so its failure unwinds (library
    /// failures LF-4). A `try` still asks [`OutagePlan::can_fail`], since
    /// no `try` takes a library failure.
    pub fn can_fail_or_trap(&self, expr: &IrExpr) -> bool {
        let mut traps = false;
        corvid_ir::for_each_subexpr(expr, &mut |e| traps |= self.traps(e));
        traps || self.can_fail(expr)
    }

    /// Whether `expr` is a `try` the expansion pass turns into native
    /// outage handling.
    pub fn catches_natively(&self, expr: &IrExpr) -> bool {
        match &expr.kind {
            IrExprKind::TryRetry { body, timeout_ms, fallback, .. } => {
                (fallback.is_some() || timeout_ms.is_some() || self.can_fail(body))
                    && self.try_refusal(body).is_none()
            }
            _ => false,
        }
    }

    /// Why a `try` around `body` cannot be lowered natively, if it cannot.
    pub fn try_refusal(&self, body: &IrExpr) -> Option<String> {
        self.expr_reason(body, true)
    }


    fn block_can_fail(&self, block: &IrBlock) -> bool {
        // In a library a refused approval and a failing assignment are
        // held and unwind to the host (LF-1, LF-3c).
        if self.holds()
            && any_stmt(block, &|stmt| matches!(stmt, IrStmt::Approve { .. }) || self.assignment_can_fail(stmt))
        {
            return true;
        }
        block.stmts.iter().any(|stmt| {
            let mut found = false;
            corvid_ir::for_each_stmt_expr(stmt, &mut |e| {
                found |= self.op_can_fail(e);
                found |= self.traps(e);
                // A stream can fail at any item its loop reads (native
                // streamed prompts NS-2).
                found |= crate::native_stream_type(&e.ty);
            });
            found
        })
    }

    fn block_reason(&self, block: &IrBlock) -> Option<String> {
        block.stmts.iter().find_map(|stmt| self.stmt_reason(stmt))
    }

    /// The statements the expansion pass hoists from, as it does.
    fn stmt_reason(&self, stmt: &IrStmt) -> Option<String> {
        match stmt {
            IrStmt::Let { value, .. }
            | IrStmt::Expr { expr: value, .. }
            | IrStmt::Return { value: Some(value), .. }
            | IrStmt::Destructure { value, .. }
            // A yielded item is expanded before it is handed over, as a
            // returned one is (`dup_drop::propagation`).
            | IrStmt::Yield { value, .. } => self.expr_reason(value, true),
            IrStmt::Approve { args, .. } => args.iter().find_map(|arg| self.expr_reason(arg, true)),
            IrStmt::Assign { value, path, .. } => path
                .iter()
                .filter_map(|part| match part {
                    corvid_ir::IrPathSeg::Index(index) => Some(index),
                    corvid_ir::IrPathSeg::Field(_) => None,
                })
                .chain(std::iter::once(value))
                .find_map(|e| self.expr_reason(e, true)),
            IrStmt::If { cond, then_block, else_block, .. } => self
                .expr_reason(cond, true)
                .or_else(|| self.block_reason(then_block))
                .or_else(|| else_block.as_ref().and_then(|b| self.block_reason(b))),
            IrStmt::For { iter, body, .. } => self.expr_reason(iter, true).or_else(|| self.block_reason(body)),
            IrStmt::While { cond, body, .. } => self.expr_reason(cond, true).or_else(|| self.block_reason(body)),
            // Each arm of a `parallel:` block is one call of the agent it was
            // lifted into (native parallel arms NP-3c), and the first failed
            // arm's outage is raised in this agent's slot at the join, which
            // the expansion tests: an arm unwinds exactly unless its agent
            // cannot (recoverable failures TE-3g).
            IrStmt::Parallel { arms, .. } => arms.iter().find_map(|arm| self.expr_reason(&arm.call, true)),
            other => {
                // `atomic`: nothing in it is hoisted from.
                let mut reason = None;
                corvid_ir::for_each_stmt_expr(other, &mut |e| {
                    if reason.is_none() {
                        reason = self.node_reason(e, false);
                    }
                });
                reason
            }
        }
    }

    /// The first reason an outage inside `expr` would not unwind exactly
    /// to an enclosing `try`. `hoisted` says whether `expr` is in a
    /// position the expansion pass hoists from.
    fn expr_reason(&self, expr: &IrExpr, hoisted: bool) -> Option<String> {
        if let Some(reason) = self.node_reason(expr, hoisted) {
            return Some(reason);
        }
        match hoisted_children(expr) {
            Some(children) => children.into_iter().find_map(|(child, child_hoisted)| {
                self.expr_reason(child, hoisted && child_hoisted)
            }),
            None => {
                // Nothing inside this form is hoisted from.
                let mut reason = None;
                corvid_ir::for_each_subexpr(expr, &mut |e| {
                    if reason.is_none() && !std::ptr::eq(e, expr) {
                        reason = self.node_reason(e, false);
                    }
                });
                reason
            }
        }
    }

    /// The reason this one node blocks exact unwinding, ignoring its
    /// children.
    fn node_reason(&self, expr: &IrExpr, hoisted: bool) -> Option<String> {
        if runs_fan_out(expr) {
            return (!hoisted).then(|| {
                "it runs a `parallel for` inside a lambda or a `parallel` statement, where native code cannot yet unwind an outage".to_owned()
            });
        }
        // A database's failure is an outage, hoisted and tested like a
        // failing call's; where nothing is hoisted, it stops the program.
        if let IrExprKind::TableOp { table, op, .. } = &expr.kind {
            return (!hoisted).then(|| {
                format!("it {} table `{}` where native code cannot yet unwind an outage (an `atomic` block, or a lambda in a program with no `try`)", op.verb(), table.name)
            });
        }
        if let IrExprKind::TableQuery { table, .. } = &expr.kind {
            return (!hoisted).then(|| {
                format!("it queries table `{}` where native code cannot yet unwind an outage (an `atomic` block, or a lambda in a program with no `try`)", table.name)
            });
        }
        let IrExprKind::Call { kind, callee_name, .. } = &expr.kind else {
            return None;
        };
        match kind {
            IrCallKind::Agent { def_id } if self.blocked.contains_key(def_id) => {
                let name = self.names.get(def_id).map(String::as_str).unwrap_or(callee_name);
                Some(format!("it calls agent `{name}`, and {}", self.blocked[def_id]))
            }
            _ if !hoisted && self.call_can_fail(kind) => Some(format!(
                "it calls `{callee_name}` where native code cannot yet unwind an outage (an `atomic` block, or a lambda in a program with no `try`)"
            )),
            _ => None,
        }
    }
}

/// Whether `expr` is a `parallel for`. A fan-out can always fail: an
/// item's failure is raised at the join, in the agent's own slot, and its
/// limit and budget checks are failures a library's host reads (native
/// parallel arms NP-4). So it is hoisted and tested like a failing call.
pub(crate) fn runs_fan_out(expr: &IrExpr) -> bool {
    matches!(expr.kind, IrExprKind::ParallelFor { .. })
}

/// Whether `block` holds a `parallel:` block, at any depth.
fn block_runs_arms(block: &IrBlock) -> bool {
    block.stmts.iter().any(|stmt| match stmt {
        IrStmt::Parallel { .. } => true,
        IrStmt::If { then_block, else_block, .. } => {
            block_runs_arms(then_block) || else_block.as_ref().is_some_and(block_runs_arms)
        }
        IrStmt::For { body, .. } | IrStmt::While { body, .. } | IrStmt::Atomic { body, .. } => block_runs_arms(body),
        _ => false,
    })
}

/// The direct children of `expr` the expansion pass descends into, each
/// with whether a failing call there is hoisted, or `None` for a form it
/// does not descend into at all. This must match
/// `dup_drop::propagation::expand_expr`; a test holds the two together.
/// Whether a lambda in `ir` has been lifted into a checked call of an agent
/// (`outage_lift`), whose outage is left in the slot for its caller.
fn has_lifted_lambda(ir: &IrFile) -> bool {
    let mut found = false;
    corvid_ir::for_each_expr(ir, &mut |_, e| {
        found |= matches!(&e.kind, IrExprKind::Lambda { body, .. } if matches!(body.kind, IrExprKind::Outage(corvid_ir::IrOutage::Checked(_))));
    });
    found
}

pub(crate) fn hoisted_children(expr: &IrExpr) -> Option<Vec<(&IrExpr, bool)>> {
    use IrExprKind::*;
    Some(match &expr.kind {
        // A lifted lambda's body is a checked call of its agent: the outage
        // unwinds through that agent and is tested where the lambda ran
        // (TE-3f), so the call counts as hoisted.
        Lambda { body, .. } if matches!(&body.kind, Outage(corvid_ir::IrOutage::Checked(_))) => {
            let Outage(corvid_ir::IrOutage::Checked(call)) = &body.kind else { unreachable!() };
            vec![(call.as_ref(), true)]
        }
        TryPropagate { inner }
        | OptionSome { inner }
        | ResultOk { inner }
        | ResultErr { inner }
        | UnOp { operand: inner, .. }
        | WrappingUnOp { operand: inner, .. }
        | FieldAccess { target: inner, .. }
        | UnwrapGrounded { value: inner }
        | TrustBoundary { inner }
        // Stream fan-out evaluates its operand first, and is itself
        // hoisted and tested (`dup_drop::propagation`).
        | StreamSplitBy { stream: inner, .. }
        | StreamMerge { groups: inner, .. }
        | StreamOrderedBy { stream: inner, .. } => vec![(inner.as_ref(), true)],
        Match { scrutinee, arms } => {
            // An arm body or a guard that is a call is checked after the
            // `match` (failing ones are lifted into such calls by
            // `outage_lift`); anything else in them is not hoisted from.
            let mut out = vec![(scrutinee.as_ref(), true)];
            for arm in arms {
                if let Some(guard) = &arm.guard {
                    out.push((guard, matches!(guard.kind, Call { .. })));
                }
                out.push((&arm.body, matches!(arm.body.kind, Call { .. })));
            }
            out
        }
        BinOp { left, right, .. } | WrappingBinOp { left, right, .. } | Index { target: left, index: right } => {
            vec![(left.as_ref(), true), (right.as_ref(), true)]
        }
        Call { args, .. } | List { items: args } => args.iter().map(|a| (a, true)).collect(),
        MapLiteral { keys, values } => keys.iter().zip(values).flat_map(|(k, v)| [(k, true), (v, true)]).collect(),
        BuiltinMethod { receiver, args, .. } => {
            std::iter::once((receiver.as_ref(), true)).chain(args.iter().map(|a| (a, true))).collect()
        }
        TryRetry { body, fallback, .. } => {
            std::iter::once((body.as_ref(), true)).chain(fallback.iter().map(|f| (f.as_ref(), true))).collect()
        }
        // The body is one call of the agent it was lifted into
        // (`outage_lift`), run by the runtime for each item; its failure
        // is the fan-out's.
        ParallelFor { iterable, limit, body, .. } => {
            vec![(iterable.as_ref(), true), (limit.as_ref(), true), (body.as_ref(), true)]
        }
        Literal(_) | Local { .. } | Decl { .. } | OptionNone => Vec::new(),
        _ => return None,
    })
}

/// Whether `block` holds a statement `matches` accepts, at any depth.
fn any_stmt(block: &IrBlock, matches: &dyn Fn(&IrStmt) -> bool) -> bool {
    block.stmts.iter().any(|stmt| {
        matches(stmt)
            || match stmt {
                IrStmt::If { then_block, else_block, .. } => {
                    any_stmt(then_block, matches) || else_block.as_ref().is_some_and(|block| any_stmt(block, matches))
                }
                IrStmt::For { body, .. } | IrStmt::While { body, .. } | IrStmt::Atomic { body, .. } => any_stmt(body, matches),
                _ => false,
            }
    })
}

/// Each prompt whose route has a guard, with each arm's lifted guard agent
/// (by `route_lift::route_agent_name`) or `None` for the wildcard. A guard
/// whose agent was not lifted leaves the prompt out, and lowering then
/// refuses its route.
fn route_arms(ir: &IrFile) -> HashMap<DefId, Vec<Option<(DefId, String)>>> {
    ir.prompts
        .iter()
        .filter(|prompt| prompt.route.iter().any(|arm| matches!(arm.pattern, corvid_ir::IrRoutePattern::Guard(_))))
        .filter_map(|prompt| {
            let arms = prompt
                .route
                .iter()
                .enumerate()
                .map(|(arm, route)| match route.pattern {
                    corvid_ir::IrRoutePattern::Wildcard => Some(None),
                    corvid_ir::IrRoutePattern::Guard(_) => {
                        let name = crate::route_lift::route_agent_name(&prompt.name, arm);
                        ir.agents.iter().find(|agent| agent.name == name).map(|agent| Some((agent.id, name)))
                    }
                })
                .collect::<Option<Vec<_>>>()?;
            Some((prompt.id, arms))
        })
        .collect()
}

/// The number a value of `ty` is: the one a `Grounded` number holds, or
/// `ty` itself.
fn held_number(ty: &corvid_types::Type) -> &corvid_types::Type {
    match ty {
        corvid_types::Type::Grounded(inner) => inner,
        other => other,
    }
}

/// Whether values of `ty` are computed by the runtime, whose operations on
/// them fail on bad input: Decimal and the time types (LF-3c).
fn runtime_valued(ty: &corvid_types::Type) -> bool {
    use corvid_types::Type;
    matches!(ty, Type::Decimal | Type::Duration | Type::Instant | Type::ZonedTime)
}
