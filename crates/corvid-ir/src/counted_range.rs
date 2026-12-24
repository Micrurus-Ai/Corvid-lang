//! Which `for` loops count from one number to another without building a
//! list: the one rule both engines ask, so a loop counts on the interpreter
//! exactly when it counts in native code.

use crate::{IrExpr, IrExprKind};
use corvid_types::{BuiltinMethodKind, Type};

/// The start and end of `for n in range(start, end)`: a loop whose
/// iterable is the call itself, as a plain `List<Int>`. Such a loop binds
/// each whole number from `start` up to, not including, `end`, and never
/// holds the list, so it runs over any range a program's numbers allow. A
/// range kept as a value, or a grounded or untrusted one, is built as a
/// list as before.
pub fn counted_range(iter: &IrExpr) -> Option<(&IrExpr, &IrExpr)> {
    match (&iter.kind, &iter.ty) {
        (IrExprKind::BuiltinMethod { kind: BuiltinMethodKind::RangeIntList, receiver, args }, Type::List(item))
            if args.len() == 1 && matches!(**item, Type::Int) =>
        {
            Some((receiver, &args[0]))
        }
        _ => None,
    }
}
