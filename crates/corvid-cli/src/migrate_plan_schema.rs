//! `corvid migrate plan --in-its-own-schema` and `--in-schema NAME`:
//! planning a PostgreSQL program's next migration in the program's own
//! database, which may hold data, inside a schema the plan alone uses.
//!
//! Everything happens in one transaction that is never committed, so
//! the rollback, or a connection that drops, removes the schema and all
//! the migrations made in it. Before anything runs, a migration that
//! names another schema, needs an extension the database does not have,
//! or calls something that acts outside the transaction is refused.
//! While it runs, each statement is checked: a write lock on a table or
//! sequence outside the planning schema, or a changed `search_path`,
//! timeout or role, stops the plan with a refusal naming it.

use crate::migrate_plan_cmd::{plan, PostgresHistory};
use crate::migrate_postgres::{self, database_error_detail, refuse_transaction_control};
use crate::migration_sql::{extension_statement, qualifiers, statements};
use anyhow::{bail, Context, Result};
use corvid_runtime::tables::{scan_migration_files, MigrationFile, MigrationHistory, StoredColumn, StoredIndex, TableSchema};
use postgres::Transaction;
use std::collections::HashMap;
use std::path::Path;

/// How long the plan waits for a lock before it refuses: it never queues
/// behind the application's own work.
const LOCK_TIMEOUT: &str = "2s";
/// The longest one statement may run, and so the longest a table outside
/// the planning schema can be held before the check after it refuses.
const STATEMENT_TIMEOUT: &str = "10s";

/// Where the plan runs.
#[derive(Clone)]
pub(crate) enum PlanningSchema {
    /// A schema the plan creates, and the rollback removes.
    ItsOwn,
    /// An empty schema the person made, for a role that may not create one.
    Named(String),
}

/// Words that act outside the transaction, which no lock shows: a
/// rollback cannot take back what they did.
const LEAVES_THE_TRANSACTION: &[&str] = &[
    // A sequence's number is not rolled back. `nextval` only skips
    // numbers, and the locks refuse it after the statement; `setval` can
    // move a live sequence backwards, so the application's next row would
    // take an id a row already has. It is refused before anything runs.
    "setval",
    "lo_export",
    "pg_file_write",
    "pg_file_rename",
    "pg_file_unlink",
    "pg_terminate_backend",
    "pg_cancel_backend",
    "pg_reload_conf",
    "pg_rotate_logfile",
    "pg_promote",
    "pg_logical_emit_message",
];

/// Plan `schemas` against the program's own database at `url`.
pub(crate) fn plan_in_a_schema(
    source: &Path,
    dir: &Path,
    dry_run: bool,
    schemas: &[TableSchema],
    url: &str,
    place: PlanningSchema,
) -> Result<u8> {
    let migrations = scan_migration_files(dir)?;
    let texts = read_all(&migrations)?;
    for (migration, sql) in migrations.iter().zip(&texts) {
        refuse_transaction_control(sql).with_context(|| format!("migration `{}`", migration.name))?;
        if let Some(call) = leaves_the_transaction(sql) {
            bail!(
                "migration `{}` uses `{call}`, which acts outside the transaction the plan rolls back, so planning it in the program's own database could change something a rollback cannot take back; plan it with `--scratch` against an empty database",
                migration.name
            );
        }
    }

    let mut client = migrate_postgres::connect(url, schemas[0].engine)?;
    let mut tx = client.transaction()?;
    let schema = match &place {
        PlanningSchema::ItsOwn => format!("corvid_plan_{}_{:x}", std::process::id(), random_part()),
        PlanningSchema::Named(name) => name.clone(),
    };
    refuse_other_schemas(&mut tx, &migrations, &texts, &schema)?;
    let extension_schemas = installed_extensions(&mut tx, &migrations, &texts)?;
    let outside = relations_outside(&mut tx, &schema)?;
    match &place {
        PlanningSchema::ItsOwn => {
            tx.batch_execute(&format!("CREATE SCHEMA {}", quote_ident(&schema)))
                .map_err(|e| anyhow::anyhow!("cannot create the planning schema `{schema}`: {}; make an empty schema and name it with `--in-schema NAME`", database_error_detail(&e)))?;
        }
        PlanningSchema::Named(name) => refuse_unless_empty(&mut tx, name)?,
    }
    let mut path = vec![quote_ident(&schema)];
    path.extend(extension_schemas.iter().filter(|s| **s != schema).map(|s| quote_ident(s)));
    tx.execute("SELECT set_config('search_path', $1, true)", &[&path.join(", ")])?;
    tx.execute("SELECT set_config('lock_timeout', $1, true)", &[&LOCK_TIMEOUT])?;
    tx.execute("SELECT set_config('statement_timeout', $1, true)", &[&STATEMENT_TIMEOUT])?;
    let settings = Settings::read(&mut tx)?;

    let mut history = SchemaHistory { inner: PostgresHistory(&mut tx), outside, settings };
    let status = plan(source, dir, dry_run, schemas, &mut history)?;
    // Never committed: the rollback removes the schema and all it holds.
    tx.rollback()?;
    Ok(status)
}

