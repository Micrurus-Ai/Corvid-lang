//! Whether a program's declared tables are in their databases.
//!
//! The questions, the answers and the words of a refusal are the
//! runtime's ([`corvid_runtime::tables::TablePresence`]), so that every
//! server asks and refuses alike. Here each declared table is described
//! as the runtime sees it, which takes the program's own types.

use corvid_ir::{IrFile, IrTable};
pub use corvid_runtime::tables::TablePresence;
use corvid_runtime::tables::DeclaredTable;

/// Ask each of `tables`' databases whether it holds the table as
/// declared. A database that cannot be asked is asked once, and reported
/// with its reason.
pub async fn table_presence(ir: &IrFile, runtime: &corvid_runtime::Runtime, tables: &[IrTable]) -> TablePresence {
    let mut found = TablePresence::default();
    for table in tables {
        let declared = ir.types.iter().find(|ty| ty.id == table.def_id).map(|record| DeclaredTable::from_ir(table, record));
        let target = match &declared {
            Some(declared) => declared.target(None),
            None => Err(format!("table `{}` has no record type", table.name)),
        };
        found.ask(runtime, &table.name, &table.database.name, target.as_ref().map_err(String::clone)).await;
    }
    found
}
