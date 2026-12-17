//! Which tables native code reads and writes.
//!
//! One rule, asked by the driver before it builds a program and by the
//! runtime when a built program registers its tables, so the two cannot
//! disagree. Native code reads and writes a table's rows through the runtime; what it
//! does not do yet for a column is refused by name, never stored or read
//! some weaker way. See `docs/proposals/tables-in-native-code.md`.

use std::collections::HashMap;

use corvid_types::Type;

use crate::types::{IrTable, IrType};

/// Why native code does not read or write `table` yet, or `None` when it
/// does.
/// `types` are the program's records, for a column that holds one.
pub fn table_not_native(table: &IrTable, types: &[IrType]) -> Option<String> {
    if table.grounded {
        return Some(format!(
            "table `{}` is `grounded`, and native code does not yet ground a row by itself",
            table.name
        ));
    }
    let types_by_id: HashMap<_, _> = types.iter().map(|ty| (ty.id, ty)).collect();
    let record = types_by_id.get(&table.def_id)?;
    record.fields.iter().find_map(|field| {
        let why = if crate::holds(&field.ty, &types_by_id, &|ty| matches!(ty, Type::Secret)) {
            "holds a `Secret`, which native code does not seal and open yet"
        } else if crate::holds(&field.ty, &types_by_id, &|ty| matches!(ty, Type::Embedding(_))) {
            "holds an `Embedding`, which native code does not store yet"
        } else if crate::holds(&field.ty, &types_by_id, &|ty| matches!(ty, Type::Grounded(_))) {
            "holds a `Grounded` value, whose sources native code does not store yet"
        } else {
            return None;
        };
        Some(format!("table `{}`'s column `{}` {why}", table.name, field.name))
    })
}
