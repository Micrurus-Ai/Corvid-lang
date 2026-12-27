//! The locals an expression reads without binding them: what a lambda
//! captures. Native code lifts by it, and both engines decide by it
//! whether a function given to a prompt in a durable job captures a value.

use crate::{IrExpr, IrExprKind, IrPattern};
use corvid_resolve::LocalId;
use std::collections::{BTreeMap, HashSet};

/// The locals `expr` reads that it does not bind itself, with their
/// names and types, in a stable order.
pub fn free_locals(expr: &IrExpr) -> BTreeMap<LocalId, (String, corvid_types::Type)> {
    let mut bound = HashSet::new();
    crate::for_each_subexpr(expr, &mut |e| match &e.kind {
        IrExprKind::Match { arms, .. } => {
            for arm in arms {
                pattern_binds(&arm.pattern, &mut bound);
            }
        }
        IrExprKind::Lambda { params, .. } => {
            for param in params {
                bound.insert(param.local_id);
            }
        }
        _ => {}
    });
    let mut free = BTreeMap::new();
    crate::for_each_subexpr(expr, &mut |e| {
        if let IrExprKind::Local { local_id, name } = &e.kind {
            if !bound.contains(local_id) {
                free.entry(*local_id).or_insert_with(|| (name.clone(), e.ty.clone()));
            }
        }
    });
    free
}

fn pattern_binds(pattern: &IrPattern, out: &mut HashSet<LocalId>) {
    let mut ids = Vec::new();
    pattern.bound_locals(&mut ids);
    out.extend(ids);
}
