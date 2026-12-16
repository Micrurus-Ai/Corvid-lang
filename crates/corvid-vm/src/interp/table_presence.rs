//! Whether a program's declared tables are in their databases.
//!
//! A table is declared in source and created by a migration, so a program
//! can be started against a database its migrations were never applied
//! to. `corvid serve` asks here before it listens, and refuses to start
//! with each missing table named, instead of answering its first request
//! with a failure.

use corvid_ir::{IrFile, IrTable};

use super::tables::{column_kinds, table_target};

/// What was learned about a program's tables.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TablePresence {
    /// Each `(table, database)` its database answered for and does not
    /// hold, in the order given.
    pub missing: Vec<(String, String)>,
    /// Each `(table, database, column)` whose stored table has no such
    /// column: the source declares it and no migration has added it.
    pub behind: Vec<(String, String, String)>,
    /// Each `(database, reason)` that could not be asked. Nothing is known
    /// about the tables in it.
    pub unreachable: Vec<(String, String)>,
}

/// Ask each of `tables`' databases whether it holds the table. A database
/// that cannot be asked is asked once, and reported with its reason.
pub async fn table_presence(ir: &IrFile, runtime: &corvid_runtime::Runtime, tables: &[IrTable]) -> TablePresence {
    let mut found = TablePresence::default();
    for table in tables {
        let database = &table.database.name;
        if found.unreachable.iter().any(|(unreachable, _)| unreachable == database) {
            continue;
        }
        match is_missing(ir, runtime, table).await {
            Ok(Standing::Missing) => found.missing.push((table.name.clone(), database.clone())),
            Ok(Standing::Lacks(column)) => found.behind.push((table.name.clone(), database.clone(), column)),
            Ok(Standing::AsDeclared) => {}
            Err(reason) => found.unreachable.push((database.clone(), reason)),
        }
    }
    found
}

/// How a stored table stands against its declaration.
enum Standing {
    Missing,
    Lacks(String),
    AsDeclared,
}

async fn is_missing(ir: &IrFile, runtime: &corvid_runtime::Runtime, table: &IrTable) -> Result<Standing, String> {
    let record = ir.types.iter().find(|ty| ty.id == table.def_id).ok_or_else(|| format!("table `{}` has no record type", table.name))?;
    let kinds = column_kinds(record);
    let target = table_target(table, &kinds, None)?;
    if runtime.table_is_missing(&target).await.map_err(|e| e.to_string())? {
        return Ok(Standing::Missing);
    }
    Ok(match runtime.table_lacks_column(&target).await.map_err(|e| e.to_string())? {
        Some(column) => Standing::Lacks(column),
        None => Standing::AsDeclared,
    })
}
