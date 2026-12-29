//! The routes a server lists as it starts, under the line that says where
//! it listens. `corvid serve` and a built server print this one list, so a
//! person reads the same routes whichever server they started.
//!
//! Each line names a path the server answers: the program's routes (a live
//! declaration is reached through the page socket, not a path), its
//! actions, the assistants' endpoint, the approvals a held request waits
//! in, the Application Contract, OpenAPI, and the sign-in paths when the
//! server signs people in.

use corvid_ast::RouteResponseKind;
use corvid_ir::IrFile;

use crate::approve_reach::{agent_body_contains_approve, approval_gated};

/// What a route or an action that can wait for a person's approval is
/// marked with, in words an operator reads.
const WAITS: &str = "  (can wait for approval: answers 202 while it waits)";

/// The lines a server prints for the routes of `ir`, in order. `signs_in`
/// is whether the server signs people in, and so answers the sign-in
/// paths.
pub fn start_route_lines(ir: &IrFile, signs_in: bool) -> Vec<String> {
    let mut lines = Vec::new();
    for server in &ir.servers {
        for route in server.routes.iter().filter(|route| route.response_kind != RouteResponseKind::Live) {
            let tag = if agent_body_contains_approve(ir, &route.handler_agent) { WAITS } else { "" };
            lines.push(format!("  {:<6} {}{tag}", route.method.as_str(), route.path));
        }
    }
    for action in &ir.actions {
        // The checker requires an action that can reach an `approve` to
        // say who decides it.
        let tag = if action.approval.is_some() { WAITS } else { "" };
        lines.push(format!("  POST   {}{}{tag}", corvid_types::action_input::ACTIONS_PATH, action.name));
    }
    if ir.actions.iter().any(|action| action.assistants.is_some()) {
        lines.push(format!("  POST   {:<28} -> assistant tools (MCP); each call waits for its person", corvid_runtime::assistant_answers::MCP_PATH));
        lines.push("  POST   /__confirmations/<id>/confirm|decline -> the person decides their assistant's call".to_string());
    }
    // The approval addresses only for a program whose requests can wait
    // for one: listed for every program, they told a reader of a program
    // with no approvals that it had some.
    if approval_gated(ir) {
        lines.push("  GET    /__approvals                -> pending approvals: a page for approvers, JSON for programs".to_string());
        lines.push("  GET    /__approvals/<id>           -> fetch one pending approval".to_string());
        lines.push("  POST   /__approvals/<id>/approve   -> approve + re-execute the original request".to_string());
        lines.push("  POST   /__approvals/<id>/deny      -> deny + drop the pending invocation".to_string());
    }
    lines.push("  GET    /.well-known/corvid         -> the Application Contract".to_string());
    lines.push("  GET    /openapi.json               -> OpenAPI 3.1".to_string());
    if signs_in {
        lines.push("  GET    /auth/<provider>/login      -> begin OAuth login (PKCE + state + nonce)".to_string());
        lines.push("  GET    /auth/<provider>/callback   -> complete login, issue a session cookie".to_string());
        lines.push("  POST   /auth/logout                -> revoke the session + clear the cookie".to_string());
        lines.push("  GET    /auth/session               -> the current authenticated actor".to_string());
    }
    lines
}
