//! Call-shape checks: tool, prompt, agent, struct constructor,
//! built-in constructor (`Weak::new`, `Weak::upgrade`, `Stream::…`,
//! `List::…`), and method-call dispatch.
//!
//! Also hosts `check_args_against_params`, the shared arity +
//! type-compatibility validator used by every typed-callable
//! check.
//!
//! Extracted from `checker.rs` as part of Phase 20i responsibility
//! decomposition.

use super::{is_weakable_type, pascal_case, snake_case, Checker, EffectFrontier};
use crate::errors::{TypeError, TypeErrorKind};
use crate::types::Type;
use corvid_ast::{Effect, Expr, Ident, Param, Span, WeakEffect, WeakEffectRow};
use corvid_resolve::{resolver::MethodKind, Binding, BuiltIn, DeclKind, DefId, LocalId};
use std::collections::HashMap;

impl<'a> Checker<'a> {
    pub(super) fn check_call(
        &mut self,
        callee: &Expr,
        args: &[Expr],
        span: Span,
        expected: Option<&Type>,
    ) -> Type {
        self.refuse_undeclared_mcp_server(callee, args);
        // A callee of shape `target.field` is a method call.
        // Lower it: typecheck the receiver, look up the method by
        // (receiver_type_def_id, method_name), validate args (with
        // the receiver implicitly prepended), reuse the appropriate
        // tool / prompt / agent dispatch path.
        if let Expr::FieldAccess {
            target,
            field,
            span: callee_span,
        } = callee
        {
            if let Some(ty) = self.check_declared_model_call(target, field, args, span) {
                return ty;
            }
            if let Some(ty) = self.check_imported_call(target, field, args, *callee_span, span) {
                return ty;
            }
            return self.check_method_call(target, field, args, span);
        }

        // Identify what's being called by looking at the callee's binding.
        let Expr::Ident { name, .. } = callee else {
            // A function that is not a name (`steps[0](x)`, `make()(x)`):
            // the callee is checked as any expression, and the call as a
            // call of the function it yields.
            let callee_ty = self.check_expr(callee);
            self.types.insert(callee.span(), callee_ty.clone());
            // It has no name to say in a message, so its type is said.
            let described = format!("`{}`", self.type_name(&callee_ty));
            return self.check_function_value_call(callee_ty, &described, callee.span(), args, span);
        };

        let Some(binding) = self.bindings.get(&name.span) else {
            // Unresolved callee (e.g. approve label encountered outside an
            // approve — shouldn't happen for well-formed code). Typecheck args.
            for a in args {
                let _ = self.check_expr(a);
            }
            return Type::Unknown;
        };

        match binding {
            Binding::Decl(def_id) => {
                let def_id = *def_id;
                let entry = self.symbols.get(def_id);
                if matches!(entry.kind, DeclKind::Tool | DeclKind::Prompt | DeclKind::Agent) {
                    let decl = self.local_decl(entry.span);
                    self.warn_if_retired(&name.name, decl, name.span);
                }
                match entry.kind {
                    DeclKind::Tool => self.check_tool_call(def_id, &name.name, args, span),
                    DeclKind::Prompt => self.check_prompt_call(def_id, &name.name, args),
                    DeclKind::Agent => self.check_agent_call(def_id, &name.name, args, span),
                    DeclKind::Fn => self.check_fn_call(def_id, &name.name, args),
                    DeclKind::Fixture => self.check_fixture_call(def_id, &name.name, args, span),
                    DeclKind::ImportedUse => {
                        self.check_imported_use_call(def_id, &name.name, args, name.span, span)
                    }
                    DeclKind::Import if self.models.is_some_and(|models| models.contains(&entry.name)) => {
                        let loaded = self.models.and_then(|models| models.declaration(&entry.name)).expect("checked above");
                        let model = entry.name.clone();
                        self.check_model_call(&model, loaded, args, span)
                    }
                    DeclKind::Import
                    | DeclKind::Store
                    | DeclKind::Eval
                    | DeclKind::Test
                    | DeclKind::Mock
                    | DeclKind::Effect
                    | DeclKind::Model
                    | DeclKind::Server
                    | DeclKind::Identity
                    | DeclKind::Database => {
                        for a in args {
                            let _ = self.check_expr(a);
                        }
                        Type::Unknown
                    }
                    DeclKind::Type => self.check_struct_constructor(def_id, &name.name, args),
                    DeclKind::Variant => self.check_variant_constructor(def_id, &name.name, args),
                }
            }
            Binding::BuiltIn(builtin) => {
                self.check_builtin_constructor_call(*builtin, name, args, expected)
            }
            Binding::Local(lid) => {
                // First-class function values (45j): a local of
                // function type is callable, with args checked
                // against its parameter types. Unknown-typed locals
                // stay lenient; anything else is not callable.
                let lid = *lid;
                let callee_ty = self.read_local(lid, &name.name, name.span);
                self.types.insert(callee.span(), callee_ty.clone());
                let described = format!("`{}`", name.name);
                self.check_function_value_call(callee_ty, &described, callee.span(), args, span)
            }
        }
    }

    /// Check a call of a function value: a local that holds one, or any
    /// expression that yields one. The arguments are checked against the
    /// function's parameters and the call has its result's type. A value
    /// of unknown type stays lenient; anything else is not callable.
    /// `described` names the callee in a message.
    fn check_function_value_call(&mut self, callee_ty: Type, described: &str, callee_span: Span, args: &[Expr], span: Span) -> Type {
        match callee_ty {
            Type::Function { params, ret, has_effects, .. } => {
                // A lambda that calls this value does what the value does.
                self.calls_value_with_effects |= has_effects;
                if args.len() != params.len() {
                    self.errors.push(TypeError::new(
                        TypeErrorKind::ArityMismatch {
                            callee: described.trim_matches('`').to_string(),
                            expected: params.len(),
                            got: args.len(),
                        },
                        span,
                    ));
                    for a in args {
                        let _ = self.check_expr(a);
                    }
                    return (*ret).clone();
                }
                for (arg, pty) in args.iter().zip(params.iter()) {
                    let got = self.check_expr_as(arg, Some(pty));
                    if !got.is_assignable_to(pty) {
                        self.errors.push(TypeError::new(
                            self.mismatch(&pty, &got, format!("argument to {described}")),
                            arg.span(),
                        ));
                    }
                    self.record_if_grounded_coercion(&got, pty, arg.span());
                }
                (*ret).clone()
            }
            Type::Unknown => {
                for a in args {
                    let got = self.check_expr(a);
                    // What a value of unknown type does with a function
                    // value is not known, so it is given none with effects.
                    if got.holds_function_with_effects() {
                        self.errors.push(TypeError::new(
                            self.mismatch(&Type::Unknown, &got, format!("argument to {described}")),
                            a.span(),
                        ));
                    }
                }
                Type::Unknown
            }
            other => {
                self.errors.push(TypeError::new(
                    TypeErrorKind::NotCallable {
                        got: self.type_name(&other),
                    },
                    callee_span,
                ));
                for a in args {
                    let _ = self.check_expr(a);
                }
                Type::Unknown
            }
        }
    }

    fn check_tool_call(
        &mut self,
        def_id: DefId,
        tool_name: &str,
        args: &[Expr],
        span: Span,
    ) -> Type {
        // A call resolves to either a `tool` or a connector
        // `operation` — both carry the same signature shape (params /
        // effect / effect row / return), so a call to either types
        // identically. We look the signature up from whichever table
        // holds this DefId. Both `.get(..)` results are `&'a`
        // references that do NOT borrow `self`, so subsequent
        // `self`-mutating calls remain legal.
        let (params, effect, effect_row, return_ty): (
            &[Param],
            Effect,
            &corvid_ast::EffectRow,
            &corvid_ast::TypeRef,
        ) = if let Some(&tool) = self.tools_by_id.get(&def_id) {
            (&tool.params, tool.effect, &tool.effect_row, &tool.return_ty)
        } else if let Some(&op) = self.operations_by_id.get(&def_id) {
            (&op.params, op.effect, &op.effect_row, &op.return_ty)
        } else {
            panic!("tool/operation DefId not indexed");
        };

        self.check_external_call(tool_name, params, effect, effect_row, return_ty, args, span, None)
    }

