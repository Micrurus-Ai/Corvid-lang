//! Whether a function value made in one REPL turn can be carried into the
//! next as a typed parameter.
//!
//! A later turn checks its own body, not the body of a function it was
//! handed. A carried function that called a tool, a prompt, an agent or any
//! other declaration would run that call in the later turn with none of that
//! turn's effect, approval or cost checks seeing it. The closure's body also
//! names declarations by the IDs of the compile that made it. So a function
//! is carried only when its body, and every function it captured, uses
//! nothing but the language's own pure operations: arithmetic, comparisons,
//! built-in methods, collection and option literals, field reads, indexing,
//! other lambdas and calls of function-typed locals.

use std::collections::HashSet;

use corvid_ir::{for_each_subexpr, IrCallKind, IrExpr, IrExprKind};
use corvid_resolve::LocalId;
use corvid_vm::{ClosureValue, Value};

/// How deep captured values are followed before refusing, so a value that
/// contains itself ends the walk.
const DEEPEST_CAPTURE: usize = 64;

/// Why `value` cannot be carried to a later turn, or `None` when every
/// function inside it can.
pub(crate) fn why_not_carried(value: &Value) -> Option<String> {
    Walk::default().value(value, 0)
}

#[derive(Default)]
struct Walk {
    /// Closures already checked, by the address of their body.
    seen: HashSet<usize>,
}

impl Walk {
    fn value(&mut self, value: &Value, depth: usize) -> Option<String> {
        if depth > DEEPEST_CAPTURE {
            return Some("it captures values nested too deeply to check".into());
        }
        let depth = depth + 1;
        match value {
            Value::Closure(closure) => {
                if !self.seen.insert(closure.body() as *const IrExpr as usize) {
                    return None;
                }
                if let Some(reason) = body_blocker(closure.body()) {
                    return Some(reason);
                }
                captured(closure).iter().find_map(|(_, captured)| self.value(captured, depth))
            }
            Value::List(list) => list.iter_cloned().iter().find_map(|item| self.value(item, depth)),
            Value::Map(map) => map
                .entries_cloned()
                .iter()
                .find_map(|(key, item)| self.value(key, depth).or_else(|| self.value(item, depth))),
            Value::Struct(record) => {
                let fields: Vec<Value> = record.with_fields(|fields| fields.values().cloned().collect());
                fields.iter().find_map(|field| self.value(field, depth))
            }
            Value::Enum(variant) => variant.fields_cloned().iter().find_map(|field| self.value(field, depth)),
            Value::ResultOk(inner) | Value::ResultErr(inner) | Value::OptionSome(inner) => self.value(&inner.get(), depth),
            Value::Grounded(grounded) => self.value(&grounded.inner.get(), depth),
            Value::Weak(_) | Value::Partial(_) | Value::ResumeToken(_) | Value::Stream(_) => {
                Some("it captures a weak reference, a partial value, a resume token or a stream, which are not carried yet".into())
            }
            _ => None,
        }
    }
}

/// The values a closure's body reads from what it captured. A closure
/// keeps a snapshot of every local in scope when it is made, but only the
/// ones its body reads matter to whether it can be carried, and to what a
/// re-declaration of it must be given.
pub(crate) fn captured(closure: &ClosureValue) -> Vec<(LocalId, Value)> {
    let mut read = std::collections::BTreeSet::new();
    for_each_subexpr(closure.body(), &mut |expr| match &expr.kind {
        IrExprKind::Local { local_id, .. } | IrExprKind::Call { kind: IrCallKind::ClosureLocal { local_id, .. }, .. } => {
            read.insert(*local_id);
        }
        _ => {}
    });
    closure.env_cloned().into_iter().filter(|(local_id, _)| read.contains(local_id)).collect()
}

/// Whether `value` holds a function at all: a closure, or one inside a
/// list, record, option or result.
pub(crate) fn holds_function(value: &Value) -> bool {
    let mut found = false;
    each_closure(value, 0, &mut |_| found = true);
    found
}

