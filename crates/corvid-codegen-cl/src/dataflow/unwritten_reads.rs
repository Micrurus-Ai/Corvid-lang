//! A read of a local that some path reaches before anything writes it.
//!
//! Native lowering keeps each local in a Cranelift variable, and Cranelift
//! reads a variable no path wrote as zero, in silence. So such a read in a
//! built program would answer `0`, an empty text or the empty list where
//! the interpreter stops on the unbound name. The checker refuses the
//! program first (`E0275`); this is the guard behind it, on the IR native
//! code lowers, after every rewrite the checker never sees.
//!
//! The question is liveness over every local, not only the reference-
//! counted ones ownership tracks: a local live where the agent begins is
//! read on some path before any write. The CFG and liveness are the ones
//! ownership uses (`cfg`, `liveness`), built with `ReadScope::Every`.

use corvid_ir::{IrAgent, IrExpr, IrExprKind};
use corvid_resolve::LocalId;
use std::collections::{BTreeMap, BTreeSet};

use super::cfg::{build_cfg_in, ReadScope};
use super::liveness::compute_liveness;

/// A local some path of an agent reads before anything writes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnwrittenRead {
    pub local_id: LocalId,
    /// The name the source gave it, from the first read of it.
    pub name: String,
    /// Where that first read is.
    pub span: corvid_ast::Span,
}

/// The first local (by id) that some path of `agent` reads before
/// anything writes it, or `None` when every read follows a write.
pub fn unwritten_read(agent: &IrAgent) -> Option<UnwrittenRead> {
    let built = build_cfg_in(agent, ReadScope::Every);
    let liveness = compute_liveness(&built.cfg, &BTreeMap::new());
    let mut bound_before_body: BTreeSet<LocalId> = agent.params.iter().map(|p| p.local_id).collect();
    bound_before_body.extend(bound_inside_expressions(agent));
    let local_id = liveness
        .live_in_at_block(built.cfg.entry)
        .iter()
        .copied()
        .find(|local| !bound_before_body.contains(local))?;
    let (name, span) = first_read(agent, local_id).unwrap_or_else(|| (format!("#{}", local_id.0), agent.span));
    Some(UnwrittenRead { local_id, name, span })
}

/// Locals an expression binds for the sub-expressions it runs, which the
/// statement-level CFG has no write for: a replay arm's `as` capture and a
/// retry's caught failure. (A `match` arm's names, a lambda's parameters
/// and a `parallel for`'s item are left out of the reads already.)
fn bound_inside_expressions(agent: &IrAgent) -> BTreeSet<LocalId> {
    let mut bound = BTreeSet::new();
    corvid_ir::for_each_agent_expr(agent, &mut |expr: &IrExpr| match &expr.kind {
        IrExprKind::Replay { arms, .. } => bound.extend(arms.iter().filter_map(|arm| arm.capture.as_ref()).map(|capture| capture.local_id)),
        IrExprKind::TryRetry { failure: Some(local), .. } => {
            bound.insert(*local);
        }
        _ => {}
    });
    bound
}

/// The name and place of the first read of `local_id` in `agent`.
fn first_read(agent: &IrAgent, local_id: LocalId) -> Option<(String, corvid_ast::Span)> {
    let mut found = None;
    corvid_ir::for_each_agent_expr(agent, &mut |expr: &IrExpr| {
        if found.is_none() {
            if let IrExprKind::Local { local_id: read, name } = &expr.kind {
                if *read == local_id {
                    found = Some((name.clone(), expr.span));
                }
            }
        }
    });
    found
}
