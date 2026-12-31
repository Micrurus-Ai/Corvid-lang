//! Which operands can accompany a grounded value without adding a source.
use super::{stmt::assignment_root, Checker};
use corvid_ast::{visit::walk_block, Block, Expr, Ident, Stmt};
use corvid_resolve::{Binding, LocalId};
use std::collections::{HashMap, HashSet};

impl Checker<'_> {
    /// Check the entire body before its first use of a local. A later
    /// write, even on one path, rules out treating it as a constant. So
    /// does another way to a list ([`Self::shared_lists`]).
    pub(super) fn single_writes(&self, body: &Block) -> HashSet<LocalId> {
        let mut values: HashMap<LocalId, &Expr> = HashMap::new();
        let mut changed = HashSet::new();
        walk_block(
            body,
            &mut |stmt| match stmt {
                Stmt::Let { name, value, .. } => {
                    if let Some(id) = self.local_of(name) {
                        if values.insert(id, value).is_some() {
                            changed.insert(id);
                        }
                    }
                }
                Stmt::Assign { target, .. } => {
                    if let Expr::Ident { name, .. } = assignment_root(target) {
                        changed.extend(self.local_of(name));
                    }
                }
                Stmt::Destructure { pattern, .. } => {
                    crate::effects::bind_pattern_locals(pattern, self.bindings, &mut changed);
                }
                Stmt::For { var, .. } => changed.extend(self.local_of(var)),
                Stmt::Parallel { arms, .. } => changed.extend(arms.iter().filter_map(|arm| self.local_of(&arm.name))),
                Stmt::Return { .. }
                | Stmt::Yield { .. }
                | Stmt::If { .. }
                | Stmt::Atomic { .. }
                | Stmt::While { .. }
                | Stmt::Break { .. }
                | Stmt::Continue { .. }
                | Stmt::Pass { .. }
                | Stmt::Approve { .. }
                | Stmt::Expr { .. } => {}
            },
            &mut |_| {},
        );
        changed.extend(self.shared_lists(body, &values, &changed));
        values.into_keys().filter(|id| !changed.contains(id)).collect()
    }

    fn local_of(&self, name: &Ident) -> Option<LocalId> {
        match self.bindings.get(&name.span) {
            Some(Binding::Local(id)) => Some(*id),
            _ => None,
        }
    }

    /// The lists that something else could write into. A list is a shared
    /// cell: `other = names` and then `other[0] = note` writes into
    /// `names`, and so may an agent it is passed to or a record it is put
    /// in. A list stays a constant only where it is read: beside an
    /// operator, by its own methods and items, by a `for`, as the answer,
    /// or under a second name that is itself only read.
    fn shared_lists(&self, body: &Block, values: &HashMap<LocalId, &Expr>, changed: &HashSet<LocalId>) -> HashSet<LocalId> {
        let named = |expr: &Expr| match expr {
            Expr::Ident { name, .. } => self.local_of(name),
            _ => None,
        };
        // A name given to a list, or to a name of one.
        let is_list = |id: LocalId| {
            let mut at = id;
            for _ in 0..=values.len() {
                match values.get(&at) {
                    Some(Expr::List { .. }) => return true,
                    Some(value) => match named(value) {
                        Some(next) => at = next,
                        None => return false,
                    },
                    None => return false,
                }
            }
            false
        };
        // Each place a local is named, and those of them that only read it.
        let mut uses: HashMap<LocalId, usize> = HashMap::new();
        let mut reads: HashMap<LocalId, usize> = HashMap::new();
        let mut read = |expr: &Expr| {
            if let Some(id) = named(expr) {
                *reads.entry(id).or_default() += 1;
            }
        };
        let mut other_names: Vec<(LocalId, LocalId)> = Vec::new();
        walk_block(
            body,
            &mut |stmt| match stmt {
                Stmt::Let { name, value, .. } => {
                    if let (Some(other), Some(list)) = (self.local_of(name), named(value)) {
                        other_names.push((other, list));
                        read(value);
                    }
                }
                Stmt::Return { value: Some(value), .. } | Stmt::For { iter: value, .. } => read(value),
                _ => {}
            },
            &mut |_| {},
        );
        walk_block(body, &mut |_| {}, &mut |expr| match expr {
            Expr::Ident { .. } => {
                if let Some(id) = named(expr) {
                    *uses.entry(id).or_default() += 1;
                }
            }
            Expr::BinOp { left, right, .. } => {
                read(left);
                read(right);
            }
            Expr::Index { target, .. } => read(target),
            Expr::Call { callee, .. } => {
                if let Expr::FieldAccess { target, .. } = &**callee {
                    read(target);
                }
            }
            // The shorthand `Holder { items }` names a local by its field.
            Expr::StructLiteral { fields, .. } => {
                for id in fields.iter().filter(|field| field.value.is_none()).filter_map(|field| self.local_of(&field.name)) {
                    *uses.entry(id).or_default() += 1;
                }
            }
            _ => {}
        });
        // A list of lists hands out its own items, which can be written into.
        let holds_lists = |id: &LocalId| {
            matches!(values.get(id), Some(Expr::List { items, .. })
                if items.iter().any(|item| matches!(item, Expr::List { .. }) || named(item).is_some_and(is_list)))
        };
        let mut shared: HashSet<LocalId> = values
            .keys()
            .copied()
            .filter(|id| is_list(*id) && (holds_lists(id) || uses.get(id) > reads.get(id)))
            .collect();
        // A second name that is written into, or shared, makes the first so.
        while let Some((_, list)) = other_names
            .iter()
            .find(|(other, list)| is_list(*list) && !shared.contains(list) && (shared.contains(other) || changed.contains(other)))
        {
            shared.insert(*list);
        }
        shared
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
