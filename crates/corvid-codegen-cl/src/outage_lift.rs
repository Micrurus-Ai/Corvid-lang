//! Lift `match` arms that can raise an outage into agents of their own
//! (recoverable failures TE-3, widening the `match` narrowing).
//!
//! The IR has no statement form inside a `match` arm, so a call that can
//! fail there cannot be followed by the test that unwinds it. Lifting
//! fixes that without new control flow: the arm's body becomes the body
//! of a synthesized agent, whose parameters are the locals the body reads
//! (pattern bindings and captured locals alike), and the arm becomes one
//! call to it. The lifted agent's own failing calls unwind by its returns,
//! exactly as any agent's do. The arm's call is then the arm's whole body,
//! so nothing in the arm reads the zero bits an outage leaves; the
//! expansion pass marks it checked and tests the slot right after the
//! `match`.
//!
//! A guard that can fail is lifted the same way, into an agent returning
//! `Bool`. An outage there leaves the guard `false`, so the expansion
//! guards every later arm with "no outage is pending" and adds a last arm
//! that yields the unwind value, and no later guard or body runs before
//! the test after the `match`. Only `match` expressions in positions the
//! expansion pass hoists from are lifted; anything else is refused by the
//! outage plan, as before.
//!
//! An arm whose body works on a grounded value it has not bound to a name
//! (`row.size + 1`, `row.label.trim().length()`) is lifted the same way,
//! for a different reason: native code reads a grounded operand's sources
//! from a name, which the expansion binds in a statement, and an arm has
//! none. In the lifted agent the body is a `return` statement.
//!
//! A `parallel for`'s body is lifted the same way, into an agent taking
//! the item and the locals the body reads (native parallel arms NP-4).
//!
//! [`lift_parallel_arms`] lifts every arm of a `parallel:` block the same
//! way, for native parallel arms (NP-3c): each arm becomes one call of an
//! agent with the locals it reads, so native code runs every arm through
//! one entry signature, and the arm's own arguments, failures and ownership
//! are an ordinary agent's.

use crate::outage_plan::OutagePlan;
use corvid_ir::{free_locals, IrAgent, IrBlock, IrCallKind, IrExpr, IrExprKind, IrFile, IrParam, IrStmt};
use corvid_resolve::{DefId, LocalId};
use std::collections::HashSet;

/// `ir` with every liftable failing `match` arm lifted, or `None` when
/// there is nothing to lift.
pub fn lift_failing_arms(ir: &IrFile) -> Option<IrFile> {
    lift_arms(ir, false, &mut std::collections::HashMap::new())
}

/// [`lift_failing_arms`], with the agent the author wrote each lifted
/// agent in, by id. A lifted agent is the compiler's, so a refusal found
/// in one names the author's agent; by id, since two files may each hold
/// an agent of that name.
pub fn lift_failing_arms_with_authors(ir: &IrFile) -> Option<(IrFile, std::collections::HashMap<DefId, DefId>)> {
    let mut lifted_from = std::collections::HashMap::new();
    let out = lift_arms(ir, false, &mut lifted_from)?;
    let author = |mut id: DefId| {
        while let Some(owner) = lifted_from.get(&id) {
            id = *owner;
        }
        id
    };
    let authors = lifted_from.keys().map(|lifted| (*lifted, author(*lifted))).collect();
    Some((out, authors))
}

/// The same, for a library build, where an operation that can trap (integer
/// arithmetic, a list read, a Decimal operation, ...) also fails, and its
/// arm or guard is lifted so the failure unwinds to the host (library
/// failures LF-4).
pub fn lift_failing_arms_in_library(ir: &IrFile) -> Option<IrFile> {
    lift_arms(ir, true, &mut std::collections::HashMap::new())
}

/// `lifted_from` gains each lifted agent's id with the id of the agent its
/// arm was taken from.
fn lift_arms(ir: &IrFile, library: bool, lifted_from: &mut std::collections::HashMap<DefId, DefId>) -> Option<IrFile> {
    let plan = if library { OutagePlan::for_library(ir) } else { OutagePlan::for_file(ir) };
    let mut lifted = Vec::new();
    let mut agents = ir.agents.clone();
    let next_local = crate::retyped_locals::first_unused_local_among(&mut agents);
    let mut next = Lifter { plan: &plan, used: used_ids(ir), next_id: u32::MAX, lifted: &mut lifted, lifted_from, has_try: has_try(ir), next_local };
    for agent in &mut agents {
        let _within = plan.within(agent.id);
        let owner = Owner { id: agent.id, name: agent.name.clone(), wrapping_arithmetic: agent.wrapping_arithmetic, return_ty: agent.return_ty.clone() };
        next.block(&mut agent.body, &owner);
    }
    if lifted.is_empty() {
        return None;
    }
    // A lifted body may hold failing arms of its own.
    let mut out = ir.clone();
    out.agents = agents;
    out.agents.extend(lifted);
    Some(lift_arms(&out, library, lifted_from).unwrap_or(out))
}

