//! What a `live` declaration's query reads, found from the IR: the one
//! analysis `corvid serve` and a built server's build both make, so the
//! two watch the same tables (`docs/proposals/live-routes-in-a-built-server.md`).

use crate::{for_each_expr, IrAgent, IrExprKind, IrFile, IrRoute, IrStmt, IrTable, IrTableFilter};

/// A live declaration's query: its table, and its `order_by` column and
/// direction.
pub struct LiveQuery<'a> {
    pub table: &'a IrTable,
    pub order: Option<&'a str>,
    pub descending: bool,
}

pub fn live_query(route: &IrRoute) -> Option<LiveQuery<'_>> {
    let [IrStmt::Return {
        value: Some(expr), ..
    }] = route.body.stmts.as_slice()
    else {
        return None;
    };
    match &expr.kind {
        IrExprKind::TableQuery {
            table,
            order,
            descending,
            ..
        } => Some(LiveQuery {
            table,
            order: order.as_deref(),
            descending: *descending,
        }),
        _ => None,
    }
}

/// Every table the handler reads through a query: the delivered one, any
/// a list in its condition queries, and each inner `keys()` query's (J5).
pub fn read_tables(ir: &IrFile, handler: &str) -> Vec<IrTable> {
    fn inner_tables(filter: &IrTableFilter, out: &mut Vec<IrTable>) {
        match filter {
            IrTableFilter::And(left, right) | IrTableFilter::Or(left, right) => {
                inner_tables(left, out);
                inner_tables(right, out);
            }
            IrTableFilter::Not(inner) => inner_tables(inner, out),
            IrTableFilter::InQuery { inner, .. } => {
                out.push(inner.table.clone());
                if let Some(filter) = &inner.filter {
                    inner_tables(filter, out);
                }
            }
            _ => {}
        }
    }
    let mut tables = Vec::new();
    for_each_expr(ir, &mut |owner, expr| {
        if owner != handler {
            return;
        }
        if let IrExprKind::TableQuery { table, filter, .. } = &expr.kind {
            tables.push(table.clone());
            if let Some(filter) = filter {
                inner_tables(filter, &mut tables);
            }
        }
    });
    tables
}

/// Whether the handler's body reads its `actor` parameter. A query that
/// does not returns the same rows to every caller.
pub fn reads_actor(ir: &IrFile, agent: &IrAgent) -> bool {
    let Some(actor) = agent.params.iter().find(|p| p.name == "actor") else {
        return false;
    };
    let mut reads = false;
    for_each_expr(ir, &mut |owner, expr| {
        if owner == agent.name
            && matches!(&expr.kind, IrExprKind::Local { local_id, .. } if *local_id == actor.local_id)
        {
            reads = true;
        }
    });
    reads
}
