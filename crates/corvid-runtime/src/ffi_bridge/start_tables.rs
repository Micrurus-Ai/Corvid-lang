//! The check a built program makes before it does its work: every table
//! the program declares is in its database as declared. The questions and
//! the words are the runtime's (`TablePresence`), as under `corvid serve`
//! and the job workers, with the program's own name in the refusal. A
//! built server's runner asks before its server listens, and a job runner
//! before it reads its job.
//!
//! Then, as there, the migrations in `migrations/` beside the program are
//! asked whether they hold every SQLite declaration
//! ([`DeclaredSchemas::start_refusal`]). They are read at each start, so a
//! migration written after the build counts.

use crate::tables::{DeclaredSchemas, DeclaredTable, TablePresence};

/// Ask about `tables`: each database that could not be asked is named on
/// stderr, and the refusal naming `program` is returned when a table is
/// missing or behind its declaration, or when `declared` needs a change no
/// migration holds.
pub(super) fn refusal(tables: &[DeclaredTable], declared: &DeclaredSchemas, program: &str) -> Option<String> {
    if tables.is_empty() {
        return None;
    }
    let state = super::bridge();
    let runtime = state.corvid_runtime();
    let tables = tables.to_vec();
    let found = super::wait(&state.tokio_handle(), async move { TablePresence::of_tables(&runtime, &tables).await });
    for warning in found.warnings() {
        eprintln!("{warning}");
    }
    if let Some(refusal) = found.refusal(program) {
        return Some(refusal);
    }
    match declared.start_refusal(program, std::path::Path::new("migrations")) {
        Ok(refusal) => refusal,
        Err(error) => Some(format!("`{program}` did not start: {error:#}")),
    }
}
