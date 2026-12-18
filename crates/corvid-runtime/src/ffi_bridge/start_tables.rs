//! The check a built program makes before it does its work: every table
//! the program declares is in its database as declared. The questions and
//! the words are the runtime's (`TablePresence`), as under `corvid serve`
//! and the job workers, with the program's own name in the refusal. A
//! built server's runner asks before its server listens, and a job runner
//! before it reads its job.

use crate::tables::{DeclaredTable, TablePresence};

/// Ask about `tables`: each database that could not be asked is named on
/// stderr, and the refusal naming `program` is returned when a table is
/// missing or behind its declaration.
pub(super) fn refusal(tables: &[DeclaredTable], program: &str) -> Option<String> {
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
    found.refusal(program)
}
