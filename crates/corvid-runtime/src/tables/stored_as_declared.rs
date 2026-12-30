//! Whether each stored table is as its declaration says: the start
//! check's third question, after whether each table and column is there
//! (`TablePresence`) and whether the migrations hold every declared change
//! (`DeclaredSchemas::start_refusal`).
//!
//! A column whose type or nullability was changed by hand, or an index
//! dropped by hand, passes the first two: the table and column are there,
//! and the migration files are unchanged. The planner's own comparison
//! (`stored_differences`) is run on the live database as it stands, read
//! through `LiveSqliteHistory` on SQLite and a `CatalogSnapshot` on
//! PostgreSQL, neither of which writes. Every server asks here
//! and refuses in the same words.

use super::migration_history::{difference_lines, Worded};
use super::{stored_differences, DeclaredSchemas, DeclaredTable, LiveSqliteHistory, Rehearse, TableEngine};
use crate::Runtime;

/// What to do about a database changed outside its migrations.
const HAND_EDIT_FIX: &str =
    "the database was changed outside its migrations: put it back as they made it, or, if the change should stay, declare it and run `corvid migrate plan`";

/// What to do about a PostgreSQL database that is not as declared. Its
/// migrations are not replayed at a start, which needs a scratch database,
/// so either the program or the database may be what changed since they
/// ran. The usual one is first: a column or a query was added to the
/// program and no migration has been planned for it.
const PROGRAM_OR_HAND_EDIT_FIX: &str = "if the program changed since its last migration, run `corvid migrate plan`, review the migration it writes, then `corvid migrate up`; if the database was changed outside its migrations, put it back as they made it";

/// The refusal `program` starts with when a database's stored tables are
/// not as `declared`, or `None` when each is. `tables` are the program's
/// tables as the runtime finds them, which say where each is stored. A
/// SQLite database is read on the program's own connection, a PostgreSQL
/// one through a [`CatalogSnapshot`](super::postgres_catalog::CatalogSnapshot)
/// read on a connection from its pool. A database that
/// cannot be reached is passed over, as the presence check passes it over
/// with a warning; one whose catalog cannot be read is answered as the
/// reason, for the caller to word.
pub async fn hand_edit_refusal(runtime: &Runtime, tables: &[DeclaredTable], declared: &DeclaredSchemas, program: &str) -> Result<Option<String>, String> {
    let (mut found, mut on_postgres) = (Vec::new(), false);
    let mut asked: Vec<&str> = Vec::new();
    for table in tables {
        let database = table.database.name.as_str();
        if asked.contains(&database) {
            continue;
        }
        asked.push(database);
        let schemas: Vec<_> = declared.tables.iter().filter(|schema| schema.database == database).cloned().collect();
        if schemas.is_empty() {
            continue;
        }
        let Ok(target) = table.target(None) else { continue };
        let diff = match schemas[0].engine {
            TableEngine::Sqlite => {
                let Ok(Some(connection)) = runtime.sqlite_catalog_connection(&target).await else {
                    continue;
                };
                stored_differences(&schemas, &mut LiveSqliteHistory(connection), Rehearse::No)
            }
            TableEngine::Postgres { .. } => match runtime.postgres_catalog(&target, &schemas).await.map_err(|e| e.to_string())? {
                Some(mut catalog) => stored_differences(&schemas, &mut catalog, Rehearse::No),
                None => continue,
            },
        }
        .map_err(|e| format!("{e:#}"))?;
        let lines = difference_lines(diff, Worded::AsStored);
        if !lines.is_empty() {
            on_postgres |= matches!(schemas[0].engine, TableEngine::Postgres { .. });
            found.push(format!("database `{database}` is not stored as declared: {}", lines.join("; ")));
        }
    }
    let fix = if on_postgres { PROGRAM_OR_HAND_EDIT_FIX } else { HAND_EDIT_FIX };
    Ok((!found.is_empty()).then(|| format!("`{program}` did not start: {}; {fix}", found.join("; "))))
}
