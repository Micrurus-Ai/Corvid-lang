//! The start-time check that every table the program declares is in its
//! database. A table is created by a migration, so a program started
//! before its migrations were applied used to listen, and answer the
//! first request that touched a table with a failure. It refuses to start
//! instead, naming each table and the commands that create it.
//!
//! The same for a table that is there and behind its declaration: a
//! column added in the source whose migration was not applied. That
//! program used to start, answer reads, and fail its first write with
//! the engine's own words and no mention of a migration.
//!
//! What is asked and the words of the refusal are the runtime's
//! (`corvid_runtime::tables::TablePresence`), shared with any other
//! server. Then ask the planner about SQLite declarations that no
//! migration holds, including changes to an existing column's type.

use corvid_ir::IrFile;
use corvid_runtime::Runtime;

/// Refuse to start when a database answers that it does not hold a table
/// as declared. A database that cannot be asked does not refuse
/// the start, because nothing is known about its tables: it is named on
/// stderr, and each request that uses it fails with the database named
/// until it can be reached.
/// Return whether the program stores rows for the server's startup message.
pub(crate) async fn refuse_missing_tables(
    command: &str,
    ir: &IrFile,
    runtime: &Runtime,
    source: &str,
    file: &std::path::Path,
) -> anyhow::Result<bool> {
    let tables = corvid_driver::program_tables(ir, source, file);
    let found = corvid_vm::table_presence(ir, runtime, &tables).await;
    for warning in found.warnings() {
        eprintln!("{warning}");
    }
    if let Some(refusal) = found.refusal(command) {
        anyhow::bail!(refusal);
    }
    if tables.iter().any(|table| table.database.engine == corvid_runtime::tables::TableEngine::Sqlite.name()) {
        if let Some(reason) = crate::migrate_plan_cmd::startup_refusal(source, file)? {
            anyhow::bail!("`{command}` did not start: {reason}");
        }
    }
    Ok(!tables.is_empty())
}
