//! `corvid migrate` on Postgres (B09 P4b): the applied-migration history,
//! applying and rolling back migrations, and reading a table's stored
//! columns for the planner.
//!
//! The history lives in the database, in `_corvid_migration_history`, as
//! on SQLite, and every command runs in one transaction under an
//! advisory lock, so two runners never apply the same migration and a
//! failed migration changes nothing. A migration may not end that
//! transaction itself: one that contains `BEGIN`, `COMMIT`, `ROLLBACK`
//! or another transaction-control statement is refused before it runs.
//!
//! The connection string comes from the program's `database` block,
//! never the command line, and a `tls: required` database is verified
//! with the same connector the runtime uses.

use crate::migrate_cmd::{
    load_migration_state, now_unix_seconds, report_migrations, Outcome,
    save_migration_state, scan_migration_files, AppliedMigration, MigrationFile, MigrationState,
};
use anyhow::{bail, Context, Result};
use corvid_runtime::tables::postgres_catalog as catalog;
use corvid_runtime::tables::{unplanned_after_applying, StoredColumn, TableEngine, TableSchema, VerifiedTls};
use crate::migrate_plan_cmd::PostgresHistory;
use crate::migration_sql::transaction_control;
use postgres::{Client, Transaction};
use std::path::Path;

/// Serializes `corvid migrate` runners on one database.
const MIGRATION_LOCK: i64 = 0x636f_7276_6964; // "corvid"

/// Connect to a Postgres database with the declared TLS policy.
pub(crate) fn connect(url: &str, engine: TableEngine) -> Result<Client> {
    let TableEngine::Postgres { tls, .. } = engine else { bail!("not a Postgres database") };
    let config = postgres::Config::from(corvid_runtime::tables::connection_config(url, tls).map_err(|e| anyhow::anyhow!("{e}"))?);
    if tls {
        config.connect(VerifiedTls::new().map_err(|e| anyhow::anyhow!("{e}"))?).map_err(|e| connect_failed(e, tls))
    } else {
        config.connect(postgres::NoTls).map_err(|e| connect_failed(e, tls))
    }
}

/// What a person reads when the database cannot be reached. The driver's
/// error is made into text by the one function that does it, so an
/// address in it never shows a password.
fn connect_failed(error: postgres::Error, tls: bool) -> anyhow::Error {
    let hint = if tls { "; the `database` block says `tls: required`, so the server's certificate must verify" } else { "" };
    anyhow::anyhow!("cannot connect to the Postgres database: {}{hint}", corvid_runtime::library_error::message(&error))
}

/// `corvid migrate status` and `up` against a Postgres database. Once
/// every migration is applied, the live catalog is compared with the
/// program's declarations, as SQLite replays its migrations to compare
/// them: a declared column or index no migration makes is refused.
#[allow(clippy::too_many_arguments)]
pub(crate) fn cmd_migrate(
    action: &str,
    dir: &Path,
    state: &Path,
    label: &str,
    client: &mut Client,
    dry_run: bool,
    details: bool,
    schemas: &[TableSchema],
) -> Result<u8> {
    let migrations = scan_migration_files(dir)?;
    let mut tx = client.transaction()?;
    tx.execute("SELECT pg_advisory_xact_lock($1)", &[&MIGRATION_LOCK])?;
    let (mut migration_state, _) = read_history(&mut tx, state)?;
    // Apply first, so the report is the state the command left.
    let outcome = Outcome::before(action, dry_run, dir, label, &migrations, &migration_state);
    if outcome.applies() {
        apply_pending(&mut tx, &migrations, &mut migration_state)?;
        commit_history(tx, &migration_state, state)?;
    } else {
        drop(tx);
    }
    if outcome.leaves_every_migration_applied() {
        // Read only; the transaction is never committed.
        let mut tx = client.transaction()?;
        if let Some(changes) = unplanned_after_applying(schemas, &mut PostgresHistory(&mut tx))? {
            return Ok(outcome.refuse(&changes.applied_sentence(), details, state, &migrations, &migration_state));
        }
    }
    Ok(outcome.report(details, state, &migrations, &migration_state))
}

/// `corvid migrate down` against a Postgres database.
pub(crate) fn cmd_migrate_down(
    dir: &Path,
    down_dir: &Path,
    state: &Path,
    label: &str,
    client: &mut Client,
    dry_run: bool,
    show: bool,
) -> Result<u8> {
    let migrations = scan_migration_files(dir)?;
    let mut tx = client.transaction()?;
    tx.execute("SELECT pg_advisory_xact_lock($1)", &[&MIGRATION_LOCK])?;
    let (history, _) = read_history(&mut tx, state)?;
    let outcome = Outcome::before("down", dry_run, dir, label, &migrations, &history);
    let details = || {
        if !show {
            // Without `--details`, only what the sentence cannot say.
            for item in crate::migrate_cmd::detect_migration_drift(&migrations, &history) {
                println!("drift: {} {}", item.kind, item.message);
            }
            return;
        }
        if report_migrations("down", dir, state, label, dry_run, &migrations, &history).is_some() {
            println!("down_migrations: {}", down_dir.display());
        }
    };
    let rollback = match outcome.rollback(down_dir, &history, details, show)? {
        std::ops::ControlFlow::Break(code) => return Ok(code),
        std::ops::ControlFlow::Continue(rollback) => rollback,
    };
    let apply = || {
        let sql = std::fs::read_to_string(&rollback.path).with_context(|| format!("cannot read rollback SQL `{}`", rollback.path.display()))?;
        run_migration_sql(&mut tx, &sql).with_context(|| format!("cannot execute rollback for `{}`", rollback.name))?;
        commit_history(tx, &rollback.remaining(), state)
    };
    rollback.finish(label, details, apply())
}