/// `ir` with every `parallel:` arm that is not already one call of an
/// agent with plain locals lifted into an agent of its own, or `None` when
/// there is nothing to lift.
pub fn lift_parallel_arms(ir: &IrFile) -> Option<IrFile> {
    let plan = OutagePlan::for_file(ir);
    let mut lifted = Vec::new();
    let mut agents = ir.agents.clone();
    let mut lifted_from = std::collections::HashMap::new();
    let next_local = crate::retyped_locals::first_unused_local_among(&mut agents);
    let mut next = Lifter { plan: &plan, used: used_ids(ir), next_id: u32::MAX, lifted: &mut lifted, lifted_from: &mut lifted_from, has_try: has_try(ir), next_local };
    for agent in &mut agents {
        let owner = Owner { id: agent.id, name: agent.name.clone(), wrapping_arithmetic: agent.wrapping_arithmetic, return_ty: agent.return_ty.clone() };
        next.parallel_arms(&mut agent.body, &owner);
    }
    if lifted.is_empty() {
        return None;
    }
    let mut out = ir.clone();
    out.agents = agents;
    out.agents.extend(lifted);
    Some(out)
}

/// The agent `expr` calls, when `expr` is the shape lifting leaves: one
/// call of an agent with plain locals as its arguments.
pub fn lifted_call(expr: &IrExpr) -> Option<DefId> {
    match &expr.kind {
        IrExprKind::Call { kind: IrCallKind::Agent { def_id }, args, .. }
            if args.iter().all(|a| matches!(a.kind, IrExprKind::Local { .. })) =>
        {
            Some(*def_id)
        }
        _ => None,
    }
}

/// Whether some `parallel for` in `ir` has a body lifting did not reach
/// (one inside a lambda, say), which native code cannot run. `ir` is the
/// program after [`lift_failing_arms`].
pub fn unlifted_fan_out(ir: &IrFile) -> bool {
    let mut found = false;
    corvid_ir::for_each_expr(ir, &mut |_, e| {
        if let IrExprKind::ParallelFor { body, .. } = &e.kind {
            found |= lifted_call(body).is_none();
        }
    });
    found
}

/// Every definition id the program uses, so a lifted agent's id is
/// never one of them. Some ids sit at the top of the range as markers
/// (a built-in type's), so lifted ids are taken downward from there,
/// skipping each one in use, rather than counted up past the largest.
pub(crate) fn used_ids(ir: &IrFile) -> HashSet<u32> {
    let mut used = HashSet::new();
    corvid_ir::for_each_expr(ir, &mut |_, e| {
        if let IrExprKind::Call { kind: IrCallKind::Agent { def_id } | IrCallKind::Tool { def_id, .. } | IrCallKind::Prompt { def_id, .. }, .. } = &e.kind {
            used.insert(def_id.0);
        }
    });
    used.extend(ir.agents.iter().map(|a| a.id.0));
    used.extend(ir.tools.iter().map(|t| t.id.0));
    used.extend(ir.prompts.iter().map(|p| p.id.0));
    used.extend(ir.types.iter().map(|t| t.id.0));
    used
}

/// What a lifted agent takes from the agent its arm came from.
struct Owner {
    id: DefId,
    name: String,
    wrapping_arithmetic: bool,
    /// What the agent returns, which a `?` written in it returns early.
    return_ty: corvid_types::Type,
}

struct Lifter<'a> {
    plan: &'a OutagePlan,
    used: HashSet<u32>,
    /// The next candidate id, counting down.
    next_id: u32,
    lifted: &'a mut Vec<IrAgent>,
    /// Each lifted agent's id, with the id of the agent it was taken from.
    lifted_from: &'a mut std::collections::HashMap<DefId, DefId>,
    /// Whether the program has a `try`, whose outage a lifted lambda's
    /// caller may catch (TE-3f). Asked before lifting, since a `try` that
    /// reaches an unlifted lambda does not yet catch natively.
    has_try: bool,
    /// The next local id no agent uses, for a name the lifting makes.
    next_local: u32,
}

