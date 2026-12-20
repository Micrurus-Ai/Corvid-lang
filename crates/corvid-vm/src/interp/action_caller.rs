//! Code calling an action with a caller: the action's `requires`
//! holds for the `Caller` passed in, as it holds for a request.
//!
//! A request reaches an action only after `corvid serve` checks its
//! session. A Corvid caller (a route, a worker, another agent) passes a
//! `Caller` it got from a verified session, and this check stops a route
//! that requires less from lending its caller to an action that requires
//! more: `requires authenticated` cannot call through to `requires
//! permission("board.edit")` for a caller without that permission.
//!
//! The decision is `corvid_runtime::route_policy::decide_access`, the one
//! a server makes for a verified person and a test makes for its
//! `caller:` line.

use super::Interpreter;
use crate::errors::{InterpError, InterpErrorKind};
use crate::value::Value;
use corvid_ast::Span;
use corvid_ir::IrAgent;
use corvid_runtime::route_policy::{decide_access, AccessRefusal, CallerFacts};
use corvid_types::action_input::is_caller;
use std::collections::HashMap;

impl<'ir> Interpreter<'ir> {
    pub(super) fn check_action_caller(&self, agent: &IrAgent, args: &[Value], span: Span) -> Result<(), InterpError> {
        let Some(action) = self.ir.actions.iter().find(|action| action.agent == agent.id) else {
            return Ok(());
        };
        for (param, arg) in agent.params.iter().zip(args) {
            if !is_caller(&param.ty) {
                continue;
            }
            let Value::Struct(caller) = arg else { continue };
            let text = |field: &str| match caller.get_field(field) {
                Some(Value::String(text)) => text.to_string(),
                _ => String::new(),
            };
            let held = |field: &str| -> Vec<String> {
                match caller.get_field(field) {
                    Some(Value::List(items)) => items
                        .iter_cloned()
                        .into_iter()
                        .filter_map(|item| match item {
                            Value::String(text) => Some(text.to_string()),
                            _ => None,
                        })
                        .collect(),
                    _ => Vec::new(),
                }
            };
            // The value already holds every permission its roles grant, so
            // no role map is read again.
            let facts = CallerFacts {
                id: text("id"),
                tenant: text("tenant"),
                display_name: text("display_name"),
                roles: held("roles"),
                permissions: held("permissions"),
            };
            if let Err(AccessRefusal::Lacks { missing }) = decide_access(&action.policy, Some(&facts), &HashMap::new(), true) {
                return Err(InterpError::new(
                    InterpErrorKind::CallerLacksAuthority { action: action.name.clone(), caller: facts.id, missing },
                    span,
                ));
            }
        }
        Ok(())
    }
}
