//! A test that says who is calling (docs/proposals/a-test-calls-as-a-person.md):
//! its `caller:` line, the calls it makes to actions directly, and
//! `assert refused`.
//!
//! A direct call to an action in such a test is checked against the
//! action's inputs as a server reads them: every `Caller` parameter is left
//! out, because the test's caller fills it in, as a server fills it in
//! from the signed-in person. The calls are recorded so lowering marks
//! them, and only they are decided at run time.

use super::Checker;
use crate::action_input::is_caller;
use crate::errors::{TypeError, TypeErrorKind};
use corvid_ast::{AgentDecl, Expr, Span, TestCaller, TestCallerWho};
use corvid_resolve::Binding;

impl<'a> Checker<'a> {
    /// The `caller:` line: the program must let people sign in, and each
    /// role must be one its `identity` block declares.
    pub(super) fn check_test_caller(&mut self, caller: &TestCaller) {
        if !self.has_identity {
            self.errors.push(TypeError::new(TypeErrorKind::TestCallerWithoutSignIn, caller.span));
            return;
        }
        let TestCallerWho::Person(person) = &caller.who else { return };
        for role in &person.roles {
            if !self.identity_roles.contains(&role.name) {
                let mut declared: Vec<String> = self.identity_roles.iter().cloned().collect();
                declared.sort();
                self.errors.push(TypeError::new(
                    TypeErrorKind::TestCallerUnknownRole { role: role.name.clone(), declared },
                    role.span,
                ));
            }
        }
    }

    /// A call to `agent` written in a test's body or assertions, when the
    /// agent is an action: `true` when its arguments were checked here.
    /// With a `caller:` line the `Caller` parameters are left out of the
    /// inputs; without one, an action that takes a `Caller` cannot be
    /// called, and the error says which line to add.
    pub(super) fn check_test_action_call(&mut self, agent: &AgentDecl, name: &str, args: &[Expr], span: Span) -> bool {
        let (Some(has_caller), Some(action)) = (self.test_has_caller, agent.action.as_ref()) else {
            return false;
        };
        let takes_caller: Vec<bool> = agent.params.iter().map(|param| is_caller(&self.type_ref_to_type(&param.ty))).collect();
        let any_caller = takes_caller.contains(&true);
        if !has_caller {
            if !any_caller {
                return false;
            }
            self.errors.push(TypeError::new(
                TypeErrorKind::TestCallerNeeded { action: name.to_string(), permissions: action.policy.permissions.clone() },
                span,
            ));
            for arg in args {
                let _ = self.check_expr(arg);
            }
            return true;
        }
        self.test_caller_calls.insert(span);
        if any_caller && args.len() == agent.params.len() {
            self.errors.push(TypeError::new(TypeErrorKind::TestCallerPassed { action: name.to_string() }, span));
            for arg in args {
                let _ = self.check_expr(arg);
            }
            return true;
        }
        let inputs: Vec<corvid_ast::Param> =
            agent.params.iter().zip(&takes_caller).filter(|(_, caller)| !**caller).map(|(param, _)| param.clone()).collect();
        self.check_args_against_params(name, &inputs, args);
        true
    }

    /// `assert refused <call> because <reason>`: the test says who is
    /// calling, and the call is to an action, by its name.
    pub(super) fn check_refused_assert(&mut self, call: &Expr, span: Span) {
        if self.test_has_caller != Some(true) {
            self.errors.push(TypeError::new(TypeErrorKind::RefusedWithoutCaller, span));
        } else if !self.is_direct_action_call(call) {
            self.errors.push(TypeError::new(TypeErrorKind::RefusedNotAnActionCall, call.span()));
        }
        let _ = self.check_expr(call);
    }

    fn is_direct_action_call(&self, call: &Expr) -> bool {
        let Expr::Call { callee, .. } = call else { return false };
        let Expr::Ident { name, .. } = &**callee else { return false };
        matches!(
            self.bindings.get(&name.span),
            Some(Binding::Decl(def_id)) if self.agents_by_id.get(def_id).is_some_and(|agent| agent.action.is_some())
        )
    }
}