/// Whether `ir` has a `try` anywhere.
fn has_try(ir: &IrFile) -> bool {
    let mut found = false;
    corvid_ir::for_each_expr(ir, &mut |_, e| found |= matches!(e.kind, IrExprKind::TryRetry { .. }));
    found
}

impl Lifter<'_> {
    fn block(&mut self, block: &mut IrBlock, owner: &Owner) {
        for stmt in &mut block.stmts {
            match stmt {
                IrStmt::Let { value, .. }
                | IrStmt::Expr { expr: value, .. }
                | IrStmt::Return { value: Some(value), .. }
                | IrStmt::Destructure { value, .. } => self.expr(value, owner),
                IrStmt::Approve { args, .. } => args.iter_mut().for_each(|arg| self.expr(arg, owner)),
                IrStmt::Assign { value, path, .. } => {
                    for part in path {
                        if let corvid_ir::IrPathSeg::Index(index) = part {
                            self.expr(index, owner);
                        }
                    }
                    self.expr(value, owner);
                }
                IrStmt::If { cond, then_block, else_block, .. } => {
                    self.expr(cond, owner);
                    self.block(then_block, owner);
                    if let Some(block) = else_block {
                        self.block(block, owner);
                    }
                }
                IrStmt::For { iter, body, .. } => {
                    self.expr(iter, owner);
                    self.block(body, owner);
                }
                IrStmt::While { cond, body, .. } => {
                    self.expr(cond, owner);
                    self.block(body, owner);
                }
                _ => {}
            }
        }
    }

    /// Lift each `parallel:` arm in `block`, at any depth, that is not
    /// already one call of an agent with plain locals.
    fn parallel_arms(&mut self, block: &mut IrBlock, owner: &Owner) {
        for stmt in &mut block.stmts {
            match stmt {
                IrStmt::Parallel { arms, .. } => {
                    for arm in arms {
                        if lifted_call(&arm.call).is_none() {
                            self.lift(&mut arm.call, owner);
                        }
                    }
                }
                IrStmt::If { then_block, else_block, .. } => {
                    self.parallel_arms(then_block, owner);
                    if let Some(block) = else_block {
                        self.parallel_arms(block, owner);
                    }
                }
                IrStmt::For { body, .. } | IrStmt::While { body, .. } | IrStmt::Atomic { body, .. } => {
                    self.parallel_arms(body, owner)
                }
                _ => {}
            }
        }
    }

    /// Descend where the expansion pass hoists from, lifting the failing
    /// arms of each `match` met there.
    fn expr(&mut self, expr: &mut IrExpr, owner: &Owner) {
        use IrExprKind::*;
        // Set when a `match`'s arms pass a failure on: the `match` then
        // gives `Ok(value)` and one `?` on it passes the failure on.
        let mut passes_on = false;
        let match_ty = expr.ty.clone();
        match &mut expr.kind {
            Match { scrutinee, arms } => {
                self.expr(scrutinee, owner);
                if !matches!(scrutinee.kind, Local { .. }) && guards_passing_a_failure_on(arms) > 0 {
                    // A guard that passes a failure on needs the value by
                    // name, to try the later arms on it again: `match e:
                    // arms` becomes `match e: matched -> match matched:
                    // arms`, which works `e` out once, as before.
                    let local_id = LocalId(self.next_local);
                    self.next_local += 1;
                    let name = format!("__corvid_matched_{}", local_id.0);
                    let span = scrutinee.span;
                    let named = IrExpr { kind: Local { local_id, name: name.clone() }, ty: scrutinee.ty.clone(), span };
                    let inner = IrExpr { kind: Match { scrutinee: Box::new(named), arms: std::mem::take(arms) }, ty: match_ty.clone(), span };
                    arms.push(corvid_ir::IrMatchArm { pattern: corvid_ir::IrPattern::Bind { local_id, name }, guard: None, body: inner, span });
                }
                move_failing_guards_into_their_arms(scrutinee, arms, &match_ty);
                // An arm holding a `?` of its agent's own, `Some(t) ->
                // Ok(parsed(t)? * 2)`, becomes a call of an agent returning
                // `Ok(Ok(parsed(t)? * 2))`, every other arm gives
                // `Ok(its value)`, and the `match` is passed on with one
                // `?`. So the `?` stands outside every arm, where the
                // expansion makes it a statement and the agent lets go of
                // what it holds before it leaves, and each arm's `?` stands
                // in a lifted agent's `return`, a statement too. A guard's
                // `?` decides which arm runs, so it stays in place, and
                // native code refuses it by name.
                passes_on = arms.iter().any(|arm| passes_failure_to_its_agent(&arm.body))
                    && !arms.iter().any(|arm| arm.guard.as_ref().is_some_and(passes_failure_to_its_agent));
                for arm in arms {
                    if passes_on && passes_failure_to_its_agent(&arm.body) {
                        if let Some(guard) = &mut arm.guard {
                            if self.plan.can_fail_or_trap(guard) && !self.is_checkable_call(guard) {
                                self.lift(guard, owner);
                            } else {
                                self.expr(guard, owner);
                            }
                        }
                        wrap_as_passed_on(&mut arm.body, &owner.return_ty);
                        self.lift(&mut arm.body, owner);
                        continue;
                    }
                    if let Some(guard) = &mut arm.guard {
                        if self.plan.can_fail_or_trap(guard) && !self.is_checkable_call(guard) && !passes_failure_to_its_agent(guard) {
                            self.lift(guard, owner);
                        } else {
                            self.expr(guard, owner);
                        }
                    }
                    // An arm that works on a grounded value it has not
                    // named is lifted too: in the lifted agent its body
                    // is a statement, where the expansion names each
                    // operand, as it does everywhere else.
                    if passes_failure_to_its_agent(&arm.body) {
                        // A guard of this `match` passes a failure on; the
                        // arm is left as written, which native code refuses.
                    } else if (self.plan.can_fail_or_trap(&arm.body) && !self.is_checkable_call(&arm.body)) || crate::grounded_number::needs_bound_operands(&arm.body) {
                        self.lift(&mut arm.body, owner);
                    } else {
                        // An arm or guard kept in place is walked as any
                        // expression is, so a function written in it is
                        // lifted as one written anywhere else:
                        // `Some(n) -> holds((m) -> m > n)`.
                        self.expr(&mut arm.body, owner);
                    }
                    if passes_on {
                        wrap_as_passed_on(&mut arm.body, &owner.return_ty);
                    }
                }
            }
            TryPropagate { inner }
            | OptionSome { inner }
            | ResultOk { inner }
            | ResultErr { inner }
            | UnOp { operand: inner, .. }
            | WrappingUnOp { operand: inner, .. }
            | FieldAccess { target: inner, .. }
            // The same wrappers the outage plan hoists through
            // (`outage_plan::hoisted_children`), so a lambda or a failing arm
            // under one is lifted as anywhere else.
            | UnwrapGrounded { value: inner }
            | TrustBoundary { inner } => self.expr(inner, owner),
            BinOp { left, right, .. } | WrappingBinOp { left, right, .. } | Index { target: left, index: right } => {
                self.expr(left, owner);
                self.expr(right, owner);
            }
            Call { args, .. } | List { items: args } => args.iter_mut().for_each(|a| self.expr(a, owner)),
            MapLiteral { keys, values } => {
                keys.iter_mut().chain(values.iter_mut()).for_each(|e| self.expr(e, owner))
            }
            // `show_each` with a calc becomes a call of the loop that draws
            // each row through a function of its own (`shown_rows`).
            BuiltinMethod { receiver, args, kind: corvid_types::BuiltinMethodKind::ListShowEach } if crate::shown_rows::drawn_by(args).is_some() => {
                self.expr(receiver, owner);
                let span = expr.span;
                let (calc, calc_name) = crate::shown_rows::drawn_by(args).map(|(id, name)| (id, name.to_string())).expect("checked by the guard");
                let (params, body) = crate::shown_rows::row_written_out(&receiver.ty, &expr.ty, (calc, &calc_name), span);
                let row_ty = crate::shown_rows::row_type(&expr.ty).clone();
                let row = self.add_named(params, row_ty, body, owner, span, &|id| crate::shown_rows::row_function_name(&calc_name, id));
                let (params, body) = crate::shown_rows::loop_written_out(&receiver.ty, &expr.ty, (row.0, &row.1), span);
                let (def_id, callee_name) = self.add(params, expr.ty.clone(), body, owner, span);
                let list = std::mem::replace(receiver.as_mut(), nothing(span));
                expr.kind = Call { kind: IrCallKind::Agent { def_id }, callee_name, args: vec![list] };
            }
            BuiltinMethod { receiver, args, kind } => {
                self.expr(receiver, owner);
                // A lambda this method writes into its loop is not lifted
                // on its own, or the loop would call the lifted agent for
                // each item: its body is visited where it lands, in the
                // loop, as any agent's is. One whose failure must be
                // checked is still lifted first, below.
                let written_in = list_transform(*kind)
                    && args.last().is_some_and(|function| matches!((&function.kind, &function.ty),
                        (Lambda { params, body, .. }, corvid_types::Type::Function { params: takes, .. })
                            if params.len() == takes.len() && !self.checked_lift(body)));
                let last = args.len().saturating_sub(1);
                for (index, arg) in args.iter_mut().enumerate() {
                    if !(written_in && index == last) {
                        self.expr(arg, owner);
                    }
                }
                // `map`, `filter`, `any`, `all` and `fold` with a function
                // become a call of the loop each one is.
                let (start, function) = match args.as_slice() {
                    [function] => (None, function),
                    [start, function] => (Some(&start.ty), function),
                    _ => return,
                };
                let span = expr.span;
                // A lambda is written into the loop; the locals it reads
                // from around it are passed to the loop beside it.
                let captured: Vec<(LocalId, String, corvid_types::Type)> = match &function.kind {
                    IrExprKind::Lambda { .. } => free_locals(function).into_iter().map(|(id, (name, ty))| (id, name, ty)).collect(),
                    _ => Vec::new(),
                };
                // A body that can fail was lifted into an agent above, and
                // stands as a checked call of it, which only a lambda's own
                // body may be. Written into the loop it is a plain call,
                // which the expansion hoists and tests as any call, so its
                // outage unwinds out of the loop at the item that failed.
                let inline = match &function.kind {
                    IrExprKind::Lambda { params, body, .. } => {
                        let body = match &body.kind {
                            Outage(corvid_ir::IrOutage::Checked(call)) => call.as_ref(),
                            _ => body.as_ref(),
                        };
                        Some(crate::list_transform_loop::Inline { params: params.as_slice(), body, captured: &captured })
                    }
                    _ => None,
                };
                let written = crate::list_transform_loop::written_out(*kind, &receiver.ty, start, &function.ty, &expr.ty, inline, span);
                if written.is_none() && written_in {
                    if let Some(function) = args.last_mut() {
                        self.expr(function, owner);
                    }
                }
                if let Some((params, mut body)) = written {
                    if written_in {
                        self.block(&mut body, owner);
                    }
                    let mut given = vec![std::mem::replace(receiver.as_mut(), nothing(span))];
                    given.append(args);
                    given.extend(captured.iter().map(|(local_id, name, ty)| IrExpr {
                        kind: IrExprKind::Local { local_id: *local_id, name: name.clone() },
                        ty: ty.clone(),
                        span,
                    }));
                    let ty = expr.ty.clone();
                    let (def_id, callee_name) = self.add(params, ty.clone(), body, owner, span);
                    expr.kind = Call { kind: IrCallKind::Agent { def_id }, callee_name, args: given };
                }
            }
            TryRetry { body, fallback, .. } => {
                self.expr(body, owner);
                if let Some(fallback) = fallback {
                    self.expr(fallback, owner);
                }
            }
            // A lambda's body that can fail becomes a checked call of an
            // agent taking the lambda's parameters and the locals it
            // captures, whose operations unwind; the closure's caller tests
            // the slot after it. In a library any failure unwinds to the
            // host (LF-4b); in a program with a `try` that catches natively,
            // an outage reaches the `try` (TE-3f).
            Lambda { body, .. } if self.checked_lift_as_value(body) => {
                self.lift(body, owner);
                let span = body.span;
                let ty = body.ty.clone();
                let call = std::mem::replace(body.as_mut(), IrExpr { kind: Literal(corvid_ir::IrLiteral::Nothing), ty: ty.clone(), span });
                **body = IrExpr { kind: Outage(corvid_ir::IrOutage::Checked(Box::new(call))), ty, span };
            }
            // Any other lambda body native code cannot lower in place (it
            // is more than integer arithmetic) becomes one call of an agent
            // taking the lambda's parameters and the names it holds. The
            // ownership pass does not walk a lambda's body; it walks the
            // agent's like any other, so the body's counted values are
            // retained and released by the one rule every function has
            // (see docs/proposals/function-values-in-native-code.md).
            Lambda { body, .. }
                if !matches!(body.kind, Outage(corvid_ir::IrOutage::Checked(_)))
                    && crate::native_lambda_locals(body).is_none() =>
            {
                self.lift(body, owner);
            }
            // A fan-out's body becomes one call of an agent taking the
            // item and the locals the body reads, which the runtime runs
            // for each item (native parallel arms NP-4).
            ParallelFor { iterable, limit, body, .. } => {
                self.expr(iterable, owner);
                self.expr(limit, owner);
                if lifted_call(body).is_none() {
                    self.lift(body, owner);
                }
            }
            _ => {}
        }
        if passes_on {
            let span = expr.span;
            let ty = expr.ty.clone();
            let mut matched = std::mem::replace(expr, nothing(span));
            matched.ty = passed_on_type(&ty, &owner.return_ty);
            *expr = IrExpr { kind: TryPropagate { inner: Box::new(matched) }, ty, span };
        }
    }

    /// An arm whose whole body is a failing call with arguments that
    /// cannot fail needs no lifting: the call itself can be checked.
    fn is_checkable_call(&self, body: &IrExpr) -> bool {
        matches!(&body.kind, IrExprKind::Call { kind, args, .. }
            if self.plan.call_can_fail(kind) && args.iter().all(|a| !self.plan.can_fail_or_trap(a)))
    }

    /// Whether a lambda's `body` is lifted into a checked call: it can
    /// fail where its caller must test for the failure, in a library any
    /// failure (LF-4b), and in a program with a `try` an outage (TE-3f).
    fn checked_lift(&self, body: &IrExpr) -> bool {
        !matches!(body.kind, IrExprKind::Outage(corvid_ir::IrOutage::Checked(_)))
            && ((self.plan.holds() && self.plan.can_fail_or_trap(body)) || (self.has_try && self.plan.can_fail(body)))
    }

    /// [`Lifter::checked_lift`] for a lambda kept as a function value: when
    /// a `show_each` row calls function values, its body is lifted to hold
    /// what can stop in it, wherever the lambda is written, so a value a
    /// row calls stops the row and not the program.
    fn checked_lift_as_value(&self, body: &IrExpr) -> bool {
        let _value = self.plan.as_function_value();
        self.checked_lift(body)
    }

    fn lift(&mut self, body: &mut IrExpr, owner: &Owner) {
        let free = free_locals(body);
        let span = body.span;
        let params: Vec<IrParam> = free
            .iter()
            .map(|(local_id, (name, ty))| IrParam { name: name.clone(), local_id: *local_id, ty: ty.clone(), refinement: None, span })
            .collect();
        let args = params
            .iter()
            .map(|p| IrExpr {
                kind: IrExprKind::Local { local_id: p.local_id, name: p.name.clone() },
                ty: p.ty.clone(),
                span,
            })
            .collect();
        let ty = body.ty.clone();
        let lifted_body = std::mem::replace(body, nothing(span));
        let block = IrBlock { stmts: vec![IrStmt::Return { value: Some(lifted_body), span, status: None }], span };
        let (def_id, callee_name) = self.add(params, ty.clone(), block, owner, span);
        *body = IrExpr { kind: IrExprKind::Call { kind: IrCallKind::Agent { def_id }, callee_name, args }, ty, span };
    }

    /// Adds an agent the compiler makes to the program, with an id no
    /// declaration uses, and gives back its id and name for the call.
    fn add(&mut self, params: Vec<IrParam>, return_ty: corvid_types::Type, body: IrBlock, owner: &Owner, span: corvid_ast::Span) -> (DefId, String) {
        self.add_named(params, return_ty, body, owner, span, &|id| lifted_arm_name(&owner.name, id))
    }

    /// [`Lifter::add`], with the name `name` gives for the new agent's id.
    fn add_named(
        &mut self,
        params: Vec<IrParam>,
        return_ty: corvid_types::Type,
        body: IrBlock,
        owner: &Owner,
        span: corvid_ast::Span,
        name: &dyn Fn(u32) -> String,
    ) -> (DefId, String) {
        while self.used.contains(&self.next_id) {
            self.next_id -= 1;
        }
        let id = DefId(self.next_id);
        self.used.insert(self.next_id);
        self.lifted_from.insert(id, owner.id);
        let name = name(id.0);
        self.lifted.push(IrAgent {
            id,
            name: name.clone(),
            extern_abi: None,
            params,
            return_ty,
            cost_budget: None,
            wrapping_arithmetic: owner.wrapping_arithmetic,
            is_replayable: false,
            pure_fn: false,
            retry_max_attempts: None,
            retry_backoff_ms: None,
            idempotency_key_param: None,
            body,
            span,
            source_hash: None,
            borrow_sig: None,
        });
        (id, name)
    }
}

