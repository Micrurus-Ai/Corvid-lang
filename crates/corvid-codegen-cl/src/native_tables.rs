//! The tables a built program reads, described for the runtime.
//!
//! A built program does not carry the program's types, so at start-up it
//! hands the runtime each table its operations reach, as the runtime's own
//! [`DeclaredTable`] written with `serde_json`: the description the
//! interpreter makes from the same declaration. A table's number in a call
//! is its place in that list. See `docs/proposals/tables-in-native-code.md`.

use std::collections::HashMap;

use corvid_ir::{IrExprKind, IrFile};
use corvid_resolve::DefId;
use corvid_runtime::tables::DeclaredTable;

/// The tables a program's operations reach, numbered in the order they
/// are first reached.
#[derive(Debug, Default)]
pub(crate) struct NativeTables {
    /// The JSON array `corvid_register_tables` reads, or `None` when the
    /// program reaches no table.
    pub declaration: Option<String>,
    /// Each table's number, by the `DefId` of its record.
    pub numbers: HashMap<DefId, i64>,
}

impl NativeTables {
    /// Read from the program as checked, before any pass changes a
    /// record's field types, so each column is described as the
    /// interpreter describes it.
    pub(crate) fn of(ir: &IrFile) -> Self {
        let mut tables = Vec::new();
        let mut numbers = HashMap::new();
        corvid_ir::for_each_expr(ir, &mut |_, expr| {
            let table = match &expr.kind {
                IrExprKind::TableOp { table, .. } | IrExprKind::TableQuery { table, .. } => table,
                _ => return,
            };
            if numbers.contains_key(&table.def_id) {
                return;
            }
            let Some(record) = ir.types.iter().find(|ty| ty.id == table.def_id) else { return };
            numbers.insert(table.def_id, tables.len() as i64);
            tables.push(DeclaredTable::from_ir(table, record));
        });
        let declaration = (!tables.is_empty())
            .then(|| serde_json::to_string(&tables).expect("a declared table is written as JSON"));
        NativeTables { declaration, numbers }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn checked(source: &str) -> IrFile {
        let tokens = corvid_syntax::lex(source).expect("lex");
        let (file, errors) = corvid_syntax::parse_file(&tokens);
        assert!(errors.is_empty(), "{errors:?}");
        let resolved = corvid_resolve::resolve(&file);
        let checked = corvid_types::typecheck(&file, &resolved);
        assert!(checked.errors.is_empty(), "{:?}", checked.errors);
        corvid_ir::lower(&file, &resolved, &checked)
    }

    const TWO_TABLES: &str = r#"
database notes:
    engine: sqlite
    location: "notes.db"

table Note in notes:
    key id: Int numbered
    text: String

table Tag in notes:
    key name: String
    count: Int

agent read(id: Int, name: String) -> Int:
    note = Tag.get(name)
    first = Note.get(id)
    again = Note.get(id)
    return 0
"#;

    /// Each table is numbered once, in the order it is first reached, and
    /// described exactly as the runtime reads it back.
    #[test]
    fn each_table_is_numbered_once_in_the_order_it_is_first_reached() {
        let ir = checked(TWO_TABLES);
        let tables = NativeTables::of(&ir);
        let declared: Vec<DeclaredTable> =
            serde_json::from_str(tables.declaration.as_deref().expect("two tables")).expect("reads back");
        let names: Vec<&str> = declared.iter().map(|table| table.name.as_str()).collect();
        assert_eq!(names, ["Tag", "Note"]);
        assert_eq!(declared[1].keys, ["id"]);
        let number_of = |name: &str| {
            let id = ir.types.iter().find(|ty| ty.name == name).expect("record").id;
            tables.numbers[&id]
        };
        assert_eq!((number_of("Tag"), number_of("Note")), (0, 1));
    }

    #[test]
    fn a_program_with_no_table_registers_none() {
        let ir = checked("agent main() -> Int:\n    return 1\n");
        let tables = NativeTables::of(&ir);
        assert!(tables.declaration.is_none() && tables.numbers.is_empty());
    }
}
