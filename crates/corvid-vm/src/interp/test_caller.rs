//! A test's direct call to an action, made as the person its `caller:`
//! line names (docs/proposals/a-test-calls-as-a-person.md).
//!
//! Before the action runs, before any of its effects, the action's
//! `requires` decides the test's caller as a server decides a signed-in
//! request: `corvid_runtime::route_policy::decide_access`, the one
//! decision both make. A refused call stops with the reason. An admitted
//! one has each `Caller` parameter filled with the caller, in the shape
//! `corvid serve` gives a handler. Only the calls the checker recorded as
//! written in the test are decided; a call inside the action keeps the
//! rules every call has.

use super::Interpreter;
use crate::caller_value::caller_value;
use crate::errors::{InterpError, InterpErrorKind, TestCallerRefusal};
use crate::value::Value;
use corvid_ast::Span;
use corvid_ir::{IrAgent, IrTestCallerWho};
use corvid_runtime::route_policy::{decide_access, AccessRefusal, CallerFacts};
use corvid_types::action_input::is_caller;
use std::collections::HashMap;

impl<'ir> Interpreter<'ir> {
    /// The arguments `agent` runs with when the call at `span` is one the
    /// test makes as its caller: refused, or `args` with each `Caller`
    /// filled in. Any other call keeps `args` as given.
    pub(super) fn as_the_tests_caller(&self, agent: &IrAgent, args: Vec<Value>, span: Span) -> Result<Vec<Value>, InterpError> {
        let Some(caller) = self.test_caller.filter(|caller| caller.calls.contains(&span)) else {
            return Ok(args);
        };
        let Some(action) = self.ir.actions.iter().find(|action| action.agent == agent.id) else {
            return Ok(args);
        };
        let takes_caller: Vec<bool> = agent.params.iter().map(|param| is_caller(&param.ty)).collect();
        let identity = match &caller.who {
            IrTestCallerWho::SignedOut => None,
            IrTestCallerWho::Person { id, display_name, permissions, roles, tenant } => Some(CallerFacts {
                id: id.clone(),
                // No `requires` names a tenant yet, so a missing one only
                // leaves `Caller.tenant` empty, as for a person a server
                // knows in no tenant.
                tenant: tenant.clone().unwrap_or_default(),
                display_name: display_name.clone(),
                roles: roles.clone(),
                permissions: permissions.clone(),
            }),
        };
        let role_permissions: HashMap<String, Vec<String>> = caller.role_permissions.clone().into_iter().collect();
        let admitted = decide_access(&action.policy, identity.as_ref(), &role_permissions, takes_caller.contains(&true)).map_err(|refusal| {
            let refusal = match refusal {
                AccessRefusal::SignedOut => TestCallerRefusal::SignedOut,
                AccessRefusal::Lacks { missing } => TestCallerRefusal::Lacks {
                    who: identity.as_ref().map(|person| person.display_name.clone()).unwrap_or_default(),
                    missing,
                },
            };
            InterpError::new(InterpErrorKind::RefusedForTestCaller { action: action.name.clone(), refusal }, span)
        })?;
        let filled = admitted.as_ref().map(caller_value);
        let mut given = args.into_iter();
        let mut with_callers = Vec::with_capacity(agent.params.len());
        for takes in takes_caller {
            match (takes, &filled) {
                (true, Some(value)) => with_callers.push(value.clone()),
                _ => with_callers.extend(given.next()),
            }
        }
        with_callers.extend(given);
        Ok(with_callers)
    }
}