fn read_all(migrations: &[MigrationFile]) -> Result<Vec<String>> {
    migrations
        .iter()
        .map(|m| std::fs::read_to_string(&m.path).with_context(|| format!("cannot read migration `{}`", m.path.display())))
        .collect()
}

/// The first word in `sql` that names something acting outside the
/// transaction. The whole text is read, strings and function bodies too,
/// since `EXECUTE` can run what a string holds.
fn leaves_the_transaction(sql: &str) -> Option<String> {
    let lower = sql.to_ascii_lowercase();
    let words: Vec<&str> = lower.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).filter(|w| !w.is_empty()).collect();
    for (i, word) in words.iter().enumerate() {
        if word.starts_with("dblink") || LEAVES_THE_TRANSACTION.contains(word) {
            return Some((*word).to_string());
        }
        if *word == "program" && i > 0 && matches!(words[i - 1], "to" | "from") {
            return Some(format!("{} program", words[i - 1]));
        }
    }
    // `COPY ... TO` a file writes outside the database.
    for statement in lower.split(';') {
        let words: Vec<&str> = statement.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).filter(|w| !w.is_empty()).collect();
        if let Some(copy) = words.iter().position(|w| *w == "copy") {
            if words[copy..].contains(&"to") {
                return Some("copy ... to".into());
            }
        }
    }
    None
}

/// Refuse a migration that names a schema other than the planning one:
/// it would reach outside it. A name before a `.` is a schema only when
/// the database has a schema of that name, so `notes.id` is not one.
fn refuse_other_schemas(tx: &mut Transaction<'_>, migrations: &[MigrationFile], texts: &[String], planning: &str) -> Result<()> {
    let names: Vec<String> = tx.query("SELECT nspname::text FROM pg_catalog.pg_namespace", &[])?.iter().map(|row| row.get(0)).collect();
    for (migration, sql) in migrations.iter().zip(texts) {
        if let Some(schema) = qualifiers(sql).into_iter().find(|q| q != planning && names.contains(q)) {
            bail!(
                "migration `{}` names schema `{schema}`; the plan runs in a schema of its own and may not reach outside it, so write the names without a schema, or plan with `--scratch` against an empty database",
                migration.name
            );
        }
    }
    Ok(())
}

/// The schema of each extension the migrations create, which must
/// already be installed: creating one changes the whole database. A
/// migration that changes or removes an extension is refused.
fn installed_extensions(tx: &mut Transaction<'_>, migrations: &[MigrationFile], texts: &[String]) -> Result<Vec<String>> {
    let mut schemas = Vec::new();
    for (migration, sql) in migrations.iter().zip(texts) {
        for statement in statements(sql) {
            let Some((verb, extension)) = extension_statement(statement) else { continue };
            if verb != "CREATE" {
                bail!(
                    "migration `{}` runs `{verb} EXTENSION {extension}`, which changes the whole database, not one schema; plan it with `--scratch` against an empty database",
                    migration.name
                );
            }
            let installed = tx.query(
                "SELECT n.nspname::text FROM pg_catalog.pg_extension e JOIN pg_catalog.pg_namespace n ON n.oid = e.extnamespace WHERE e.extname = $1",
                &[&extension],
            )?;
            let Some(row) = installed.first() else {
                bail!(
                    "migration `{}` creates extension `{extension}`, which this database does not have; creating an extension changes the whole database, not one schema, so install it first (`CREATE EXTENSION {extension};`, by the database's owner) or plan with `--scratch` against an empty database",
                    migration.name
                );
            };
            let schema: String = row.get(0);
            if !schemas.contains(&schema) {
                schemas.push(schema);
            }
        }
    }
    Ok(schemas)
}

