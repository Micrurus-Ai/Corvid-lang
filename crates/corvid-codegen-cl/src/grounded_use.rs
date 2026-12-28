//! A use of a grounded value that native code does not build yet, with
//! where it is written: the words a build error shows, the span, and the
//! declaration or agent that holds it. A span counts from the start of its
//! own file, so the holder is what tells a program of several files which
//! file the span is in (docs/launch/market-readiness.md, item 298).

use corvid_ast::Span;
use corvid_ir::{IrAgent, IrBlock, IrExpr, IrFile, IrStmt};
use corvid_resolve::DefId;

/// A refused use and where it is written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroundedUse {
    /// What was found, in words a build error can show.
    pub found: String,
    /// Where it is written, in the file of [`GroundedUse::written_in`].
    pub span: Span,
    /// The declaration or agent whose text holds the span.
    pub written_in: WrittenIn,
}

/// The declaration or agent a refused use is written in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WrittenIn {
    /// A type, tool or prompt declaration, by name.
    Declaration(String),
    /// An agent, by id: its signature or its body. Two files may each
    /// declare an agent of one name, so the id is what says which file.
    Agent(DefId),
}

impl GroundedUse {
    pub(crate) fn in_declaration(found: String, span: Span, name: &str) -> Self {
        Self { found, span, written_in: WrittenIn::Declaration(name.to_string()) }
    }

    pub(crate) fn in_agent(found: String, span: Span, agent: DefId) -> Self {
        Self { found, span, written_in: WrittenIn::Agent(agent) }
    }
}

/// Every use in `agent`'s body that `in_expr` or `in_stmt` refuses, at any
/// depth, with where each is written: the expressions first, then the
/// statements, each in the order written. A use written inside one already
/// listed, or around one, is left out, so a refused expression is named
/// once and not again for each expression it holds.
pub(crate) fn uses_in_agent(
    agent: &IrAgent,
    in_expr: &mut dyn FnMut(&IrExpr) -> Option<String>,
    in_stmt: &dyn Fn(&IrStmt) -> Option<String>,
) -> Vec<GroundedUse> {
    let mut found: Vec<(String, Span)> = Vec::new();
    corvid_ir::for_each_agent_expr(agent, &mut |expr| {
        if let Some(why) = in_expr(expr) {
            found.push((why, expr.span));
        }
    });
    in_block(&agent.body, in_stmt, &mut found);
    let mut kept: Vec<(String, Span)> = Vec::new();
    for (why, span) in found {
        let overlaps = kept.iter().any(|(_, held)| (held.start <= span.start && span.end <= held.end) || (span.start <= held.start && held.end <= span.end));
        if !overlaps {
            kept.push((why, span));
        }
    }
    kept.into_iter().map(|(why, span)| GroundedUse::in_agent(why, span, agent.id)).collect()
}

/// Each statement in `block`, at any depth, that `in_stmt` refuses.
fn in_block(block: &IrBlock, in_stmt: &dyn Fn(&IrStmt) -> Option<String>, found: &mut Vec<(String, Span)>) {
    for stmt in &block.stmts {
        if let Some(why) = in_stmt(stmt) {
            found.push((why, stmt.span()));
            continue;
        }
        match stmt {
            IrStmt::If { then_block, else_block, .. } => {
                in_block(then_block, in_stmt, found);
                if let Some(else_block) = else_block {
                    in_block(else_block, in_stmt, found);
                }
            }
            IrStmt::While { body, .. } | IrStmt::For { body, .. } | IrStmt::Atomic { body, .. } => in_block(body, in_stmt, found),
            _ => {}
        }
    }
}

/// `uses` without the repeats a lifted function makes. The code generator
/// lifts a function written in place (`items.map(n -> n)`) into an agent
/// of its own, named `__corvid_...`, whose span is where the function is
/// written. A use refused in that agent's signature is the use already
/// refused where the function is written, so it is left out when a use of
/// another agent covers its place; one nothing covers is kept.
pub(crate) fn without_lifted_repeats(ir: &IrFile, uses: Vec<GroundedUse>) -> Vec<GroundedUse> {
    let lifted = |use_: &GroundedUse| match use_.written_in {
        WrittenIn::Agent(id) => ir.agents.iter().any(|agent| agent.id == id && agent.name.starts_with("__corvid_")),
        WrittenIn::Declaration(_) => false,
    };
    let overlaps = |a: Span, b: Span| a.start < b.end && b.start < a.end;
    let written: Vec<(Span, WrittenIn)> = uses.iter().filter(|use_| !lifted(use_)).map(|use_| (use_.span, use_.written_in.clone())).collect();
    uses.into_iter()
        .filter(|use_| !lifted(use_) || !written.iter().any(|(span, held)| matches!(held, WrittenIn::Agent(_)) && *held != use_.written_in && overlaps(*span, use_.span)))
        .collect()
}