/// The name of the agent an arm of `owner` is lifted into.
/// Whether `expr` passes a failure on with `?` to the agent it is
/// written in: a `?` outside any function written in place. Lifted into
/// an agent of its own, that `?` would return from the lifted agent, so
/// the arm would take the failure as its value and the agent that wrote
/// it would go on. Such an arm is lifted inside `Ok(...)` instead, and
/// its `match` passed on with one `?` (see `Lifter::expr`).
/// What a `match` of type `ty` gives once its arms pass a failure on:
/// `Result<ty, E>` in an agent returning `Result<_, E>`, else `Option<ty>`.
fn passed_on_type(ty: &corvid_types::Type, returned: &corvid_types::Type) -> corvid_types::Type {
    match returned {
        corvid_types::Type::Result(_, err) => corvid_types::Type::Result(Box::new(ty.clone()), err.clone()),
        _ => corvid_types::Type::Option(Box::new(ty.clone())),
    }
}

/// `body` as the success a `?` passes through: `Ok(body)`, or `Some(body)`
/// in an agent returning an `Option`.
fn wrap_as_passed_on(body: &mut IrExpr, returned: &corvid_types::Type) {
    let span = body.span;
    let ty = passed_on_type(&body.ty, returned);
    let inner = Box::new(std::mem::replace(body, nothing(span)));
    let kind = match returned {
        corvid_types::Type::Result(_, _) => IrExprKind::ResultOk { inner },
        _ => IrExprKind::OptionSome { inner },
    };
    *body = IrExpr { kind, ty, span };
}

