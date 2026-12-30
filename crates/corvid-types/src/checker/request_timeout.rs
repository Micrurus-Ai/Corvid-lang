//! A request's `timeout:` (docs/proposals/a-request-time-limit-is-declared.md):
//! on a server, as a route's first line, or among an action's first lines,
//! a number of seconds from 1 to 3600 or `none`. A server that declares
//! none is warned about once, by name, for the period `docs/stability.md`
//! gives: how long a request may run is a policy with more than one
//! reasonable answer, so the source says it.

use super::Checker;
use crate::errors::{TypeError, TypeErrorKind, TypeWarning, TypeWarningKind};
use corvid_ast::{Decl, RequestLimit, RequestTimeout, ServerDecl};

/// The longest limit a request may declare, as for a connector's request.
pub const MAX_REQUEST_TIMEOUT_SECS: u64 = 3600;

impl<'a> Checker<'a> {
    pub(super) fn check_server_request_timeout(&mut self, server: &ServerDecl) {
        match &server.timeout {
            Some(declared) => self.check_request_timeout(format!("server `{}`", server.name.name), declared),
            None => self.warnings.push(TypeWarning::new(
                TypeWarningKind::ServerSetsNoTimeLimit { server: server.name.name.clone() },
                server.name.span,
            )),
        }
        for route in &server.routes {
            if let Some(declared) = &route.timeout {
                self.check_request_timeout(format!("route `{} {}`", route.method.as_str(), route.path), declared);
            }
        }
    }

    /// A declared limit's seconds are from 1 to 3600; `none` always holds.
    pub(super) fn check_request_timeout(&mut self, owner: String, declared: &RequestTimeout) {
        if let Some(seconds) = declared.seconds {
            if !(1..=MAX_REQUEST_TIMEOUT_SECS).contains(&seconds) {
                self.errors.push(TypeError::new(TypeErrorKind::RequestTimeoutInvalid { owner, seconds }, declared.span));
            }
        }
    }

    /// Every server answers every action, so an action that declares no
    /// `timeout:` of its own runs under the one its servers declare. When
    /// they declare different ones, which applies would depend on the
    /// server a caller reached, so the action must say.
    pub(super) fn check_action_request_limits(&mut self, decls: &[Decl]) {
        let servers: Vec<&ServerDecl> = decls.iter().filter_map(|decl| match decl {
            Decl::Server(server) => Some(server),
            _ => None,
        }).collect();
        for decl in decls {
            let Decl::Agent(agent) = decl else { continue };
            let Some(spec) = &agent.action else { continue };
            if RequestLimit::for_action(servers.iter().map(|server| server.timeout.as_ref()), spec.timeout.as_ref()).is_none() {
                self.errors.push(TypeError::new(
                    TypeErrorKind::ActionTimeLimitDiffersByServer {
                        action: agent.name.name.clone(),
                        servers: servers.iter().map(|server| server.name.name.clone()).collect(),
                        undeclared: servers.iter().filter(|server| server.timeout.is_none()).map(|server| server.name.name.clone()).collect(),
                    },
                    agent.name.span,
                ));
            }
        }
    }
}