fn read_history(tx: &mut Transaction<'_>, state: &Path) -> Result<(MigrationState, Option<String>)> {
    let initialized: bool = tx
        .query_one("SELECT to_regclass('_corvid_migration_history') IS NOT NULL", &[])?
        .get(0);
    if initialized {
        let row = tx.query_one("SELECT history, pending_export FROM _corvid_migration_history WHERE id = 1", &[])?;
        let history: String = row.get(0);
        return Ok((serde_json::from_str(&history)?, row.get(1)));
    }
    // As on SQLite: a schema that holds no table has had nothing applied,
    // whatever the state file says.
    let tables: i64 = tx.query_one("SELECT count(*) FROM information_schema.tables WHERE table_schema = current_schema()", &[])?.get(0);
    if tables == 0 {
        return Ok((crate::migrate_sqlite::history_of_an_empty_database(state), None));
    }
    Ok((load_migration_state(state)?, None))
}

/// Record the history in the database, commit, then mirror it to the
/// state file. The file is a copy; the database is the record.
fn commit_history(mut tx: Transaction<'_>, migration_state: &MigrationState, state: &Path) -> Result<()> {
    tx.batch_execute(
        "CREATE TABLE IF NOT EXISTS _corvid_migration_history (
            id integer PRIMARY KEY CHECK (id = 1), history text NOT NULL, pending_export text
        )",
    )?;
    tx.execute(
        "INSERT INTO _corvid_migration_history VALUES (1, $1, NULL)
         ON CONFLICT (id) DO UPDATE SET history = EXCLUDED.history, pending_export = NULL",
        &[&serde_json::to_string(migration_state)?],
    )?;
    tx.commit()?;
    save_migration_state(state, migration_state)
}

fn apply_pending(tx: &mut Transaction<'_>, migrations: &[MigrationFile], state: &mut MigrationState) -> Result<()> {
    for migration in migrations {
        let applied = state.migrations.iter().any(|a| a.name == migration.name && a.sha256 == migration.sha256);
        if applied {
            continue;
        }
        let sql = std::fs::read_to_string(&migration.path)
            .with_context(|| format!("cannot read migration SQL `{}`", migration.path.display()))?;
        run_migration_sql(tx, &sql).with_context(|| format!("cannot execute migration `{}`", migration.name))?;
        state.migrations.push(AppliedMigration {
            name: migration.name.clone(),
            sha256: migration.sha256.clone(),
            applied_at: now_unix_seconds(),
        });
    }
    Ok(())
}

/// Run migration SQL inside the runner's transaction, refusing any
/// statement that would end it.
pub(crate) fn run_migration_sql(tx: &mut Transaction<'_>, sql: &str) -> Result<()> {
    refuse_transaction_control(sql)?;
    tx.batch_execute(sql).map_err(|e| anyhow::anyhow!("{}", database_error_detail(&e)))
}

/// Refuse SQL holding a statement that would begin or end the runner's
/// transaction.
pub(crate) fn refuse_transaction_control(sql: &str) -> Result<()> {
    if let Some(statement) = transaction_control(sql) {
        bail!(
            "the migration contains `{statement}`; `corvid migrate` runs each migration in its own transaction, so a migration may not begin or end one"
        );
    }
    Ok(())
}

/// What the database said about a statement it refused.
pub(crate) fn database_error_detail(error: &postgres::Error) -> String {
    match error.as_db_error() {
        Some(db) => corvid_runtime::library_error::message(&db.message()),
        None => corvid_runtime::library_error::message(error),
    }
}

/// A table's columns as stored in the current schema; empty if the table
/// does not exist.
pub(crate) fn stored_columns(tx: &mut Transaction<'_>, table: &str) -> Result<Vec<StoredColumn>> {
    Ok(tx.query(catalog::STORED_COLUMNS_SQL, &[&table])?.iter().map(catalog::stored_column).collect())
}

/// Each `(column, model identity)` the record table holds for `table`
/// (embedding models MI-1); empty when the history has no record table.
pub(crate) fn recorded_models(tx: &mut Transaction<'_>, table: &str) -> Result<Vec<(String, String)>> {
    let exists: bool = tx.query_one(catalog::RECORD_TABLE_EXISTS_SQL, &[&corvid_runtime::tables::EMBEDDING_RECORD_TABLE])?.get(0);
    if !exists {
        return Ok(Vec::new());
    }
    Ok(tx.query(&catalog::recorded_models_sql(), &[&table])?.iter().map(catalog::recorded_model).collect())
}

/// The model identity a column's comment records, as migrations written
/// before the record table did (embeddings E3b).
pub(crate) fn comment_identity(tx: &mut Transaction<'_>, table: &str, column: &str) -> Result<Option<String>> {
    Ok(catalog::comment_identity(&tx.query(catalog::COLUMN_COMMENT_SQL, &[&table, &column])?))
}

/// A table's indexes in the current schema, with their shapes.
pub(crate) fn stored_indexes(tx: &mut Transaction<'_>, table: &str) -> Result<Vec<corvid_runtime::tables::StoredIndex>> {
    Ok(tx.query(catalog::STORED_INDEXES_SQL, &[&table])?.iter().map(catalog::stored_index).collect())
}