/// Move each guard of a `match` on a name that passes a failure on with
/// `?` out of its arm's guard, so the `?` stands in an arm's body, which the
/// lifting above passes on. Each such arm `P if g -> b`, with the arms
/// `rest` after it, becomes a choice and then a run:
///
/// ```text
/// match (match name: P -> g; _ -> false):
///     true -> (match name: P -> b)
///     _ -> rest
/// ```
///
/// The guard runs where it ran, when `P` matched and no arm before it did;
/// it holding runs `b`; it not holding tries the later arms on the same
/// value; and its failure leaves the agent before any later arm is tried.
/// The arms between two such guards stay one `match` of their own, which
/// falls through to the next with `_`. Every arm is written once, so the
/// size grows with the number of arms, whatever the number of guards. (An
/// earlier form copied the later arms into each guard's arm, so `n` guards
/// made `2^n - 1` copies.)
///
/// A `match` on anything but a name has been made one first
/// ([`Lifter::expr`]), since trying the later arms needs the value without
/// working it out a second time.
fn move_failing_guards_into_their_arms(scrutinee: &IrExpr, arms: &mut Vec<corvid_ir::IrMatchArm>, ty: &corvid_types::Type) {
    use corvid_ir::{IrLiteral, IrMatchArm, IrPattern};
    if !matches!(scrutinee.kind, IrExprKind::Local { .. }) || guards_passing_a_failure_on(arms) == 0 {
        return;
    }
    let on = |arms: Vec<IrMatchArm>, ty: corvid_types::Type, span| IrExpr {
        kind: IrExprKind::Match { scrutinee: Box::new(scrutinee.clone()), arms },
        ty,
        span,
    };
    // The arms without such a guard, met since the last one moved: one
    // `match`, falling through to `rest` when none of them matches.
    let group = |plain: &mut Vec<IrMatchArm>, rest: Option<IrExpr>| -> Option<IrExpr> {
        if plain.is_empty() {
            return rest;
        }
        let mut arms: Vec<IrMatchArm> = plain.drain(..).rev().collect();
        let span = arms[0].span;
        if let Some(rest) = rest {
            arms.push(IrMatchArm { pattern: IrPattern::Wildcard, guard: None, span: rest.span, body: rest });
        }
        Some(on(arms, ty.clone(), span))
    };
    let mut rest: Option<IrExpr> = None;
    let mut plain = Vec::new();
    for arm in std::mem::take(arms).into_iter().rev() {
        if !arm.guard.as_ref().is_some_and(passes_failure_to_its_agent) {
            plain.push(arm);
            continue;
        }
        rest = group(&mut plain, rest);
        let IrMatchArm { pattern, guard, body, span } = arm;
        let guard = guard.expect("checked above");
        let refused = IrExpr { kind: IrExprKind::Literal(IrLiteral::Bool(false)), ty: corvid_types::Type::Bool, span };
        let chosen = on(
            vec![
                IrMatchArm { pattern: pattern.clone(), guard: None, body: guard, span },
                IrMatchArm { pattern: IrPattern::Wildcard, guard: None, body: refused, span },
            ],
            corvid_types::Type::Bool,
            span,
        );
        // Chosen, the pattern matches: the arm needs no way out.
        let run = on(vec![IrMatchArm { pattern, guard: None, body, span }], ty.clone(), span);
        let mut decided = vec![IrMatchArm { pattern: IrPattern::Literal(IrLiteral::Bool(true)), guard: None, body: run, span }];
        if let Some(rest) = rest {
            decided.push(IrMatchArm { pattern: IrPattern::Wildcard, guard: None, span: rest.span, body: rest });
        }
        rest = Some(IrExpr { kind: IrExprKind::Match { scrutinee: Box::new(chosen), arms: decided }, ty: ty.clone(), span });
    }
    let whole = group(&mut plain, rest).expect("a `match` has an arm");
    *arms = vec![IrMatchArm { pattern: IrPattern::Wildcard, guard: None, span: whole.span, body: whole }];
}

