//! Whether a function value does something outside itself, and the
//! refusal when one that does would go where a function type promises it
//! does not.
//!
//! A lambda's calls count toward the agent where the lambda is written.
//! Called anywhere else, an `@trust(autonomous)` or `@budget` agent, or a
//! `calc`, would run them unseen. So a function type the source writes,
//! `(Int) -> Int`, takes only a function that computes its result, and a
//! lambda that calls a tool, prompt or agent that does something, asks a
//! person or uses the database cannot be passed, stored or returned through
//! one. Three slots take it, since its effects still count where it was
//! written: a built-in method's function parameter (`map`, `filter`), which
//! calls it where the call is written; a parameter of an agent that
//! declares no limits of its own; and a local with a written type, in the
//! body that wrote the lambda.

use super::Checker;
use crate::errors::TypeErrorKind;
use crate::types::Type;
use corvid_ast::{AgentAttribute, AgentDecl, Decl, Expr, Span, Visibility};
use corvid_resolve::{Binding, DefId};
use std::collections::HashSet;

impl<'a> Checker<'a> {
    /// The error for a value of type `got` where `expected` is required:
    /// the plain type mismatch, or, when only a function value's effects
    /// keep it from fitting, a sentence that says so.
    pub(super) fn mismatch(&self, expected: &Type, got: &Type, context: String) -> TypeErrorKind {
        if self.only_effects_differ(expected, got) {
            return TypeErrorKind::FunctionValueHasEffects {
                expected: self.type_name(expected),
                context,
                what: None,
            };
        }
        TypeErrorKind::TypeMismatch {
            expected: self.type_name(expected),
            got: self.type_name(got),
            context,
        }
    }

    /// Whether `got` would fit `expected` but for a function value in it
    /// that has effects.
    pub(super) fn only_effects_differ(&self, expected: &Type, got: &Type) -> bool {
        got.holds_function_with_effects()
            && !got.is_assignable_to(expected)
            && got.without_function_effects().is_assignable_to(expected)
    }

    /// Whether the lambda whose `body` was just checked has effects, and
    /// the first thing it does outside itself. `calls_value` is whether
    /// checking the body called, or handed on, a function value that has
    /// effects.
    pub(super) fn lambda_effects(&self, body: &Expr, calls_value: bool) -> Option<(String, Span)> {
        let mut found = Vec::new();
        let outer = self.walking_for_lambda.replace(true);
        self.purity_findings_expr(body, &mut found);
        self.walking_for_lambda.set(outer);
        match found.into_iter().next() {
            Some(first) => Some(first),
            None if calls_value => Some(("a call to a function value that has effects".into(), body.span())),
            None => None,
        }
    }

    /// The agents of this file that do nothing outside themselves: their
    /// body, and every agent it calls, makes no call of a tool, prompt or
    /// agent that does something, asks no person, uses no database, and
    /// they declare no `uses`. The same walk that decides a lambda has
    /// effects decides it here, so "does nothing" has one meaning. An agent
    /// that calls a function value it is given is judged at the call that
    /// gives it one: a lambda that hands any agent a function with effects
    /// has them (`expr.rs`, the use of a local).
    ///
    /// The effect analysis's effect names are not the measure: a tool or a
    /// prompt declared with no `uses` adds none, yet it acts and costs.
    pub(super) fn agents_that_do_nothing(&self, _file: &corvid_ast::File) -> HashSet<DefId> {
        let mut quiet: HashSet<DefId> = self
            .agents_by_id
            .iter()
            .filter(|(_, agent)| agent.effect_row.effects.is_empty())
            .map(|(id, _)| *id)
            .collect();
        // Agents that call each other and do nothing else do nothing:
        // start from every candidate and take away each that does
        // something, until none does.
        let outer_walk = self.walking_for_lambda.replace(true);
        let outer_quiet = self.quiet_agents.replace(HashSet::new());
        loop {
            self.quiet_agents.replace(quiet.clone());
            let does_something: Vec<DefId> = quiet
                .iter()
                .copied()
                .filter(|id| {
                    let mut found = Vec::new();
                    self.purity_findings_block(&self.agents_by_id[id].body, &mut found);
                    !found.is_empty()
                })
                .collect();
            if does_something.is_empty() {
                break;
            }
            for id in does_something {
                quiet.remove(&id);
            }
        }
        self.quiet_agents.replace(outer_quiet);
        self.walking_for_lambda.set(outer_walk);
        quiet
    }

    /// Whether a call of the agent `def_id`, read while deciding a lambda,
    /// does nothing outside the lambda. A `calc` calls no agent at all.
    pub(super) fn is_quiet_agent_call(&self, def_id: DefId) -> bool {
        self.walking_for_lambda.get() && self.quiet_agents.borrow().contains(&def_id)
    }

    /// Whether the agent `agent` declares no limits of its own, so a
    /// function value with effects may be passed to it: its effects count
    /// toward the agent that wrote the lambda, and nothing here promises
    /// otherwise. The parameter keeps the effects in its type, so the agent
    /// cannot hand it on to one that is limited.
    ///
    /// An agent is limited when it has an effect constraint (`@trust`,
    /// `@budget`, any dimension), an attribute that constrains how it runs
    /// (`@replayable`, `@deterministic`, `@retry`; `@wrapping` is about
    /// arithmetic and does not count), a `uses` row, or when something
    /// outside the file runs it: an action, a scheduled agent, an exported
    /// or `extern "c"` agent.
    pub(super) fn agent_takes_functions_that_do_things(&self, agent: &AgentDecl) -> bool {
        // A schedule of this file that the resolver bound to this agent. An
        // agent another file can schedule is one it can import, so it is
        // `public`, which limits it below.
        let scheduled = self.file.decls.iter().any(|decl| {
            matches!(decl, Decl::Schedule(s) if matches!(self.bindings.get(&s.target.span),
                Some(Binding::Decl(id)) if self.agents_by_id.get(id).is_some_and(|bound| std::ptr::eq(*bound, agent))))
        });
        agent.constraints.is_empty()
            && agent.attributes.iter().all(|attr| matches!(attr, AgentAttribute::Wrapping { .. }))
            && agent.effect_row.effects.is_empty()
            && agent.action.is_none()
            && agent.extern_abi.is_none()
            && matches!(agent.visibility, Visibility::Private)
            && !scheduled
    }
}
