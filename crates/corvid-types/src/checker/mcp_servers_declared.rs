//! A call to an MCP server the project does not declare is refused when
//! the program is checked (`E0290`).
//!
//! The runtime reaches only the servers `corvid.toml` declares under
//! `[mcp.servers.*]`, and answers any other call "not configured". So when
//! a `corvid.toml` is found and a call to `mcp_call` names its server with
//! a literal the file does not declare, the call can never succeed with
//! this project's configuration: a typo in the name, or a module copied
//! without its entry. Before, that was found only when the call ran.
//!
//! What stays a run-time answer:
//!
//! - a server named at run time (`mcp_call(name, ...)`): which name it is
//!   cannot be known here;
//! - source checked with no `corvid.toml` (the REPL, the playground, a
//!   source compiled with no file, or a file outside any project): there
//!   is no project to say what it declares, and a built program may be
//!   given its configuration when it runs (`CORVID_CONFIG`).

use super::runtime_approvals::{string_literal, Place};
use super::Checker;
use crate::errors::{TypeError, TypeErrorKind};
use corvid_ast::Expr;

impl<'a> Checker<'a> {
    /// Refuse a call of `callee` with `args`, written in the file being
    /// checked, when it is `mcp_call` naming a server `corvid.toml` does
    /// not declare. A call checked twice is refused once.
    pub(super) fn refuse_undeclared_mcp_server(&mut self, callee: &Expr, args: &[Expr]) {
        let Some(mcp) = self.mcp else { return };
        let Some(server_arg) = args.first() else { return };
        let Some(server) = string_literal(server_arg) else { return };
        if mcp.servers.contains_key(&server) || !self.calls_mcp(callee, Place::Root) {
            return;
        }
        let config_file = self.config_file.map(|path| path.display().to_string()).unwrap_or_else(|| "corvid.toml".to_string());
        let error = TypeError::new(
            TypeErrorKind::McpServerNotDeclared { server, config_file, declared: mcp.declared_servers() },
            server_arg.span(),
        );
        if !self.errors.iter().any(|said| said.span == error.span && said.kind == error.kind) {
            self.errors.push(error);
        }
    }
}