/// How many of `arms` have a guard that passes a failure on with `?`.
pub(crate) fn guards_passing_a_failure_on(arms: &[corvid_ir::IrMatchArm]) -> usize {
    arms.iter().filter(|arm| arm.guard.as_ref().is_some_and(passes_failure_to_its_agent)).count()
}

/// Whether `expr` passes a failure on to its agent with `?`, outside any
/// function written in it.
pub(crate) fn passes_failure_to_its_agent(expr: &IrExpr) -> bool {
    match &expr.kind {
        IrExprKind::TryPropagate { .. } => true,
        IrExprKind::Lambda { .. } => false,
        _ => {
            let mut found = false;
            corvid_ir::for_each_child_expr(expr, &mut |child| found = found || passes_failure_to_its_agent(child));
            found
        }
    }
}

/// A placeholder left where an expression was taken out, until the call
/// that stands for it is written in.
fn nothing(span: corvid_ast::Span) -> IrExpr {
    IrExpr { kind: IrExprKind::Literal(corvid_ir::IrLiteral::Nothing), ty: corvid_types::Type::Nothing, span }
}

fn lifted_arm_name(owner: &str, id: u32) -> String {
    format!("__corvid_{owner}_arm_{id}")
}

/// Whether `agent` is an arm the compiler lifted into an agent of its own,
/// rather than one the program declares. A lifted arm is part of its
/// `parallel:` block, so a run's trace records no frame for it, as the
/// interpreter, which lifts nothing, records none (native agent nesting).
pub(crate) fn is_lifted_arm(agent: &str) -> bool {
    agent.starts_with("__corvid_") && agent.rsplit_once("_arm_").is_some_and(|(_, id)| id.parse::<u32>().is_ok())
}