/// Every table, sequence, index and view outside the planning schema
/// and PostgreSQL's own, by its identifier, with what it is and its name.
fn relations_outside(tx: &mut Transaction<'_>, planning: &str) -> Result<HashMap<u32, (&'static str, String)>> {
    let rows = tx.query(
        "SELECT c.oid, c.relkind::text, n.nspname::text, c.relname::text
           FROM pg_catalog.pg_class c JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace
          WHERE n.nspname NOT IN ('pg_catalog', 'information_schema') AND n.nspname NOT LIKE 'pg_toast%'
            AND n.nspname NOT LIKE 'pg_temp%' AND n.nspname <> $1",
        &[&planning],
    )?;
    Ok(rows
        .iter()
        .map(|row| {
            let kind = match row.get::<_, String>(1).as_str() {
                "S" => "sequence",
                "i" | "I" => "index",
                "v" | "m" => "view",
                _ => "table",
            };
            (row.get::<_, u32>(0), (kind, format!("{}.{}", row.get::<_, String>(2), row.get::<_, String>(3))))
        })
        .collect())
}

fn refuse_unless_empty(tx: &mut Transaction<'_>, name: &str) -> Result<()> {
    let row = tx.query_opt(
        "SELECT (SELECT count(*) FROM pg_catalog.pg_class WHERE relnamespace = n.oid)
              + (SELECT count(*) FROM pg_catalog.pg_proc WHERE pronamespace = n.oid)
              + (SELECT count(*) FROM pg_catalog.pg_type t WHERE t.typnamespace = n.oid AND t.typrelid = 0
                   AND NOT EXISTS (SELECT 1 FROM pg_catalog.pg_type e WHERE e.typarray = t.oid))
           FROM pg_catalog.pg_namespace n WHERE n.nspname = $1",
        &[&name],
    )?;
    let Some(row) = row else {
        bail!("there is no schema `{name}` to plan in; make an empty one with `CREATE SCHEMA {};` and name it again", quote_ident(name));
    };
    let held: i64 = row.get(0);
    if held > 0 {
        bail!("schema `{name}` is not empty ({held} things are in it); the planner applies every migration there, so name an empty schema, never one that holds data");
    }
    Ok(())
}

/// The settings a migration must leave as the plan set them.
#[derive(PartialEq)]
struct Settings {
    search_path: String,
    lock_timeout: String,
    statement_timeout: String,
    role: String,
}

impl Settings {
    fn read(tx: &mut Transaction<'_>) -> Result<Self> {
        let row = tx.query_one(
            "SELECT current_setting('search_path'), current_setting('lock_timeout'), current_setting('statement_timeout'), current_user::text",
            &[],
        )?;
        Ok(Settings { search_path: row.get(0), lock_timeout: row.get(1), statement_timeout: row.get(2), role: row.get(3) })
    }

    /// The first setting `now` differs in, by name.
    fn changed(&self, now: &Settings) -> Option<&'static str> {
        if self.search_path != now.search_path {
            Some("search_path")
        } else if self.lock_timeout != now.lock_timeout {
            Some("lock_timeout")
        } else if self.statement_timeout != now.statement_timeout {
            Some("statement_timeout")
        } else if self.role != now.role {
            Some("the role")
        } else {
            None
        }
    }
}

