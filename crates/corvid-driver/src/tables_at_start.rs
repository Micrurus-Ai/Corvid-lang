//! The start-time check that every table the program declares is in its
//! database, as declared. A table is created by a migration, so a program
//! started before its migrations were applied used to listen, and answer
//! the first request that touched a table with a failure. It refuses to
//! start instead, naming each table and the commands that create it.
//!
//! The same for a table that is there and behind its declaration: a
//! column added in the source whose migration was not applied. That
//! program used to start, answer reads, and fail its first write with
//! the engine's own words and no mention of a migration.
//!
//! What is asked and the words of the refusal are the runtime's
//! (`corvid_runtime::tables::TablePresence`), shared with any other
//! server. Then ask the planner about SQLite declarations that no
//! migration holds, including changes to an existing column's type, and
//! whether each stored table, on SQLite or PostgreSQL, is as declared.
//!
//! Every command that opens a program's own tables asks here before the
//! program's first statement runs: `corvid serve` and the job workers
//! through [`refuse_missing_tables`], on the runtime they go on to use,
//! and `corvid run` and `corvid act` through [`refusal_before_a_run`]. A
//! built server and a built job runner ask the same runtime functions
//! (`corvid_runtime`'s `ffi_bridge::start_tables`). `corvid test` does not
//! ask: a test never opens the application's database.

use corvid_ir::{IrFile, IrTable};
use corvid_runtime::Runtime;
use std::path::Path;

/// Refuse to start when a database answers that it does not hold a table
/// as declared. A database that cannot be asked does not refuse
/// the start, because nothing is known about its tables: it is named on
/// stderr, and each request that uses it fails with the database named
/// until it can be reached.
/// Return whether the program stores rows for the server's startup message.
///
/// A refusal is an error made with [`crate::refused::refused`], so the
/// command exits 1, as a built server that refuses to start does.
pub async fn refuse_missing_tables(
    command: &str,
    ir: &IrFile,
    runtime: &Runtime,
    source: &str,
    file: &Path,
) -> anyhow::Result<bool> {
    let tables = crate::program_tables(ir, source, file);
    refuse_unready(command, ir, runtime, source, file, &tables).await?;
    Ok(!tables.is_empty())
}

/// The refusal `command` (`corvid run`, `corvid act`) ends with before it
/// runs any of the program, or `None` when each declared table is in its
/// database as declared, and when the program declares no table.
///
/// It is asked whether or not this run would reach a table: which
/// statements a run reaches depends on its input, and a program that ran
/// today on a table its declaration no longer describes would read or
/// write it wrongly on the day its input took it there.
///
/// The questions are asked on a runtime of their own, which is closed
/// before the program starts, so the answer is the same whichever engine
/// then runs the program: `corvid run` asks before it chooses one. A
/// database that cannot be asked is named on stderr and does not refuse
/// the run.
pub fn refusal_before_a_run(command: &str, ir: &IrFile, source: &str, file: &Path) -> Option<String> {
    let tables = crate::program_tables(ir, source, file);
    if tables.is_empty() {
        return None;
    }
    let asked = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(anyhow::Error::from).and_then(|tokio| {
        let runtime = Runtime::builder().build();
        tokio.block_on(refuse_unready(command, ir, &runtime, source, file, &tables))
    });
    asked.err().map(|refusal| format!("{refusal:#}"))
}

/// The three questions, for `tables`: is each table and column there, do
/// the migrations hold every declared change, and is each stored table as
/// declared.
async fn refuse_unready(command: &str, ir: &IrFile, runtime: &Runtime, source: &str, file: &Path, tables: &[IrTable]) -> anyhow::Result<()> {
    let found = corvid_vm::table_presence(ir, runtime, tables).await;
    for warning in found.warnings() {
        eprintln!("{warning}");
    }
    if let Some(refusal) = found.refusal(command) {
        return Err(crate::refused::refused(refusal));
    }
    // Then whether the migrations hold every SQLite declaration, and
    // whether each stored table, on either engine, is as declared: the
    // questions a built server asks, through the same runtime functions.
    // Serve has no Postgres scratch database to replay migrations on, so
    // the first is asked of SQLite only; the second reads the live catalog.
    if !tables.is_empty() {
        let declared = crate::declared_schemas(source, file)
            .map_err(|diagnostics| anyhow::anyhow!("{}", crate::render_all_pretty(&diagnostics, file, source)))?;
        if let Some(refusal) = declared.start_refusal(command, Path::new("migrations"))? {
            return Err(crate::refused::refused(refusal));
        }
        let stored = crate::declared_tables(ir, source, file);
        match corvid_runtime::tables::hand_edit_refusal(runtime, &stored, &declared, command).await {
            Ok(None) => {}
            Ok(Some(refusal)) => return Err(crate::refused::refused(refusal)),
            Err(reason) => return Err(crate::refused::refused(format!("`{command}` did not start: {reason}"))),
        }
    }
    Ok(())
}