/// The agent an arm lifted by [`lifted_arm_name`] was taken from, so a
/// message about the arm names the agent the author wrote. `None` for a
/// name that is not a lifted arm's.
pub fn lifted_arm_owner(agent: &str) -> Option<&str> {
    let (owner, id) = agent.strip_prefix("__corvid_")?.rsplit_once("_arm_")?;
    id.parse::<u32>().ok().map(|_| owner)
}

/// Whether `kind` is one of the methods native code writes out when given
/// a function (`list_transform_loop`): the list methods as a loop, and
/// `map_err` as a `match`.
fn list_transform(kind: corvid_types::BuiltinMethodKind) -> bool {
    use corvid_types::BuiltinMethodKind::*;
    matches!(kind, ListMap | ListFilter | ListAny | ListAll | ListFold | ResultMapErr)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A lifted arm is traced back to the agent it was taken from, even
    /// when that agent's name holds `_arm_` itself.
    #[test]
    fn a_lifted_arm_names_the_agent_it_was_taken_from() {
        assert_eq!(lifted_arm_owner(&lifted_arm_name("main", 3)), Some("main"));
        assert_eq!(lifted_arm_owner(&lifted_arm_name("sort_arm_items", 0)), Some("sort_arm_items"));
        assert_eq!(lifted_arm_owner("main"), None);
        assert_eq!(lifted_arm_owner("__corvid_ret_tmp"), None);
    }
}
