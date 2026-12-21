//! Whether each stored table is as its declaration says: the start
//! check's third question, after whether each table and column is there
//! (`TablePresence`) and whether the migrations hold every declared change
//! (`DeclaredSchemas::start_refusal`).
//!
//! A column whose type or nullability was changed by hand, or an index
//! dropped by hand, passes the first two: the table and column are there,
//! and the migration files are unchanged. The planner's own comparison
//! (`stored_differences`) is run on the live database as it stands, read
//! through `LiveSqliteHistory`, which never writes. Every server asks here
//! and refuses in the same words.

use super::migration_history::{difference_lines, Refused};
use super::{stored_differences, DeclaredSchemas, DeclaredTable, LiveSqliteHistory, Rehearse, TableEngine};
use crate::Runtime;

/// What to do about a database changed outside its migrations.
const HAND_EDIT_FIX: &str =
    "the database was changed outside its migrations: put it back as they made it, or, if the change should stay, declare it and run `corvid migrate plan`";

/// The refusal `program` starts with when a SQLite database's stored
/// tables are not as `declared`, or `None` when each is. `tables` are the
/// program's tables as the runtime finds them, which say where each is
/// stored. A database on another engine is not asked yet. A database that
/// cannot be reached is passed over, as the presence check passes it over
/// with a warning; one whose catalog cannot be read is answered as the
/// reason, for the caller to word.
pub async fn hand_edit_refusal(runtime: &Runtime, tables: &[DeclaredTable], declared: &DeclaredSchemas, program: &str) -> Result<Option<String>, String> {
    let mut found = Vec::new();
    let mut asked: Vec<&str> = Vec::new();
    for table in tables {
        let database = table.database.name.as_str();
        if asked.contains(&database) {
            continue;
        }
        asked.push(database);
        let schemas: Vec<_> = declared
            .tables
            .iter()
            .filter(|schema| schema.database == database && schema.engine == TableEngine::Sqlite)
            .cloned()
            .collect();
        if schemas.is_empty() {
            continue;
        }
        let Ok(target) = table.target(None) else { continue };
        let Ok(Some(connection)) = runtime.sqlite_catalog_connection(&target).await else {
            continue;
        };
        let diff = stored_differences(&schemas, &mut LiveSqliteHistory(connection), Rehearse::No).map_err(|e| format!("{e:#}"))?;
        let lines = difference_lines(diff, Refused::DifferenceOnly);
        if !lines.is_empty() {
            found.push(format!("database `{database}` is not stored as declared: {}", lines.join("; ")));
        }
    }
    Ok((!found.is_empty()).then(|| format!("`{program}` did not start: {}; {HAND_EDIT_FIX}", found.join("; "))))
}