/// Every value read by a closure anywhere in `value`, each local once:
/// what the source `value` was built from must be given when it is built
/// again in a later turn.
pub(crate) fn captured_in(value: &Value) -> Vec<(LocalId, Value)> {
    let mut all: Vec<(LocalId, Value)> = Vec::new();
    each_closure(value, 0, &mut |closure| {
        for (local_id, captured) in captured(closure) {
            if !all.iter().any(|(known, _)| *known == local_id) {
                all.push((local_id, captured));
            }
        }
    });
    all
}

/// Each closure in `value`, through lists, records, options and results.
fn each_closure(value: &Value, depth: usize, visit: &mut dyn FnMut(&ClosureValue)) {
    if depth > DEEPEST_CAPTURE {
        return;
    }
    match value {
        Value::Closure(closure) => visit(closure),
        Value::List(list) => list.iter_cloned().iter().for_each(|item| each_closure(item, depth + 1, visit)),
        Value::Struct(record) => {
            let fields: Vec<Value> = record.with_fields(|fields| fields.values().cloned().collect());
            fields.iter().for_each(|field| each_closure(field, depth + 1, visit));
        }
        Value::ResultOk(inner) | Value::ResultErr(inner) | Value::OptionSome(inner) => each_closure(&inner.get(), depth + 1, visit),
        _ => {}
    }
}

/// Whether `expr` only builds a value out of lambdas and literals, as a
/// list, a record or an option, so building it again in a later turn does
/// nothing but make the same value, and that turn's checks see every call
/// inside its lambdas.
pub(crate) fn builds_only(expr: &IrExpr) -> bool {
    match &expr.kind {
        IrExprKind::Lambda { .. } | IrExprKind::Literal(_) | IrExprKind::OptionNone => true,
        IrExprKind::List { items } => items.iter().all(builds_only),
        IrExprKind::OptionSome { inner } => builds_only(inner),
        IrExprKind::StructLiteral { fields, spread: None, .. } => fields.iter().all(|(_, field)| builds_only(field)),
        IrExprKind::Call { kind: IrCallKind::StructConstructor { .. }, args, .. } => args.iter().all(builds_only),
        _ => false,
    }
}

/// The first thing in a closure's body that a later turn could not check.
fn body_blocker(body: &IrExpr) -> Option<String> {
    let mut blocker = None;
    for_each_subexpr(body, &mut |expr| {
        if blocker.is_none() {
            blocker = expr_blocker(expr);
        }
    });
    blocker
}

fn expr_blocker(expr: &IrExpr) -> Option<String> {
    match &expr.kind {
        IrExprKind::Literal(_)
        | IrExprKind::Local { .. }
        | IrExprKind::BuiltinMethod { .. }
        | IrExprKind::FieldAccess { .. }
        | IrExprKind::Index { .. }
        | IrExprKind::BinOp { .. }
        | IrExprKind::WrappingBinOp { .. }
        | IrExprKind::UnOp { .. }
        | IrExprKind::WrappingUnOp { .. }
        | IrExprKind::Lambda { .. }
        | IrExprKind::MapLiteral { .. }
        | IrExprKind::List { .. }
        | IrExprKind::ResultOk { .. }
        | IrExprKind::ResultErr { .. }
        | IrExprKind::OptionSome { .. }
        | IrExprKind::OptionNone => None,
        IrExprKind::Call { kind: IrCallKind::ClosureLocal { .. }, .. } => None,
        IrExprKind::Call { callee_name, .. } => Some(format!("it calls `{callee_name}`")),
        IrExprKind::Decl { name, .. } => Some(format!("it uses `{name}`")),
        IrExprKind::StructLiteral { type_name, .. } => Some(format!("it builds a `{type_name}`")),
        _ => Some("its body does more than pure built-in operations".into()),
    }
}