    ///
    /// `declared_in` is the module an imported tool is declared in. Its
    /// signature's types and its effect row are read there, so a tool
    /// moved into a module keeps every rule it had: the approval it needs,
    /// the sink rule, and the grounding or the untrusted mark of what it
    /// returns. An imported call once had its own copy of this function,
    /// which had none of the last three.
    pub(super) fn check_external_call(
        &mut self, tool_name: &str, params: &[Param], effect: Effect,
        effect_row: &corvid_ast::EffectRow, return_ty: &corvid_ast::TypeRef,
        args: &[Expr], span: Span, declared_in: Option<&corvid_resolve::ResolvedModule>,
    ) -> Type {
        self.check_external_call_written_as(
            tool_name, tool_name, params, effect, effect_row, return_ty, args, span, declared_in,
        )
    }

    /// [`Self::check_external_call`] for a tool the file wrote as
    /// `written`, another name than its own when a `use ... as` gave it
    /// one. Diagnostics name `written`; the approval the call needs is
    /// still labelled from `tool_name`, the tool's own name, which is the
    /// label the running program checks.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn check_external_call_written_as(
        &mut self, tool_name: &str, written: &str, params: &[Param], effect: Effect,
        effect_row: &corvid_ast::EffectRow, return_ty: &corvid_ast::TypeRef,
        args: &[Expr], span: Span, declared_in: Option<&corvid_resolve::ResolvedModule>,
    ) -> Type {
        let registry = self.registry_of(declared_in);
        let arg_types = self.check_args_collecting_types(written, params, args, false, declared_in);
        self.callee_reads_confidence(args);

        // Effect check: a `dangerous` tool must have a prior matching
        // approve — and so must a tool whose composed effect row
        // carries `trust: supervisor_required` or `trust:
        // human_required`. The approve requirement is DERIVED from
        // the trust tier so an author who declares high-trust
        // semantics but forgets the `dangerous` marker still gets
        // compile-time protection.
        let derived_trust = crate::effects::effect_row_trust_requires_approval(
            effect_row,
            registry,
        );
        if matches!(effect, Effect::Dangerous) || derived_trust.is_some() {
            let matches_approval = |a: &super::Approval| {
                a.arity == args.len() && if tool_name.contains('.') {
                    a.label == tool_name
                } else {
                    snake_case(&a.label) == tool_name
                }
            };
            let expected_label = || if tool_name.contains('.') {
                tool_name.to_owned()
            } else {
                pascal_case(tool_name)
            };
            let authorized = self
                .approvals
                .iter()
                .any(matches_approval);
            if !authorized {
                // Discriminate between two registry rows:
                //   - `approval.token_lexical_only`: an approve with the
                //     right label+arity exists somewhere in this
                //     agent's body but is out of lexical scope at this
                //     call site (e.g. inside a sibling `if` branch).
                //   - `approval.dangerous_call_requires_token` /
                //     `approval.trust_tier_requires_token`: no
                //     matching approve exists anywhere in this agent.
                // The two distinct guarantee_ids let users know whether
                // their fix is "move the approve to the right scope"
                // or "add an approve at all" — the launch claim
                // promises both properties separately, so the
                // diagnostic must too.
                let approve_exists_out_of_scope = self
                    .approvals_seen_in_agent
                    .iter()
                    .any(matches_approval);
                let is_dangerous = matches!(effect, Effect::Dangerous);
                let guarantee_id = if approve_exists_out_of_scope {
                    "approval.token_lexical_only"
                } else if is_dangerous {
                    "approval.dangerous_call_requires_token"
                } else {
                    "approval.trust_tier_requires_token"
                };
                // `dangerous` keeps its established diagnostic; the
                // derived requirement gets its own error naming the
                // deriving effect + tier so the obligation is
                // traceable to the declaration that created it.
                let kind = if is_dangerous {
                    TypeErrorKind::UnapprovedDangerousCall {
                        tool: written.to_string(),
                        expected_approve_label: expected_label(),
                        arity: args.len(),
                    }
                } else {
                    let (deriving_effect, trust_tier) =
                        derived_trust.clone().expect("derived_trust is Some here");
                    TypeErrorKind::UnapprovedHighTrustCall {
                        tool: written.to_string(),
                        expected_approve_label: expected_label(),
                        arity: args.len(),
                        deriving_effect,
                        trust_tier,
                    }
                };
                self.errors.push(TypeError::with_guarantee(kind, span, guarantee_id));
            }
        }

        // Slice 50i — the SINK RULE: an approval-requiring call
        // (dangerous marker, or trust-derived) refuses tainted
        // arguments. This is the line that makes prompt injection a
        // compile error: attacker-influenced content cannot
        // parameterize a consequential action without an explicit
        // `trusted(...)` boundary.
        let requires_approval = matches!(effect, Effect::Dangerous)
            || crate::effects::effect_row_trust_requires_approval(
                effect_row,
                registry,
            )
            .is_some();
        if requires_approval {
            // Tainted methods TM-1, the other half of the sink rule:
            // untrusted content cannot choose whether an
            // approval-requiring call runs, either.
            if self.untrusted_branch.is_some() {
                self.errors.push(TypeError::with_guarantee(
                    TypeErrorKind::UntrustedBranchDangerousCall { callee: written.to_string(), through: None },
                    span,
                    "taint.untrusted_cannot_reach_dangerous",
                ));
            }
            for (i, arg_ty) in arg_types.iter().enumerate() {
                if matches!(arg_ty, Type::Tainted(_)) {
                    self.errors.push(TypeError::with_guarantee(
                        TypeErrorKind::TaintedDangerousArgument {
                            tool: written.to_string(),
                            argument_index: i + 1,
                            arg_type: self.type_name(&arg_ty),
                        },
                        args.get(i).map(|a| a.span()).unwrap_or(span),
                        "taint.untrusted_cannot_reach_dangerous",
                    ));
                }
            }
        }

        self.bump_effect(WeakEffect::ToolCall);
        let ret = self.signature_type(return_ty, declared_in);
        let ret = self.ground_if_effect_grounded(effect_row, ret, registry);
        self.taint_if_effect_untrusted(effect_row, ret, registry)
    }

    /// Provenance Propagation Design X (D1 part A): if a callee's
    /// effect row carries `data: grounded`, a call to it produces a
    /// `Grounded<T>` value at runtime — so the call expression's type
    /// is `Grounded<T>`. The type system thus reflects what the
    /// runtime actually produces, which is what lets the contagion
    /// law (D1 part B — `check_binop` / `check_unop`) and the
    /// provenance-reachability analysis observe effect-induced
    /// grounding instead of being blind to it.
    ///
    /// An already-grounded return type (an explicit `Grounded<T>`
    /// annotation on the callee) is not double-wrapped.
    /// Slice 50i — the taint mirror: a callee whose effect row
    /// carries `data: untrusted` returns `Tainted<T>`. Applied
    /// after grounding so an (unusual) untrusted+grounded source is
    /// `Tainted<Grounded<T>>` — the taint stays outermost, where the
    /// sink check sees it.
    pub(super) fn taint_if_effect_untrusted(
        &self,
        effect_row: &corvid_ast::EffectRow,
        ret: Type,
        registry: &crate::effects::EffectRegistry,
    ) -> Type {
        if matches!(ret, Type::Tainted(_)) {
            return ret;
        }
        if crate::effects::effect_row_is_untrusted(effect_row, registry) {
            Type::Tainted(Box::new(ret))
        } else {
            ret
        }
    }

    pub(super) fn ground_if_effect_grounded(
        &self,
        effect_row: &corvid_ast::EffectRow,
        ret: Type,
        registry: &crate::effects::EffectRegistry,
    ) -> Type {
        if matches!(ret, Type::Grounded(_)) {
            return ret;
        }
        if crate::effects::effect_row_is_grounded(effect_row, registry) {
            Type::Grounded(Box::new(ret))
        } else {
            ret
        }
    }

    fn check_fixture_call(
        &mut self,
        def_id: DefId,
        fixture_name: &str,
        args: &[Expr],
        span: Span,
    ) -> Type {
        let fixture = *self
            .fixtures_by_id
            .get(&def_id)
            .expect("fixture DefId not indexed");
        self.check_args_against_params(fixture_name, &fixture.params, args);
        if !self.in_test_body {
            self.errors.push(TypeError::new(
                TypeErrorKind::NotCallable {
                    got: format!("test fixture `{fixture_name}` outside a test or mock"),
                },
                span,
            ));
        }
        self.type_ref_to_type(&fixture.return_ty)
    }

    fn check_prompt_call(&mut self, def_id: DefId, name: &str, args: &[Expr]) -> Type {
        let prompt = *self
            .prompts_by_id
            .get(&def_id)
            .expect("prompt DefId not indexed");
        let arg_types = self.check_args_collecting_types(name, &prompt.params, args, true, None);
        self.callee_reads_confidence(args);
        self.bump_effect(WeakEffect::Llm);
        let ret = self.type_ref_to_type(&prompt.return_ty);
        self.prompt_answer_type(&prompt.effect_row, ret, &arg_types, self.registry)
    }

    /// The type a prompt call has, from the prompt's declared answer: what
    /// its effect row and its arguments add. One rule for a prompt in
    /// this file and one imported from a module.
    pub(super) fn prompt_answer_type(
        &self,
        effect_row: &corvid_ast::EffectRow,
        ret: Type,
        arg_types: &[Type],
        registry: &crate::effects::EffectRegistry,
    ) -> Type {
        let ret = self.ground_if_effect_grounded(effect_row, ret, registry);
        // Confidence on values CV-2: a model's answer is uncertain. A
        // grounded answer carries its confidence in its grounding, and a
        // stream's items are held to `min_confidence` as they arrive.
        let ret = ret.uncertain();
        let ret = self.taint_if_effect_untrusted(effect_row, ret, registry);
        // Slice 50i — PROMPT CONTAGION, the rule that models the
        // actual attack: an LLM that read attacker-controlled text
        // produces attacker-influenced output. A prompt consuming a
        // tainted argument returns Tainted<output>.
        if !matches!(ret, Type::Tainted(_))
            && arg_types.iter().any(|t| matches!(t, Type::Tainted(_)))
        {
            Type::Tainted(Box::new(ret))
        } else {
            ret
        }
    }

    fn check_agent_call(&mut self, def_id: DefId, name: &str, args: &[Expr], span: Span) -> Type {
        let agent = *self
            .agents_by_id
            .get(&def_id)
            .expect("agent DefId not indexed");
        // A test's direct call to an action is checked against the inputs
        // a server reads, without the `Caller` it fills in.
        if !self.check_test_action_call(agent, name, args, span) {
            let admit_effects = self.agent_takes_functions_that_do_things(agent);
            self.check_args_typed(name, &agent.params, args, None, admit_effects);
        }
        // Tainted methods TM-1: a branch an untrusted value chose may not
        // reach an approval-requiring call through an agent it calls.
        if self.untrusted_branch.is_some() {
            if let Some(reached) = self.approval_call_reached_from(def_id, &mut std::collections::HashSet::new()) {
                self.errors.push(TypeError::with_guarantee(
                    TypeErrorKind::UntrustedBranchDangerousCall { callee: reached, through: Some(name.to_string()) },
                    span,
                    "taint.untrusted_cannot_reach_dangerous",
                ));
            }
        }
        self.bump_effect(WeakEffect::ToolCall);
        self.bump_effect(WeakEffect::Llm);
        self.bump_effect(WeakEffect::Approve);
        self.agent_answer_type(agent)
    }

    /// The type a call of `agent` has: its declared answer, with what its
    /// effect row adds. It reads nothing from the call's arguments.
    fn agent_answer_type(&mut self, agent: &corvid_ast::AgentDecl) -> Type {
        let ret = self.type_ref_to_type(&agent.return_ty);
        let ret = self.ground_if_effect_grounded(&agent.effect_row, ret, self.registry);
        self.taint_if_effect_untrusted(&agent.effect_row, ret, self.registry)
    }

    /// The type a call of the declaration `def_id` has, when it is known
    /// without checking the call's arguments: an `agent`'s or a `calc`'s
    /// declared answer, the same type `check_call` gives the call. `None`
    /// for anything else, whose type may depend on its arguments (a
    /// prompt's answer is tainted by a tainted argument) or is not read
    /// here yet. Resolving the declared type again says nothing: its
    /// diagnostics are said where the declaration is checked.
    pub(super) fn call_type_known_without_its_arguments(&mut self, def_id: DefId) -> Option<Type> {
        let (errors, warnings) = (self.errors.len(), self.warnings.len());
        let ty = match self.symbols.get(def_id).kind {
            DeclKind::Agent => {
                let agent = *self.agents_by_id.get(&def_id)?;
                Some(self.agent_answer_type(agent))
            }
            DeclKind::Fn => {
                let f = *self.fns_by_id.get(&def_id)?;
                Some(self.type_ref_to_type(&f.return_ty))
            }
            _ => None,
        };
        self.errors.truncate(errors);
        self.warnings.truncate(warnings);
        ty
    }

    /// The first approval-requiring tool or operation that the agent
    /// `def_id` calls, itself or through the agents it calls: the calls a
    /// branch chosen by untrusted data must not reach (TM-1). It reads the
    /// declarations, so it does not depend on the order agents are checked
    /// in.
    fn approval_call_reached_from(&self, def_id: DefId, seen: &mut std::collections::HashSet<DefId>) -> Option<String> {
        if !seen.insert(def_id) {
            return None;
        }
        let agent = *self.agents_by_id.get(&def_id)?;
        let mut callees = Vec::new();
        // A call into another module is followed there: an imported
        // dangerous tool, or an imported agent that reaches one. It was
        // once skipped, so an agent hid such a call from this rule.
        let mut into_module = None;
        corvid_ast::visit::walk_block(&agent.body, &mut |_| {}, &mut |expr| {
            if let Expr::Call { callee, .. } = expr {
                if let Expr::Ident { span, .. } = &**callee {
                    if let Some(Binding::Decl(callee)) = self.bindings.get(span) {
                        callees.push(*callee);
                    }
                }
                if into_module.is_none() {
                    into_module = self.root_imports.and_then(|imports| {
                        crate::effects::imported_call_needing_approval(callee, self.file, self.resolved, imports)
                    });
                }
            }
        });
        if into_module.is_some() {
            return into_module;
        }
        for callee in callees {
            let external = self
                .tools_by_id
                .get(&callee)
                .map(|tool| (&tool.name.name, tool.effect, &tool.effect_row))
                .or_else(|| self.operations_by_id.get(&callee).map(|op| (&op.name.name, op.effect, &op.effect_row)));
            if let Some((name, effect, effect_row)) = external {
                if matches!(effect, Effect::Dangerous)
                    || crate::effects::effect_row_trust_requires_approval(effect_row, self.registry).is_some()
                {
                    return Some(name.clone());
                }
            } else if let Some(reached) = self.approval_call_reached_from(callee, seen) {
                return Some(reached);
            }
        }
        None
    }

    /// `fn` call (slice 45r): args against params, return type
    /// out. NO effect bumps — a pure function is exactly the call
    /// that leaves the weak-effect row untouched.
    fn check_fn_call(&mut self, def_id: DefId, name: &str, args: &[Expr]) -> Type {
        let f = *self.fns_by_id.get(&def_id).expect("fn DefId not indexed");
        self.check_args_against_params(name, &f.params, args);
        self.type_ref_to_type(&f.return_ty)
    }

    fn check_builtin_constructor_call(
        &mut self,
        builtin: BuiltIn,
        name: &Ident,
        args: &[Expr],
        expected: Option<&Type>,
    ) -> Type {
        match builtin {
            BuiltIn::Ok | BuiltIn::Err => {
                if args.len() != 1 {
                    self.errors.push(TypeError::new(
                        TypeErrorKind::ArityMismatch {
                            callee: name.name.clone(),
                            expected: 1,
                            got: args.len(),
                        },
                        name.span,
                    ));
                    for arg in args {
                        let _ = self.check_expr(arg);
                    }
                    return Type::Result(Box::new(Type::Unknown), Box::new(Type::Unknown));
                }
                let is_ok = builtin == BuiltIn::Ok;
                let (payload_hint, other) = match expected {
                    Some(Type::Result(ok, err)) if is_ok => (Some(ok.as_ref()), err.as_ref().clone()),
                    Some(Type::Result(ok, err)) => (Some(err.as_ref()), ok.as_ref().clone()),
                    _ => {
                        // Keep the enclosing return type as the legacy hint for
                        // an unannotated constructor with no local Result context.
                        let other = match &self.current_return {
                            Some(Type::Result(_, err)) if is_ok => err.as_ref().clone(),
                            Some(Type::Result(ok, _)) => ok.as_ref().clone(),
                            _ => Type::Unknown,
                        };
                        (None, other)
                    }
                };
                let actual = self.check_expr_as(&args[0], payload_hint);
                let payload = match (payload_hint, &actual) {
                    (Some(Type::Float), Type::Int) => Type::Float,
                    (Some(expected), Type::Grounded(_)) if actual.is_assignable_to(expected) => {
                        self.record_if_grounded_coercion(&actual, expected, args[0].span());
                        expected.clone()
                    }
                    _ => actual,
                };
                if is_ok {
                    Type::Result(Box::new(payload), Box::new(other))
                } else {
                    Type::Result(Box::new(other), Box::new(payload))
                }
            }
            BuiltIn::Some => {
                if args.len() != 1 {
                    self.errors.push(TypeError::new(
                        TypeErrorKind::ArityMismatch {
                            callee: name.name.clone(),
                            expected: 1,
                            got: args.len(),
                        },
                        name.span,
                    ));
                    for arg in args {
                        let _ = self.check_expr(arg);
                    }
                    return Type::Option(Box::new(Type::Unknown));
                }
                let expected_inner = match expected {
                    Some(Type::Option(inner)) => Some(&**inner),
                    _ => None,
                };
                let inner_ty = self.check_expr_as(&args[0], expected_inner);
                let final_inner_ty = match expected_inner {
                    Some(exp) if inner_ty.is_assignable_to(exp) => {
                        // D5: `Some(g)` where `g: Grounded<T>` and the
                        // expected slot is `Option<T>` silently strips.
                        self.record_if_grounded_coercion(&inner_ty, exp, args[0].span());
                        exp.clone()
                    }
                    _ => inner_ty,
                };
                Type::Option(Box::new(final_inner_ty))
            }
            BuiltIn::BrowserFieldKey => self.check_browser_field_key(name, args, false),
            BuiltIn::LiveArguments => self.check_live_arguments(name, args),
            BuiltIn::LiveField => self.check_live_field(name, args),
            BuiltIn::BrowserRowKey => self.check_browser_field_key(name, args, true),
            BuiltIn::BrowserFields => self.check_browser_fields(name, args),
            BuiltIn::FormFor => self.check_form_for(name, args),
            BuiltIn::ButtonFor => self.check_button_for(name, args),
            BuiltIn::AddressFor => self.check_address_for(name, args),
            BuiltIn::Range => {
                if args.len() != 2 {
                    self.errors.push(TypeError::new(
                        TypeErrorKind::ArityMismatch {
                            callee: name.name.clone(),
                            expected: 2,
                            got: args.len(),
                        },
                        name.span,
                    ));
                    for arg in args {
                        let _ = self.check_expr(arg);
                    }
                    return Type::List(Box::new(Type::Int));
                }
                for arg in args {
                    let t = self.check_expr_as(arg, Some(&Type::Int));
                    if !t.is_assignable_to(&Type::Int) {
                        self.errors.push(TypeError::new(
                            TypeErrorKind::TypeMismatch {
                                expected: "Int".into(),
                                got: self.type_name(&t),
                                context: "argument to `range`".into(),
                            },
                            arg.span(),
                        ));
                    }
                    // A bound says how many times to go round, as a
                    // condition says whether to: its confidence ends there.
                    self.record_if_grounded_coercion(&t, &Type::Int, arg.span());
                    self.confidence_lost_sites.remove(&arg.span());
                }
                Type::List(Box::new(Type::Int))
            }
            BuiltIn::WeakNew => {
                if args.len() != 1 {
                    self.errors.push(TypeError::new(
                        TypeErrorKind::ArityMismatch {
                            callee: name.name.clone(),
                            expected: 1,
                            got: args.len(),
                        },
                        name.span,
                    ));
                    for arg in args {
                        let _ = self.check_expr(arg);
                    }
                    return Type::Weak(Box::new(Type::Unknown), WeakEffectRow::any());
                }
                let target_ty = self.check_expr(&args[0]);
                if !is_weakable_type(&target_ty) && !matches!(target_ty, Type::Unknown) {
                    self.errors.push(TypeError::new(
                        TypeErrorKind::InvalidWeakNewTarget {
                            got: self.type_name(&target_ty),
                        },
                        args[0].span(),
                    ));
                }
                let row = match expected {
                    Some(Type::Weak(_, row)) => *row,
                    _ => WeakEffectRow::any(),
                };
                Type::Weak(Box::new(target_ty), row)
            }
            BuiltIn::WeakUpgrade => {
                if args.len() != 1 {
                    self.errors.push(TypeError::new(
                        TypeErrorKind::ArityMismatch {
                            callee: name.name.clone(),
                            expected: 1,
                            got: args.len(),
                        },
                        name.span,
                    ));
                    for arg in args {
                        let _ = self.check_expr(arg);
                    }
                    return Type::Option(Box::new(Type::Unknown));
                }
                let weak_ty = self.check_expr(&args[0]);
                let refreshed_at = self.refresh_frontier_for_expr(&args[0], &weak_ty);
                match weak_ty {
                    Type::Weak(inner, row) => {
                        let invalidating = self
                            .effect_frontier
                            .invalidating_effects_since(&refreshed_at, row);
                        if !invalidating.is_empty() {
                            self.errors.push(TypeError::new(
                                TypeErrorKind::WeakUpgradeAcrossEffects {
                                    effects: invalidating,
                                },
                                args[0].span(),
                            ));
                        } else {
                            self.refresh_after_upgrade(&args[0]);
                        }
                        Type::Option(inner)
                    }
                    Type::Unknown => Type::Option(Box::new(Type::Unknown)),
                    other => {
                        self.errors.push(TypeError::new(
                            TypeErrorKind::InvalidWeakUpgradeTarget {
                                got: self.type_name(&other),
                            },
                            args[0].span(),
                        ));
                        Type::Option(Box::new(Type::Unknown))
                    }
                }
            }
            BuiltIn::StreamResumeToken => {
                if args.len() != 1 {
                    self.errors.push(TypeError::new(
                        TypeErrorKind::ArityMismatch {
                            callee: name.name.clone(),
                            expected: 1,
                            got: args.len(),
                        },
                        name.span,
                    ));
                    for arg in args {
                        let _ = self.check_expr(arg);
                    }
                    return Type::ResumeToken(Box::new(Type::Unknown));
                }
                match self.check_expr(&args[0]) {
                    Type::Stream(inner) => Type::ResumeToken(inner),
                    Type::Unknown => Type::ResumeToken(Box::new(Type::Unknown)),
                    other => {
                        self.errors.push(TypeError::new(
                            TypeErrorKind::TypeMismatch {
                                expected: "Stream<T>".into(),
                                got: self.type_name(&other),
                                context: "resume_token argument".into(),
                            },
                            args[0].span(),
                        ));
                        Type::ResumeToken(Box::new(Type::Unknown))
                    }
                }
            }
            BuiltIn::StreamMerge => self.check_stream_merge_call(name, args),
            BuiltIn::Resume => self.check_resume_call(name, args),
            BuiltIn::Ask => self.check_ask_call(name, args),
            BuiltIn::Choose => self.check_choose_call(name, args),
            BuiltIn::None => {
                self.errors.push(TypeError::new(
                    TypeErrorKind::NotCallable {
                        got: "Option".into(),
                    },
                    name.span,
                ));
                for arg in args {
                    let _ = self.check_expr(arg);
                }
                Type::Unknown
            }
            BuiltIn::Page => self.check_page_call(name, args),
            // `Changed(current)` and `Taken(holder)` build a conflict
            // that can be any case, as a written `Conflict<Row>` can.
            BuiltIn::Changed | BuiltIn::Taken => {
                if args.len() != 1 {
                    self.errors.push(TypeError::new(
                        TypeErrorKind::ArityMismatch { callee: name.name.clone(), expected: 1, got: args.len() },
                        name.span,
                    ));
                    for arg in args {
                        let _ = self.check_expr(arg);
                    }
                    return Type::Conflict(Box::new(Type::Unknown), crate::types::ConflictCases::ALL);
                }
                let row_hint = match expected {
                    Some(Type::Conflict(row, _)) => Some(&**row),
                    _ => None,
                };
                let row = self.check_expr_as(&args[0], row_hint);
                Type::Conflict(Box::new(row), crate::types::ConflictCases::ALL)
            }
            BuiltIn::Deleted => {
                self.errors.push(TypeError::new(
                    TypeErrorKind::NotCallable { got: "the conflict case `Deleted`, which carries no row".into() },
                    name.span,
                ));
                for arg in args {
                    let _ = self.check_expr(arg);
                }
                Type::Unknown
            }
            _ => {
                self.errors.push(TypeError::new(
                    TypeErrorKind::NotCallable {
                        got: name.name.clone(),
                    },
                    name.span,
                ));
                for arg in args {
                    let _ = self.check_expr(arg);
                }
                Type::Unknown
            }
        }
    }

    /// `Page(items, next_cursor)` (slice 52c-2) — constructs a
    /// cursor-paginated response envelope. `items: List<Item>` and
    /// `next_cursor: Option<String>`; `has_more` is derived at
    /// construction from `next_cursor`'s presence. Returns
    /// `Page<Item>`, mirroring the `Ok`/`Some` builtin constructors.
    fn check_page_call(&mut self, name: &Ident, args: &[Expr]) -> Type {
        if args.len() != 2 {
            self.errors.push(TypeError::new(
                TypeErrorKind::ArityMismatch {
                    callee: name.name.clone(),
                    expected: 2,
                    got: args.len(),
                },
                name.span,
            ));
            for arg in args {
                let _ = self.check_expr(arg);
            }
            return Type::Page(Box::new(Type::Unknown));
        }
        let items_ty = self.check_expr(&args[0]);
        let item_ty = match &items_ty {
            Type::List(inner) => (**inner).clone(),
            Type::Unknown => Type::Unknown,
            other => {
                self.errors.push(TypeError::new(
                    TypeErrorKind::TypeMismatch {
                        expected: "List<Item>".into(),
                        got: self.type_name(&other),
                        context: "Page items".into(),
                    },
                    args[0].span(),
                ));
                Type::Unknown
            }
        };
        let cursor_ty = self.check_expr(&args[1]);
        let cursor_ok = matches!(&cursor_ty, Type::Option(inner) if matches!(**inner, Type::String))
            || matches!(cursor_ty, Type::Unknown);
        if !cursor_ok {
            self.errors.push(TypeError::new(
                TypeErrorKind::TypeMismatch {
                    expected: "Option<String>".into(),
                    got: self.type_name(&cursor_ty),
                    context: "Page next_cursor".into(),
                },
                args[1].span(),
            ));
        }
        Type::Page(Box::new(item_ty))
    }

    fn check_ask_call(&mut self, name: &Ident, args: &[Expr]) -> Type {
        if args.len() != 2 {
            self.errors.push(TypeError::new(
                TypeErrorKind::ArityMismatch {
                    callee: name.name.clone(),
                    expected: 2,
                    got: args.len(),
                },
                name.span,
            ));
            for arg in args {
                let _ = self.check_expr(arg);
            }
            return Type::Unknown;
        }

        let prompt_ty = self.check_expr(&args[0]);
        if !matches!(prompt_ty.certain(), Type::String | Type::Unknown) {
            self.errors.push(TypeError::new(
                TypeErrorKind::TypeMismatch {
                    expected: "String".into(),
                    got: self.type_name(&prompt_ty),
                    context: "ask prompt".into(),
                },
                args[0].span(),
            ));
        }

        self.bump_effect(WeakEffect::Human);
        let answer = self.type_expr_to_type(&args[1]);
        self.refuse_secret_for_person("ask", &answer, args[1].span());
        answer
    }

    fn check_choose_call(&mut self, name: &Ident, args: &[Expr]) -> Type {
        if args.len() != 1 {
            self.errors.push(TypeError::new(
                TypeErrorKind::ArityMismatch {
                    callee: name.name.clone(),
                    expected: 1,
                    got: args.len(),
                },
                name.span,
            ));
            for arg in args {
                let _ = self.check_expr(arg);
            }
            return Type::Unknown;
        }

        self.bump_effect(WeakEffect::Human);
        match self.check_expr(&args[0]) {
            Type::List(inner) => {
                self.refuse_secret_for_person("choose", &inner, args[0].span());
                *inner
            }
            Type::Unknown => Type::Unknown,
            other => {
                self.errors.push(TypeError::new(
                    TypeErrorKind::TypeMismatch {
                        expected: "List<T>".into(),
                        got: self.type_name(&other),
                        context: "choose options".into(),
                    },
                    args[0].span(),
                ));
                Type::Unknown
            }
        }
    }

    fn type_expr_to_type(&mut self, expr: &Expr) -> Type {
        let Expr::Ident { name, .. } = expr else {
            self.errors.push(TypeError::new(
                TypeErrorKind::TypeMismatch {
                    expected: "type name".into(),
                    got: "value expression".into(),
                    context: "ask return type".into(),
                },
                expr.span(),
            ));
            return Type::Unknown;
        };

        match self.bindings.get(&name.span) {
            Some(Binding::BuiltIn(BuiltIn::Int)) => Type::Int,
            Some(Binding::BuiltIn(BuiltIn::Float)) => Type::Float,
            Some(Binding::BuiltIn(BuiltIn::Decimal)) => Type::Decimal,
            Some(Binding::BuiltIn(BuiltIn::Duration)) => Type::Duration,
            Some(Binding::BuiltIn(BuiltIn::Instant)) => Type::Instant,
            Some(Binding::BuiltIn(BuiltIn::TimeZone)) => Type::TimeZone,
            Some(Binding::BuiltIn(BuiltIn::ZonedTime)) => Type::ZonedTime,
            Some(Binding::BuiltIn(BuiltIn::Currency)) => Type::Currency,
            Some(Binding::BuiltIn(BuiltIn::Locale)) => Type::Locale,
            Some(Binding::BuiltIn(BuiltIn::Bytes)) => Type::Bytes,
            Some(Binding::BuiltIn(BuiltIn::Secret)) => Type::Secret,
            Some(Binding::BuiltIn(BuiltIn::String)) => Type::String,
            Some(Binding::BuiltIn(BuiltIn::Bool)) => Type::Bool,
            Some(Binding::BuiltIn(BuiltIn::Nothing)) => Type::Nothing,
            Some(Binding::Decl(def_id)) if self.symbols.get(*def_id).kind == DeclKind::Type => {
                Type::Struct(*def_id)
            }
            _ => {
                self.errors.push(TypeError::new(
                    TypeErrorKind::TypeMismatch {
                        expected: "type name".into(),
                        got: name.name.clone(),
                        context: "ask return type".into(),
                    },
                    name.span,
                ));
                Type::Unknown
            }
        }
    }

    fn check_resume_call(&mut self, name: &Ident, args: &[Expr]) -> Type {
        if args.len() != 2 {
            self.errors.push(TypeError::new(
                TypeErrorKind::ArityMismatch {
                    callee: name.name.clone(),
                    expected: 2,
                    got: args.len(),
                },
                name.span,
            ));
            for arg in args {
                let _ = self.check_expr(arg);
            }
            return Type::Stream(Box::new(Type::Unknown));
        }

        let prompt_ty = match &args[0] {
            Expr::Ident {
                name: prompt_name, ..
            } => match self.bindings.get(&prompt_name.span) {
                Some(Binding::Decl(def_id))
                    if self.symbols.get(*def_id).kind == DeclKind::Prompt =>
                {
                    let prompt = *self
                        .prompts_by_id
                        .get(def_id)
                        .expect("prompt DefId not indexed");
                    self.type_ref_to_type(&prompt.return_ty)
                }
                _ => {
                    self.errors.push(TypeError::new(
                        TypeErrorKind::TypeMismatch {
                            expected: "prompt declaration".into(),
                            got: "non-prompt value".into(),
                            context: "first resume argument".into(),
                        },
                        args[0].span(),
                    ));
                    Type::Stream(Box::new(Type::Unknown))
                }
            },
            _ => {
                self.errors.push(TypeError::new(
                    TypeErrorKind::TypeMismatch {
                        expected: "prompt declaration".into(),
                        got: "expression".into(),
                        context: "first resume argument".into(),
                    },
                    args[0].span(),
                ));
                Type::Stream(Box::new(Type::Unknown))
            }
        };

        let token_ty = self.check_expr(&args[1]);
        match (&prompt_ty, token_ty) {
            (Type::Stream(prompt_inner), Type::ResumeToken(token_inner)) => {
                if !token_inner.is_assignable_to(prompt_inner) {
                    self.errors.push(TypeError::new(
                        TypeErrorKind::TypeMismatch {
                            expected: format!("ResumeToken<{}>", self.type_name(&prompt_inner)),
                            got: format!("ResumeToken<{}>", self.type_name(&token_inner)),
                            context: "resume token".into(),
                        },
                        args[1].span(),
                    ));
                }
                Type::Stream(prompt_inner.clone())
            }
            (Type::Stream(prompt_inner), Type::Unknown) => Type::Stream(prompt_inner.clone()),
            (Type::Stream(_), other) => {
                self.errors.push(TypeError::new(
                    TypeErrorKind::TypeMismatch {
                        expected: "ResumeToken<T>".into(),
                        got: self.type_name(&other),
                        context: "resume token".into(),
                    },
                    args[1].span(),
                ));
                prompt_ty
            }
            (other, _) => {
                self.errors.push(TypeError::new(
                    TypeErrorKind::TypeMismatch {
                        expected: "streaming prompt".into(),
                        got: self.type_name(&other),
                        context: "first resume argument".into(),
                    },
                    args[0].span(),
                ));
                Type::Stream(Box::new(Type::Unknown))
            }
        }
    }

    /// `target.method(args)` rewritten to a regular
    /// function call with the receiver as the first argument. The
    /// receiver's type is looked up in the methods side-table to
    /// pick the matching method DefId; from there we reuse the
    /// existing tool / prompt / agent dispatch.
    ///
    /// Errors:
    ///   - receiver isn't a struct (no methods on built-ins yet).
    ///   - method name doesn't exist on the type.
    ///   - arity mismatch (argv vs declared params, accounting for
    ///     receiver-as-first-param).
    pub(super) fn check_method_call(
        &mut self,
        target: &Expr,
        method_name: &Ident,
        args: &[Expr],
        span: Span,
    ) -> Type {
        // `Person.name.check(value)`: a field's rule, asked through its type.
        if let Some(ty) = self.check_rule_check_call(target, method_name, args, span) {
            return ty;
        }
        // `Shelf.where(...).take(n)`: a query over a stored table (B09 P2).
        if let Some(ty) = self.check_table_query_call(target, method_name, args, span) {
            return ty;
        }
        // `Shelf.save(row)`: an operation of a stored table (B09).
        if let Some(ty) = self.check_table_method_call(target, method_name, args, span) {
            return ty;
        }
        // `Instant.from_epoch_milliseconds(n)`: a compiler-known type name.
        if let Some(ty) = self.check_builtin_type_method_call(target, method_name, args, span) {
            return ty;
        }
        // `Order.from_json(text)`: the receiver is a type, not a value.
        if let Some(ty) = self.check_type_method_call(target, method_name, args, span) {
            return ty;
        }
        // `Color.Shade(3)`: a variant written through its type's name.
        if let Some(ty) = self.refuse_variant_through_its_type(target, method_name, span) {
            for arg in args {
                let _ = self.check_expr(arg);
            }
            return ty;
        }
        // `Shelf.find(7)`: not an operation of a stored table. Left to be
        // checked as a value, the table's name was told it is a type, and
        // to call a prompt that returns one.
        if self.refuse_unknown_table_operation(target, method_name, args) {
            return Type::Unknown;
        }
        // 1. Typecheck the receiver and require a struct type. A
        // `Decimal` `/` is accepted here when the method rounds it (B06).
        let recv_ty = self.check_method_receiver(target, method_name);
        if method_name.name == "split_by" {
            return self.check_stream_split_by_method(target, &recv_ty, method_name, args);
        }
        if method_name.name == "ordered_by" {
            return self.check_stream_ordered_by_method(target, recv_ty, method_name, args);
        }
        if let Type::Grounded(inner) = &recv_ty {
            if method_name.name == "unwrap_discarding_sources" {
                if args.len() != 0 {
                    self.errors.push(TypeError::new(
                        TypeErrorKind::ArityMismatch {
                            callee: method_name.name.clone(),
                            expected: 0,
                            got: args.len(),
                        },
                        span,
                    ));
                    for a in args {
                        let _ = self.check_expr(a);
                    }
                }
                return (**inner).clone();
            }
        }
        // Grounded methods GM-1: a builtin method on a `Grounded<T>` is the
        // method on `T`, and its result is grounded by the receiver.
        let lookup = crate::builtin_methods::builtin_method_on(&recv_ty, &method_name.name);
        // Tainted methods TM-1: a builtin method on a `Tainted<T>` is the
        // method on `T`, and its result is tainted, as an operator's is.
        // `trusted(...)` stays the only way out.
        let through_tainted = crate::builtin_methods::through_tainted_receiver(&recv_ty, &method_name.name);
        let recv_ty = match recv_ty {
            Type::Tainted(inner) if through_tainted => *inner,
            other => other,
        };
        let through_grounded = lookup.as_ref().is_some_and(|(_, lifted)| *lifted);
        let recv_ty = match recv_ty {
            Type::Grounded(inner) if through_grounded => *inner,
            other => other,
        };
        // Confidence on values CV-2: a method on an `Uncertain<T>` is the
        // method on `T`. A builtin's result is as uncertain as its
        // receiver; a declared method takes the plain value, which is
        // recorded as the conversion it is.
        let through_uncertain = matches!(recv_ty, Type::Uncertain(_));
        let recv_ty = match recv_ty {
            Type::Uncertain(inner) => {
                if lookup.is_none() {
                    self.confidence_conversion_sites.insert(target.span());
                    self.confidence_dropped_sites.insert(target.span());
                    self.confidence_lost_sites.insert(target.span());
                }
                *inner
            }
            other => other,
        };
        // A `Secret` has no method that returns its text; the table's
        // methods on it return another secret or a `Bool`.
        if let Some(ty) = self.refuse_secret_method(&recv_ty, method_name, args) {
            return ty;
        }
        // Builtin-method table (slice 45c): methods on built-in
        // receiver types resolve here — one shared table drives the
        // checker, the lowerer, and the interpreter.
        if let Some((sig, _)) = lookup {
            // A grounded argument grounds the result too, as a grounded
            // operand does, and a tainted argument taints it.
            let mut grounded_call = through_grounded;
            let mut tainted_call = through_tainted;
            // The confidence read out of a value is a plain number.
            let uncertain_call = std::cell::Cell::new(
                through_uncertain
                    && !matches!(
                        sig.kind,
                        crate::builtin_methods::BuiltinMethodKind::Confidence
                            | crate::builtin_methods::BuiltinMethodKind::IgnoreConfidence
                    ),
            );
            let wrapped = |ret: Type, grounded: bool, tainted: bool| {
                let ret = if grounded { crate::builtin_methods::grounded_method_result(ret) } else { ret };
                let ret = if uncertain_call.get() { ret.uncertain() } else { ret };
                if tainted { crate::builtin_methods::tainted_method_result(ret) } else { ret }
            };
            if args.len() != sig.params.len() {
                self.errors.push(TypeError::new(
                    TypeErrorKind::ArityMismatch {
                        callee: method_name.name.clone(),
                        expected: sig.params.len(),
                        got: args.len(),
                    },
                    span,
                ));
                for a in args {
                    let _ = self.check_expr(a);
                }
                return sig.ret;
            }
            // `amount.format_currency(currency, locale)` never rounds, so
            // whether the amount fits is judged once the file is checked.
            if sig.kind == crate::builtin_methods::BuiltinMethodKind::DecimalFormatCurrency {
                self.note_amount_formatted(target, &args[0], target.span());
            }
            // Cryptography (B04): an HMAC key is `Bytes` or a `Secret`,
            // which one table parameter cannot say.
            if sig.kind.is_hmac() {
                self.check_hmac_key(&method_name.name, &args[0]);
                return wrapped(sig.ret, grounded_call, tainted_call);
            }
            // Sequential signature refinement (45j): `fold`'s
            // accumulator type comes from its checked `init`
            // argument, and `map`'s result element type from the
            // lambda argument's checked return type — neither can
            // come from the receiver alone, so the signature is
            // refined as arguments are checked, in order.
            use crate::builtin_methods::BuiltinMethodKind;
            let mut sig = sig;
            let mut first_arg_ty = Type::Unknown;
            // Each argument's checked type, and whether the method takes it
            // grounded, for the grounded rule below.
            let mut arg_types: Vec<(Type, bool)> = Vec::with_capacity(args.len());
            for i in 0..args.len() {
                let param_ty = sig.params[i].clone();
                let arg = &args[i];
                let got = self.check_expr_as(arg, Some(&param_ty));
                // A tainted argument where the plain type is taken is
                // read as that type, and taints the result (TM-1).
                let got = match got {
                    Type::Tainted(inner) if !matches!(param_ty, Type::Tainted(_)) => {
                        tainted_call = true;
                        *inner
                    }
                    other => other,
                };
                if matches!(got, Type::Grounded(_)) && !matches!(param_ty, Type::Grounded(_)) {
                    grounded_call = true;
                }
                arg_types.push((got.clone(), matches!(param_ty, Type::Grounded(_))));
                // An uncertain argument where the plain type is taken is
                // read as that type, and the result is as uncertain.
                let got = match got {
                    Type::Uncertain(inner) if !matches!(param_ty, Type::Uncertain(_)) => {
                        uncertain_call.set(true);
                        *inner
                    }
                    other => other,
                };
                if i == 0 {
                    first_arg_ty = got.clone();
                }
                if sig.kind == BuiltinMethodKind::ListFold && i == 0 {
                    if let Type::Function { params, ret, .. } = &mut sig.params[1] {
                        if let Some(acc) = params.get_mut(0) {
                            *acc = got.clone();
                        }
                        **ret = got.clone();
                    }
                    sig.ret = got.clone();
                }
                if !got.is_assignable_to(&param_ty) {
                    self.errors.push(TypeError::new(
                        self.mismatch(&param_ty, &got, format!("argument to `{}`", method_name.name)),
                        arg.span(),
                    ));
                }
            }
            if matches!(sig.kind, BuiltinMethodKind::ListMap | BuiltinMethodKind::ListShowEach) {
                if let Type::Function { ret, .. } = &first_arg_ty {
                    sig.ret = Type::List(ret.clone());
                }
            }
            if sig.kind == BuiltinMethodKind::ListShowEach {
                self.check_show_each(&args[0], &first_arg_ty);
            }
            // Option/Result refinement (45l): `ok_or`'s error type
            // is its argument's; `map_err`'s is the lambda's checked
            // return type.
            if sig.kind == BuiltinMethodKind::OptionOkOr {
                if let Type::Result(ok, _) = &sig.ret {
                    sig.ret = Type::Result(ok.clone(), Box::new(first_arg_ty.clone()));
                }
            }
            if sig.kind == BuiltinMethodKind::ResultMapErr {
                if let (Type::Result(ok, _), Type::Function { ret, .. }) =
                    (&sig.ret, &first_arg_ty)
                {
                    sig.ret = Type::Result(ok.clone(), ret.clone());
                }
            }
            // Typed JSON (B01): refuse receivers with no JSON form and
            // keep taint on the encoded text.
            if sig.kind == BuiltinMethodKind::JsonEncode {
                sig.ret = self.to_json_result(&recv_ty, span);
            }
            // Regular expressions (B03): the pattern must be a literal
            // the regex parser accepts.
            if sig.kind.is_regex() {
                self.check_regex_arguments(sig.kind, &method_name.name, args);
            }
            // Exact decimals (B06): a literal `places` is 0 to 28.
            self.check_decimal_method_arguments(sig.kind, args);
            if sig.kind == BuiltinMethodKind::SecretDecodeBase64After {
                self.check_secret_key_prefix(args);
            }
            if sig.kind == BuiltinMethodKind::CallerToken {
                self.check_kept_provider(args, span);
            }
            if grounded_call {
                grounded_call = self.method_result_stays_grounded(target, through_grounded, args, &arg_types, sig.kind, &sig.ret, span);
            }
            return wrapped(sig.ret, grounded_call, tainted_call);
        }

        let recv_def_id = match recv_ty {
            Type::Struct(id) => id,
            // The receiver's own type is not known because an error was
            // already reported for it (a field that does not exist, an
            // undefined name). "`<unknown>` has no method" would be a
            // second error for the same mistake, about a type the author
            // never wrote. With no error reported yet, the type is unknown
            // for a reason nobody has been told, and the error stands.
            // The resolver's errors count: a name nothing declares, such
            // as a field's type, is reported there and not here.
            Type::Unknown if !self.errors.is_empty() || !self.resolved.errors.is_empty() => {
                for a in args {
                    let _ = self.check_expr(a);
                }
                return Type::Unknown;
            }
            other => {
                self.errors.push(TypeError::new(
                    TypeErrorKind::UnknownMethod {
                        receiver: self.type_name(&other),
                        method: method_name.name.clone(),
                        suggestion: crate::builtin_methods::closest_builtin_method(&other, &method_name.name)
                            .map(str::to_string),
                        field_holds_function: false,
                    },
                    method_name.span,
                ));
                // Still typecheck remaining args for diagnostics.
                for a in args {
                    let _ = self.check_expr(a);
                }
                return Type::Unknown;
            }
        };

        // 2. Look up the method.
        let method = match self
            .methods
            .get(&recv_def_id)
            .and_then(|m| m.get(&method_name.name))
        {
            Some(m) => {
                self.method_calls.insert(method_name.span, m.def_id);
                m.clone()
            }
            None => {
                let type_name = self.symbols.get(recv_def_id).name.clone();
                // A field that holds a function is called as a value, so
                // the hint says how, rather than naming no method.
                let field_ty = self
                    .types_by_id
                    .get(&recv_def_id)
                    .copied()
                    .and_then(|decl| decl.fields.iter().find(|f| f.name.name == method_name.name))
                    .map(|f| &f.ty);
                let holds_function = field_ty.is_some_and(|ty| matches!(self.type_ref_to_type(ty), Type::Function { .. }));
                self.errors.push(TypeError::new(
                    TypeErrorKind::UnknownMethod {
                        receiver: type_name,
                        method: method_name.name.clone(),
                        // The nearest method the type was given with `extend`.
                        suggestion: self.methods.get(&recv_def_id).and_then(|declared| {
                            crate::builtin_methods::closest_declared_method(declared.keys().map(String::as_str), &method_name.name)
                                .map(str::to_string)
                        }),
                        field_holds_function: holds_function,
                    },
                    method_name.span,
                ));
                for a in args {
                    let _ = self.check_expr(a);
                }
                return Type::Unknown;
            }
        };

        // 3. Build the effective argument list: receiver prepended.
        //    Then dispatch by method kind, reusing the existing
        //    free-call paths.
        let mut effective_args: Vec<Expr> = Vec::with_capacity(args.len() + 1);
        effective_args.push(target.clone());
        effective_args.extend_from_slice(args);

        match method.kind {
            MethodKind::Tool => {
                self.check_tool_call(method.def_id, &method_name.name, &effective_args, span)
            }
            MethodKind::Prompt => {
                self.check_prompt_call(method.def_id, &method_name.name, &effective_args)
            }
            MethodKind::Agent => {
                self.check_agent_call(method.def_id, &method_name.name, &effective_args, span)
            }
        }
    }

    /// `TypeName(field0, field1, ...)` — construct a struct. Field
    /// values must be assignable to each field's declared type.
    /// Returns `Struct(def_id)`.
    /// Sum-variant construction (slice 45h): `Approved("alice")`.
    /// Fields check positionally against the variant declaration;
    /// the value's type is the OWNING sum type.
    pub(super) fn check_variant_constructor(
        &mut self,
        variant_id: DefId,
        name: &str,
        args: &[Expr],
    ) -> Type {
        let Some(found) = self.variant_of(variant_id) else {
            for a in args {
                let _ = self.check_expr(a);
            }
            return Type::Unknown;
        };
        self.check_variant_fields(found, name, args)
    }

    /// The arguments of a variant construction against the variant's
    /// declared fields; answers the owning sum type. One check for
    /// `Shade(3)` and for `lib.Shade(3)`.
    pub(super) fn check_variant_fields(&mut self, found: super::sum_variants::VariantOf<'a>, name: &str, args: &[Expr]) -> Type {
        let (variant, declared_in, owner) = (found.variant, found.module, found.owner);
        if args.len() != variant.fields.len() {
            self.errors.push(TypeError::new(
                TypeErrorKind::ArityMismatch {
                    callee: name.to_string(),
                    expected: variant.fields.len(),
                    got: args.len(),
                },
                self.place_of_a_wrong_count(args),
            ));
        }
        for (i, arg) in args.iter().enumerate() {
            if let Some(field) = variant.fields.get(i) {
                self.check_constant_refinement(name, field, arg);
                let field_ty = self.field_type_in(&field.ty, declared_in);
                let arg_ty = self.check_expr_as(arg, Some(&field_ty));
                if !arg_ty.is_assignable_to(&field_ty) {
                    self.errors.push(TypeError::new(
                        self.mismatch(&field_ty, &arg_ty, format!("field `{}` of `{name}`", field.name.name)),
                        arg.span(),
                    ));
                }
                self.record_if_grounded_coercion(&arg_ty, &field_ty, arg.span());
            } else {
                let _ = self.check_expr(arg);
            }
        }
        owner
    }

    pub(super) fn check_struct_constructor(
        &mut self,
        def_id: DefId,
        name: &str,
        args: &[Expr],
    ) -> Type {
        let ty_decl = *self
            .types_by_id
            .get(&def_id)
            .expect("type DefId not indexed");

        // A type alias (45n) is transparent — it has no constructor
        // of its own. Construct the target type instead.
        if ty_decl.alias.is_some() {
            self.errors.push(TypeError::new(
                TypeErrorKind::StructLiteralInvalid {
                    type_name: name.to_string(),
                    message: "a type alias is not a constructor — construct the target type"
                        .into(),
                },
                ty_decl.span,
            ));
            for a in args {
                let _ = self.check_expr(a);
            }
            return Type::Unknown;
        }

        // A table row built in code may leave out its trailing
        // `revision`; it is then 0, a row never stored (B09).
        let omits_revision =
            args.len() + 1 == ty_decl.fields.len() && crate::table_decl(self.file, ty_decl.span).is_some();
        if args.len() != ty_decl.fields.len() && !omits_revision {
            self.errors.push(TypeError::new(
                TypeErrorKind::ArityMismatch {
                    callee: name.to_string(),
                    expected: ty_decl.fields.len(),
                    got: args.len(),
                },
                self.place_of_a_wrong_count(args),
            ));
        }
        for (i, arg) in args.iter().enumerate() {
            if let Some(field) = ty_decl.fields.get(i) {
                self.check_constant_refinement(name, field, arg);
                let field_ty = self.type_ref_to_type(&field.ty);
                let arg_ty = self.check_expr_as(arg, Some(&field_ty));
                if !arg_ty.is_assignable_to(&field_ty) {
                    self.errors.push(TypeError::new(
                        self.mismatch(&field_ty, &arg_ty, format!("field `{}` of `{name}`", field.name.name)),
                        arg.span(),
                    ));
                }
                self.record_if_grounded_coercion(&arg_ty, &field_ty, arg.span());
            } else {
                let _ = self.check_expr(arg);
            }
        }
        Type::Struct(def_id)
    }

    /// Where a call given the wrong number of values is underlined: its
    /// first value, or the call itself when it has none. Never where the
    /// callee is declared, which may be in another file.
    pub(super) fn place_of_a_wrong_count(&self, args: &[Expr]) -> Span {
        args.first().map_or(self.call_being_checked, Expr::span)
    }

    pub(super) fn check_args_against_params(&mut self, callee_name: &str, params: &[Param], args: &[Expr]) {
        self.check_args_collecting_types(callee_name, params, args, false, None);
    }

    /// Slice 50i: the taint-aware form. Returns each argument's
    /// checked type so callers can apply flow rules (prompt output
    /// contagion, the dangerous-sink refusal). `accepts_tainted`
    /// lets PROMPTS consume `Tainted<T>` where `T` is expected —
    /// analyzing untrusted content is their job (their output then
    /// carries the taint); everything else requires an explicit
    /// `trusted(...)` or a `Tainted<T>`-typed parameter.
    pub(super) fn check_args_collecting_types(
        &mut self,
        callee_name: &str,
        params: &[Param],
        args: &[Expr],
        _accepts_tainted: bool,
        declared_in: Option<&corvid_resolve::ResolvedModule>,
    ) -> Vec<Type> {
        self.check_args_typed(callee_name, params, args, declared_in, false)
    }

    /// [`Self::check_args_collecting_types`], where `admit_effects` reads
    /// each parameter as taking a function value with effects: the
    /// parameters of an agent that declares no limits of its own.
    pub(super) fn check_args_typed(
        &mut self,
        callee_name: &str,
        params: &[Param],
        args: &[Expr],
        declared_in: Option<&corvid_resolve::ResolvedModule>,
        admit_effects: bool,
    ) -> Vec<Type> {
        if params.len() != args.len() {
            self.errors.push(TypeError::new(
                TypeErrorKind::ArityMismatch {
                    callee: callee_name.to_string(),
                    expected: params.len(),
                    got: args.len(),
                },
                self.place_of_a_wrong_count(args),
            ));
        }
        let mut arg_types = Vec::with_capacity(args.len());
        for (i, arg) in args.iter().enumerate() {
            if let Some(param) = params.get(i) {
                if declared_in.is_none() {
                    self.check_constant_argument(callee_name, param, arg);
                }
                let mut param_ty = self.signature_type(&param.ty, declared_in);
                if admit_effects {
                    param_ty = param_ty.admitting_function_effects();
                }
                let arg_ty = self.check_expr_as(arg, Some(&param_ty));
                // `Tainted<T>` where `T` is expected is type-compatible
                // for arg-checking purposes: the taint SINK rule (in
                // `check_tool_call`) owns the refusal, so we suppress
                // the redundant type-mismatch here whether the callee
                // accepts taint (prompts) or refuses it (dangerous
                // tools). Otherwise every blocked injection reports
                // two errors for one cause.
                let tainted_of_assignable = matches!(
                    &arg_ty, Type::Tainted(inner) if inner.is_assignable_to(&param_ty)
                );
                if !tainted_of_assignable && !arg_ty.is_assignable_to(&param_ty) {
                    self.errors.push(TypeError::new(
                        self.mismatch(&param_ty, &arg_ty, format!("argument {} to `{callee_name}`", i + 1)),
                        arg.span(),
                    ));
                }
                self.record_if_grounded_coercion(&arg_ty, &param_ty, arg.span());
                arg_types.push(arg_ty);
            } else {
                arg_types.push(self.check_expr(arg));
            }
        }
        arg_types
    }

    pub(super) fn bump_effect(&mut self, effect: WeakEffect) {
        self.effect_frontier = self.effect_frontier.bumped(effect);
    }

    pub(super) fn update_weak_local_on_assignment(
        &mut self,
        local_id: LocalId,
        value: &Expr,
        local_ty: &Type,
    ) {
        match local_ty {
            Type::Weak(_, _) => {
                let refreshed = self.refresh_frontier_for_expr(value, local_ty);
                self.weak_refresh.insert(local_id, refreshed);
            }
            _ => {
                self.weak_refresh.remove(&local_id);
            }
        }
    }

    fn refresh_frontier_for_expr(&self, expr: &Expr, ty: &Type) -> EffectFrontier {
        match expr {
            Expr::Ident { name, .. } => match self.bindings.get(&name.span) {
                Some(Binding::Local(local_id)) if matches!(ty, Type::Weak(_, _)) => self
                    .weak_refresh
                    .get(local_id)
                    .copied()
                    .unwrap_or(self.effect_frontier),
                _ => self.effect_frontier,
            },
            _ => self.effect_frontier,
        }
    }

    fn refresh_after_upgrade(&mut self, expr: &Expr) {
        if let Expr::Ident { name, .. } = expr {
            if let Some(Binding::Local(local_id)) = self.bindings.get(&name.span) {
                self.weak_refresh.insert(*local_id, self.effect_frontier);
            }
        }
    }

    pub(super) fn merge_weak_refresh(
        &self,
        entry: &HashMap<LocalId, EffectFrontier>,
        left: &HashMap<LocalId, EffectFrontier>,
        right: &HashMap<LocalId, EffectFrontier>,
    ) -> HashMap<LocalId, EffectFrontier> {
        let mut merged = HashMap::new();
        for (local_id, ty) in &self.local_types {
            if !matches!(ty, Type::Weak(_, _)) {
                continue;
            }
            let entry_state = entry.get(local_id).copied().unwrap_or_default();
            let left_state = left.get(local_id).copied().unwrap_or(entry_state);
            let right_state = right.get(local_id).copied().unwrap_or(entry_state);
            merged.insert(*local_id, left_state.meet_min(right_state));
        }
        merged
    }
}
