//! Which operands can accompany a grounded value without adding a source.
use super::{stmt::assignment_root, Checker};
use corvid_ast::{visit::walk_block, Block, Expr, Stmt};
use corvid_resolve::{Binding, LocalId};
use std::collections::HashSet;

impl Checker<'_> {
    /// Check the entire body before its first use of a local. A later
    /// write, even on one path, rules out treating it as a constant.
    pub(super) fn single_writes(&self, body: &Block) -> HashSet<LocalId> {
        let mut bound = HashSet::new();
        let mut changed = HashSet::new();
        walk_block(
            body,
            &mut |stmt| {
                let name = match stmt {
                    Stmt::Let { name, .. } => name,
                    Stmt::Assign { target, .. } => {
                        let Expr::Ident { name, .. } = assignment_root(target) else {
                            return;
                        };
                        name
                    }
                    _ => return,
                };
                if let Some(Binding::Local(id)) = self.bindings.get(&name.span) {
                    if matches!(stmt, Stmt::Assign { .. }) || !bound.insert(*id) {
                        changed.insert(*id);
                    }
                }
            },
            &mut |_| {},
        );

        bound.retain(|id| !changed.contains(id));
        bound
    }

    /// Check at the binding, so a later assignment cannot confer sources
    /// on a parameter or on an earlier use of a loop variable.
    pub(super) fn record_constant(&mut self, stmt: &Stmt, single: &HashSet<LocalId>) {
        let Stmt::Let { name, value, .. } = stmt else {
            return;
        };
        let Some(Binding::Local(id)) = self.bindings.get(&name.span) else {
            return;
        };
        if single.contains(id)
            && !self.local_types.contains_key(id)
            && self.written_in_the_program(value)
        {
            self.written_locals.insert(*id);
        }
    }

    pub(super) fn written_in_the_program(&self, expr: &Expr) -> bool {
        match expr {
            Expr::Literal { .. } => true,
            Expr::UnOp { operand, .. } => self.written_in_the_program(operand),
            Expr::List { items, .. } => items.iter().all(|item| self.written_in_the_program(item)),
            Expr::Ident { name, .. } => matches!(
                self.bindings.get(&name.span),
                Some(Binding::Local(id)) if self.written_locals.contains(id)
            ),
            _ => false,
        }
    }
}
