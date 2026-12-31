//! The SQLite migration-history store behind `corvid migrate`: opening
//! the database, reading and committing the applied-migration history
//! kept in `_corvid_migration_history`, exporting it to the state file,
//! and running migration and rollback SQL inside the runner's
//! transaction.

use crate::migrate_cmd::{
    load_migration_state, now_unix_seconds, save_migration_state, AppliedMigration, MigrationFile, MigrationState,
};
use anyhow::{Context, Result};
use rusqlite::hooks::{AuthAction, AuthContext, Authorization};
use rusqlite::{Connection, OpenFlags, Transaction, TransactionBehavior};
use std::cell::Cell;
use std::path::Path;

pub(crate) fn open_database(database: &Path, writing: bool) -> Result<Option<Connection>> {
    if !writing && !database.try_exists()? {
        return Ok(None);
    }
    let conn = if writing {
        if let Some(parent) = database.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent)?;
        }
        Connection::open(database)
    } else {
        Connection::open_with_flags(database, OpenFlags::SQLITE_OPEN_READ_ONLY)
    };
    let mut conn = conn.with_context(|| format!("cannot open migration database `{}`", database.display()))?;
    // Migrations create and copy money and time columns, which SQLite
    // refuses without their collations (B09 P8a).
    corvid_runtime::tables::register_sqlite_collations(&conn)
        .with_context(|| format!("cannot prepare migration database `{}`", database.display()))?;
    // Only the runner may end the transaction that owns the history
    // update: while a migration's own SQL runs, a `BEGIN`, `COMMIT` or
    // `ROLLBACK` in it is refused. The authorizer is installed here, where
    // the connection is held mutably, and is armed only for that SQL.
    conn.authorizer(Some(|ctx: AuthContext<'_>| match ctx.action {
        AuthAction::Transaction { .. } if MIGRATION_SQL_RUNNING.with(Cell::get) => Authorization::Deny,
        _ => Authorization::Allow,
    }))
    .with_context(|| format!("cannot guard migration database `{}`", database.display()))?;
    Ok(Some(conn))
}

thread_local! {
    /// Whether a migration's own SQL is running on this thread. SQLite
    /// calls the authorizer on the thread that prepares the statement, so
    /// migrations on other threads never see this one's setting.
    static MIGRATION_SQL_RUNNING: Cell<bool> = const { Cell::new(false) };
}

/// Arms the authorizer for as long as it lives, even when the SQL fails
/// or panics.
struct MigrationSqlRunning;

impl MigrationSqlRunning {
    fn start() -> Self {
        MIGRATION_SQL_RUNNING.with(|running| running.set(true));
        Self
    }
}

impl Drop for MigrationSqlRunning {
    fn drop(&mut self) {
        MIGRATION_SQL_RUNNING.with(|running| running.set(false));
    }
}

pub(crate) fn read_history(
    conn: Option<&Connection>,
    path: &Path,
) -> Result<(MigrationState, Option<String>)> {
    if let Some(conn) = conn {
        let initialized: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type = 'table' AND name = '_corvid_migration_history')",
            [], |row| row.get(0),
        )?;
        if initialized {
            let (json, pending): (String, Option<String>) = conn.query_row(
                "SELECT history, pending_export FROM _corvid_migration_history WHERE id = 1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )?;
            return Ok((serde_json::from_str(&json)?, pending));
        }
        // The database is the record of what was applied to it. One that
        // holds no table at all has had nothing applied, whatever the
        // state file says: the file is a copy, and outlives a database
        // that was deleted to start over. Trusting it reported every
        // migration as applied to an empty database, so `up` did nothing
        // and the tables never came back.
        let tables: i64 = conn.query_row("SELECT count(*) FROM sqlite_schema WHERE type = 'table' AND name NOT LIKE 'sqlite_%'", [], |row| row.get(0))?;
        if tables == 0 {
            return Ok((history_of_an_empty_database(path), None));
        }
        // It holds tables and no history: a database migrated before the
        // history was kept in it. The state file is its history.
        return Ok((load_migration_state(path)?, None));
    }
    // No database file yet: nothing has been applied to it.
    Ok((history_of_an_empty_database(path), None))
}

/// The history of a database that holds nothing: empty. When the state
/// file lists migrations as applied, say that it is not being used, so
/// the migrations run again without surprise.
pub(crate) fn history_of_an_empty_database(state_file: &Path) -> MigrationState {
    let listed = load_migration_state(state_file).map(|state| state.migrations.len()).unwrap_or(0);
    if listed > 0 {
        eprintln!(
            "note: this database is empty, so it starts from the first migration; `{}` lists {listed} migration{} as applied to an earlier database, and is not used",
            state_file.display(),
            if listed == 1 { "" } else { "s" }
        );
    }
    MigrationState::default()
}

pub(crate) fn commit_history(tx: Transaction<'_>, state: &MigrationState, action: &str) -> Result<()> {
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS _corvid_migration_history (
        id INTEGER PRIMARY KEY CHECK(id = 1), history TEXT NOT NULL, pending_export TEXT
    )",
    )?;
    tx.execute(
        "INSERT OR REPLACE INTO _corvid_migration_history VALUES (1, ?1, ?2)",
        (serde_json::to_string(state)?, action),
    )?;
    tx.commit()?;
    Ok(())
}

pub(crate) fn export_history(conn: &mut Connection, path: &Path) -> Result<()> {
    // Serialize writers and export the newest committed snapshot.
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let (state, _) = read_history(Some(&tx), path)?;
    save_migration_state(path, &state)?;
    tx.execute(
        "UPDATE _corvid_migration_history SET pending_export = NULL WHERE id = 1",
        [],
    )?;
    tx.commit()?;
    Ok(())
}

pub(crate) fn apply_pending_sql_migrations(
    tx: &Transaction<'_>,
    migrations: &[MigrationFile],
    state: &mut MigrationState,
) -> Result<()> {
    for migration in migrations {
        let applied = state
            .migrations
            .iter()
            .any(|applied| applied.name == migration.name && applied.sha256 == migration.sha256);
        if applied {
            continue;
        }
        let sql = std::fs::read_to_string(&migration.path)
            .with_context(|| format!("cannot read migration SQL `{}`", migration.path.display()))?;
        execute_migration_sql(tx, &sql)
            .with_context(|| format!("cannot execute migration `{}`", migration.name))?;
        state.migrations.push(AppliedMigration {
            name: migration.name.clone(),
            sha256: migration.sha256.clone(),
            applied_at: now_unix_seconds(),
        });
    }
    Ok(())
}

fn execute_migration_sql(tx: &Transaction<'_>, sql: &str) -> rusqlite::Result<()> {
    // The connection's authorizer (see `open_database`) refuses a
    // transaction statement in this SQL while this guard lives.
    let _running = MigrationSqlRunning::start();
    tx.execute_batch(sql)
}

pub(crate) fn execute_rollback_sql(tx: &Transaction<'_>, rollback: &Path, applied_name: &str) -> Result<()> {
    let sql = std::fs::read_to_string(rollback)
        .with_context(|| format!("cannot read rollback SQL `{}`", rollback.display()))?;
    execute_migration_sql(tx, &sql)
        .with_context(|| format!("cannot execute rollback for `{applied_name}`"))?;
    Ok(())
}
