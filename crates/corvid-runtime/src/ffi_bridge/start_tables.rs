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
    let asked = tables.to_vec();
    let found = super::wait(&state.tokio_handle(), async move { TablePresence::of_tables(&runtime, &asked).await });
    for warning in found.warnings() {
        eprintln!("{warning}");
    }
    if let Some(refusal) = found.refusal(program) {
        return Some(refusal);
    }
    match declared.start_refusal(program, std::path::Path::new("migrations")) {
        Ok(Some(refusal)) => return Some(refusal),
        Ok(None) => {}
        Err(error) => return Some(format!("`{program}` did not start: {error:#}")),
    }
    // Then whether each stored table is as declared: a hand edit to the
    // database passes the two questions above.
    let runtime = state.corvid_runtime();
    let (tables, declared, name) = (tables.to_vec(), declared.clone(), program.to_string());
    match super::wait(&state.tokio_handle(), async move { crate::tables::hand_edit_refusal(&runtime, &tables, &declared, &name).await }) {
        Ok(refusal) => refusal,
        Err(reason) => Some(format!("`{program}` did not start: {reason}")),
    }
}