/// The history in the planning schema: each statement runs on its own
/// and is checked before the next.
struct SchemaHistory<'a, 'c> {
    inner: PostgresHistory<'a, 'c>,
    outside: HashMap<u32, (&'static str, String)>,
    settings: Settings,
}

impl SchemaHistory<'_, '_> {
    fn run_one(&mut self, statement: &str) -> Result<()> {
        let tx = &mut *self.inner.0;
        if let Err(error) = tx.batch_execute(statement) {
            use postgres::error::SqlState;
            let code = error.code();
            return Err(match code {
                Some(code) if *code == SqlState::LOCK_NOT_AVAILABLE => anyhow::anyhow!(
                    "`{}` waited for a lock another connection holds; the plan does not queue behind the database's own work, and a statement in its own schema should need nothing another connection uses, so plan it with `--scratch` against an empty database",
                    excerpt(statement)
                ),
                Some(code) if *code == SqlState::QUERY_CANCELED => anyhow::anyhow!(
                    "`{}` ran longer than {STATEMENT_TIMEOUT}, the most one statement may take when planning in the program's own database; plan it with `--scratch` against an empty database",
                    excerpt(statement)
                ),
                _ => anyhow::anyhow!("{}", database_error_detail(&error)),
            });
        }
        let locked = tx.query(
            "SELECT relation, mode::text FROM pg_catalog.pg_locks
              WHERE pid = pg_backend_pid() AND locktype = 'relation' AND granted AND mode <> 'AccessShareLock'",
            &[],
        )?;
        // A table is named before its sequence or index, which a write to
        // it locks as well.
        let rank = |kind: &str| ["table", "sequence", "view", "index"].iter().position(|k| *k == kind).unwrap_or(4);
        let reached = locked.iter().filter_map(|row| self.outside.get(&row.get::<_, u32>(0))).min_by_key(|(kind, name)| (rank(kind), name.clone()));
        if let Some((kind, name)) = reached {
            let kept = if *kind == "sequence" {
                "the rollback keeps the rest of the database as it was, but a sequence's number is not rolled back, so its next number skips"
            } else {
                "the rollback keeps the database as it was"
            };
            bail!(
                "`{}` writes to {kind} `{name}`, outside the schema the plan runs in, so the plan stops here; {kept}. A migration that reaches the database's own tables must be planned with `--scratch` against an empty database",
                excerpt(statement)
            );
        }
        let now = Settings::read(tx)?;
        if let Some(setting) = self.settings.changed(&now) {
            bail!(
                "`{}` changes {setting}, which the plan sets to keep every statement in its own schema and to stop one that waits or runs long; a migration may not change it when planning in the program's own database, so plan it with `--scratch` against an empty database",
                excerpt(statement)
            );
        }
        Ok(())
    }
}

impl MigrationHistory for SchemaHistory<'_, '_> {
    fn run(&mut self, sql: &str) -> Result<()> {
        refuse_transaction_control(sql)?;
        for statement in statements(sql) {
            self.run_one(statement)?;
        }
        Ok(())
    }

    fn stored_columns(&mut self, table: &str) -> Result<Vec<StoredColumn>> {
        self.inner.stored_columns(table)
    }

    fn recorded_models(&mut self, table: &str) -> Result<Vec<(String, String)>> {
        self.inner.recorded_models(table)
    }

    fn legacy_comments(&mut self, schema: &TableSchema) -> Result<HashMap<String, String>> {
        self.inner.legacy_comments(schema)
    }

    fn stored_indexes(&mut self, table: &str) -> Result<Vec<StoredIndex>> {
        self.inner.stored_indexes(table)
    }
}

/// A statement's first line, shortened, for a refusal.
fn excerpt(statement: &str) -> String {
    let line = statement.lines().map(str::trim).find(|l| !l.is_empty() && !l.starts_with("--")).unwrap_or(statement);
    if line.chars().count() > 80 {
        format!("{}...", line.chars().take(77).collect::<String>())
    } else {
        line.to_string()
    }
}

fn quote_ident(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

/// A part of the planning schema's name that two plans started in the
/// same process tick do not share.
fn random_part() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
    hasher.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0));
    hasher.finish() & 0xffff_ffff
}

#[cfg(test)]
mod tests {
    use super::{excerpt, leaves_the_transaction};

    #[test]
    fn what_acts_outside_the_transaction_is_named() {
        assert_eq!(leaves_the_transaction("SELECT dblink_exec('x', 'DROP TABLE t')").as_deref(), Some("dblink_exec"));
        assert_eq!(leaves_the_transaction("COPY t TO PROGRAM 'rm -rf /'").as_deref(), Some("to program"));
        assert_eq!(leaves_the_transaction("COPY (SELECT 1) TO '/tmp/out'").as_deref(), Some("copy ... to"));
        assert_eq!(leaves_the_transaction("DO $$ BEGIN PERFORM lo_export(1, '/tmp/x'); END $$").as_deref(), Some("lo_export"));
        assert_eq!(leaves_the_transaction("CREATE TABLE t (a int); COPY t FROM STDIN"), None);
        assert_eq!(leaves_the_transaction("CREATE TABLE program (a int)"), None);
        assert_eq!(leaves_the_transaction("SELECT setval('public.notes_id_seq', 1, false)").as_deref(), Some("setval"));
        assert_eq!(leaves_the_transaction("CREATE TABLE t (id serial, a int)"), None);
    }

    #[test]
    fn an_excerpt_is_the_first_line_that_says_something() {
        assert_eq!(excerpt("-- why\nDROP TABLE t\nCASCADE"), "DROP TABLE t");
        assert_eq!(excerpt(&"x".repeat(100)).len(), 80);
    }
}
