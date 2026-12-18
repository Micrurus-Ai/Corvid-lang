//! `corvid migrate plan <source>` (B09): write the migration that
//! brings the stored tables to the program's declarations.
//!
//! The migration files are the schema's history, so the planner applies
//! every existing migration to a database and compares the declared
//! tables with what that leaves. A table no migration creates gets a
//! `CREATE TABLE`; a stored table that differs gets the change
//! [`plan_table_change`] plans, or its refusals. The new file is checked
//! by running it on the history before it is written.
//!
//! On SQLite the history is an in-memory database. Postgres migrations
//! cannot run there, so a Postgres program names a scratch database with
//! `--scratch ENV_VAR`: the planner refuses one that is not empty, applies
//! the migrations inside a transaction, and rolls the transaction back,
//! so the scratch database ends as it began.

use crate::migrate_cmd::{migration_version, scan_migration_files, MigrationFile};
use crate::migrate_postgres;
use crate::migrate_target::{each_history, program_databases};
use anyhow::{bail, Context, Result};
use corvid_runtime::tables::{
    create_record_table_sql, create_table_sql_on, plan_embedding_records, plan_index_changes, plan_table_change, StoredColumn, TableEngine,
    TableSchema, EMBEDDING_RECORD_TABLE,
};
use std::collections::HashMap;
use rusqlite::Connection;
use std::path::Path;

/// The source as the migration file names it: its place under the
/// directory the command ran in, with `/` between parts, or its file name
/// when it is somewhere else. A migration is committed, so it never
/// carries where the project is on one machine, which holds a person's
/// home directory and user name.
fn shown_source(source: &Path) -> String {
    let under_here = std::env::current_dir().ok().and_then(|here| source.strip_prefix(here).ok().map(Path::to_path_buf));
    let shown = match under_here {
        Some(relative) => relative,
        None if source.is_absolute() => source.file_name().map(Into::into).unwrap_or_default(),
        None => source.to_path_buf(),
    };
    shown.components().map(|part| part.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/")
}

pub(crate) fn program_schemas(text: &str, source: &Path) -> Result<Vec<TableSchema>> {
    corvid_driver::table_schemas(text, source)
        .map_err(|diagnostics| anyhow::anyhow!("{}", corvid_driver::render_all_pretty(&diagnostics, source, text)))
}

pub(crate) fn cmd_migrate_plan(source: &Path, dir: &Path, dry_run: bool, scratch: Option<&str>) -> Result<u8> {
    let text = std::fs::read_to_string(source).with_context(|| format!("cannot read `{}`", source.display()))?;
    let schemas = program_schemas(&text, source)?;
    if schemas.is_empty() {
        println!("plan: `{}` declares no tables", source.display());
        return Ok(0);
    }
    let databases = program_databases(&text, source)?;
    each_history(dir, &databases, &schemas, |dir, db, tables| {
        if tables.is_empty() {
            return Ok(0);
        }
        if databases.len() > 1 {
            println!("plan: database `{}`", db.name);
        }
        plan_database(source, dir, dry_run, scratch, tables)
    })
}

/// Serve has no Postgres scratch database. Never use a live connection
/// for the planner's replay, even in a mixed-engine program.
pub(crate) fn startup_refusal(text: &str, source: &Path) -> Result<Option<String>> {
    let schemas = program_schemas(text, source)?;
    let mut problems = Vec::new();
    let databases = program_databases(text, source)?;
    each_history(Path::new("migrations"), &databases, &schemas, |dir, db, tables| {
        if db.engine == TableEngine::Sqlite && !tables.is_empty() {
            if let Some(reason) = unplanned_sqlite(&scan_migration_files(dir)?, tables)? {
                problems.push(reason);
            }
        }
        Ok(0)
    })?;
    Ok((!problems.is_empty()).then(|| problems.join("\n")))
}

/// Plan one database's tables into `dir`, its migration history.
fn plan_database(source: &Path, dir: &Path, dry_run: bool, scratch: Option<&str>, schemas: &[TableSchema]) -> Result<u8> {
    let engine = schemas[0].engine;
    match engine {
        TableEngine::Sqlite => {
            if scratch.is_some() {
                bail!("`--scratch` names a Postgres scratch database, but `{}` keeps its tables on SQLite", source.display());
            }
            plan(source, dir, dry_run, schemas, &mut sqlite_history()?)
        }
        TableEngine::Postgres { .. } => {
            let Some(variable) = scratch else {
                bail!(
                    "`{}` keeps its tables on Postgres; pass `--scratch ENV_VAR`, the environment variable holding an empty scratch database's connection string, to plan against",
                    source.display()
                );
            };
            let url = std::env::var(variable)
                .with_context(|| format!("the scratch database comes from `{variable}`, which is not set"))?;
            let mut client = migrate_postgres::connect(&url, engine)?;
            let mut tx = client.transaction()?;
            let user_tables: i64 = tx
                .query_one(
                    "SELECT count(*) FROM information_schema.tables WHERE table_schema NOT IN ('pg_catalog', 'information_schema')",
                    &[],
                )?
                .get(0);
            if user_tables > 0 {
                bail!(
                    "the scratch database from `{variable}` is not empty ({user_tables} tables); the planner applies every migration to it, so name an empty database, never one that holds data"
                );
            }
            // The transaction is never committed: dropping it rolls back
            // everything the planner applied.
            plan(source, dir, dry_run, schemas, &mut History::Postgres(&mut tx))
        }
    }
}

/// Where the migrations are applied while planning.
/// A table's only key column, declared exactly `INTEGER`, is SQLite's
/// rowid and can never hold NULL, though `pragma_table_info` reports it
/// without `NOT NULL` when a hand-written migration leaves that out. A key
/// of several columns, or one declared `INT` or `BIGINT`, is not the rowid
/// and can hold NULL, so it is left as stored.
fn mark_sqlite_rowid_key_not_null(columns: &mut [StoredColumn]) {
    if let [key] = columns.iter_mut().filter(|column| column.primary_key).collect::<Vec<_>>().as_mut_slice() {
        if key.sql_type.eq_ignore_ascii_case("INTEGER") {
            key.not_null = true;
        }
    }
}

enum History<'a, 'c> {
    Sqlite(Connection),
    Postgres(&'a mut postgres::Transaction<'c>),
}

impl History<'_, '_> {
    fn run(&mut self, sql: &str) -> Result<()> {
        match self {
            History::Sqlite(connection) => connection.execute_batch(sql).map_err(Into::into),
            History::Postgres(tx) => migrate_postgres::run_migration_sql(tx, sql),
        }
    }

    /// A table's columns as the migrations left them; empty if no
    /// migration creates it.
    fn stored_columns(&mut self, table: &str) -> Result<Vec<StoredColumn>> {
        match self {
            History::Sqlite(connection) => {
                let mut statement = connection.prepare("SELECT name, type, \"notnull\", pk FROM pragma_table_info(?1)")?;
                let columns = statement.query_map([table], |row| {
                    Ok(StoredColumn {
                        name: row.get(0)?,
                        sql_type: row.get(1)?,
                        not_null: row.get::<_, i64>(2)? != 0,
                        primary_key: row.get::<_, i64>(3)? != 0,
                    })
                })?;
                let mut columns: Vec<StoredColumn> = columns.collect::<rusqlite::Result<_>>()?;
                mark_sqlite_rowid_key_not_null(&mut columns);
                Ok(columns)
            }
            History::Postgres(tx) => migrate_postgres::stored_columns(tx, table),
        }
    }

    /// Each `(column, model identity)` the history records for `table`
    /// (embedding models MI-1); empty when it records none.
    fn recorded_models(&mut self, table: &str) -> Result<Vec<(String, String)>> {
        match self {
            History::Sqlite(connection) => {
                let exists: i64 = connection.query_row(
                    "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
                    [EMBEDDING_RECORD_TABLE],
                    |row| row.get(0),
                )?;
                if exists == 0 {
                    return Ok(Vec::new());
                }
                let mut statement = connection.prepare(&format!(
                    "SELECT \"column_name\", \"model_identity\" FROM \"{EMBEDDING_RECORD_TABLE}\" WHERE \"table_name\" = ?1"
                ))?;
                let rows = statement.query_map([table], |row| Ok((row.get(0)?, row.get(1)?)))?;
                Ok(rows.collect::<rusqlite::Result<_>>()?)
            }
            History::Postgres(tx) => migrate_postgres::recorded_models(tx, table),
        }
    }

    /// The model each of `schema`'s embedding columns, under its name or
    /// the name it is renamed from, records in its PostgreSQL comment, as
    /// histories written before the record table did. SQLite has none.
    fn legacy_comments(&mut self, schema: &TableSchema) -> Result<HashMap<String, String>> {
        let History::Postgres(tx) = self else { return Ok(HashMap::new()) };
        let mut comments = HashMap::new();
        for (column, _) in &schema.embedding_models {
            let old = schema.renamed.iter().filter(|(field, _)| field == column).map(|(_, old)| old);
            for name in std::iter::once(column).chain(old) {
                if let Some(identity) = migrate_postgres::comment_identity(tx, &schema.name, name)? {
                    comments.insert(name.clone(), identity);
                }
            }
        }
        Ok(comments)
    }

    /// The statements bringing `schema`'s embedding records to its
    /// declarations, or why they cannot.
    fn plan_records(&mut self, schema: &TableSchema) -> Result<std::result::Result<Vec<String>, Vec<String>>> {
        let recorded = self.recorded_models(&schema.name)?;
        let comments = self.legacy_comments(schema)?;
        Ok(plan_embedding_records(schema, &recorded, &|column| comments.get(column).cloned()))
    }

    /// The names of a table's indexes as the migrations left them, not
    /// counting the one SQLite makes for a key.
    fn stored_indexes(&mut self, table: &str) -> Result<Vec<String>> {
        match self {
            History::Sqlite(connection) => {
                let mut statement = connection.prepare(
                    "SELECT name FROM sqlite_master WHERE type = 'index' AND tbl_name = ?1 AND sql IS NOT NULL ORDER BY name",
                )?;
                let names = statement.query_map([table], |row| row.get(0))?;
                Ok(names.collect::<rusqlite::Result<_>>()?)
            }
            History::Postgres(tx) => migrate_postgres::stored_indexes(tx, table),
        }
    }
}

fn sqlite_history() -> Result<History<'static, 'static>> {
    let connection = Connection::open_in_memory().context("open an in-memory database")?;
    corvid_runtime::tables::register_sqlite_collations(&connection).context("prepare the in-memory database")?;
    Ok(History::Sqlite(connection))
}

/// The explanations are for every caller. Only plan may write the SQL.
#[derive(Default)]
struct Differences<'a> {
    created: Vec<&'a TableSchema>,
    changed: Vec<(&'a TableSchema, corvid_runtime::tables::TableChange)>,
    refusals: Vec<String>,
    recorded_tables: Vec<&'a TableSchema>,
    indexed: Vec<&'a TableSchema>,
    index_changes: Vec<String>,
    sql: String,
    index_sql: String,
}

/// Replay only on a fresh scratch history. Rebuilding a table can drop
/// indexes, so check indexes after rehearsing the table changes.
fn compare<'a>(migrations: &[MigrationFile], schemas: &'a [TableSchema], history: &mut History<'_, '_>) -> Result<Differences<'a>> {
    for migration in migrations {
        let sql = std::fs::read_to_string(&migration.path)
            .with_context(|| format!("cannot read migration `{}`", migration.path.display()))?;
        history
            .run(&sql)
            .with_context(|| format!("migration `{}` does not apply in order to an empty database", migration.name))?;
    }

    let mut differences = Differences::default();
    let Differences { created, changed, refusals, recorded_tables, indexed, index_changes, sql, index_sql } = &mut differences;
    for schema in schemas {
        let stored = history.stored_columns(&schema.name)?;
        if stored.is_empty() {
            created.push(schema);
            continue;
        }
        match plan_table_change(schema, &stored) {
            Ok(None) => {}
            Ok(Some(change)) => changed.push((schema, change)),
            Err(reasons) => refusals.extend(reasons),
        }
    }
    // Each embedding column's model, read from the history as it stands:
    // a column made for another model than it now declares is refused
    // before any migration is written (embedding models MI-1).
    let mut records = String::new();
    for schema in schemas {
        match history.plan_records(schema)? {
            Ok(statements) if statements.is_empty() => {}
            Ok(statements) => {
                for statement in statements {
                    records.push_str(&statement);
                    records.push('\n');
                }
                recorded_tables.push(schema);
            }
            Err(reasons) => refusals.extend(reasons),
        }
    }
    for table in created.iter() {
        sql.push_str(&format!("-- Create `{}`.\n", table.name));
        sql.push_str(&create_table_sql_on(table, table.engine));
        sql.push('\n');
    }
    for (table, change) in changed.iter() {
        for line in &change.summary {
            sql.push_str(&format!("-- `{}`: {line}.\n", table.name));
        }
        for statement in &change.statements {
            sql.push_str(statement);
            sql.push('\n');
        }
        sql.push('\n');
    }
    if !records.is_empty() {
        sql.push_str("-- Record the model each embedding column is made for.\n");
        sql.push_str(&create_record_table_sql());
        sql.push('\n');
        sql.push_str(&records);
        sql.push('\n');
    }
    // Indexes are planned against the tables as these changes leave them:
    // a rebuilt SQLite table has lost its indexes, a renamed column keeps
    // its index under the old name.
    // With a refusal there is no safe migration to rehearse. Still
    // report indexes missing from the existing history.
    if refusals.is_empty() {
        history.run(sql).context("the planned migration does not run on the migrated schema")?;
    }
    for schema in schemas {
        let stored = history.stored_indexes(&schema.name)?;
        let statements = plan_index_changes(schema, &stored);
        if statements.is_empty() {
            continue;
        }
        for (comment, statement) in statements {
            index_changes.push(comment.clone());
            index_sql.push_str(&format!("-- {comment}.\n{statement}\n"));
        }
        index_sql.push('\n');
        indexed.push(schema);
    }
    Ok(differences)
}

/// A program check never writes a migration or replays SQL on the live database.
pub(crate) fn unplanned_sqlite(migrations: &[MigrationFile], schemas: &[TableSchema]) -> Result<Option<String>> {
    let Some(first) = schemas.first() else { return Ok(None) };
    let diff = compare(migrations, schemas, &mut sqlite_history()?)?;
    let fix = if diff.refusals.is_empty() {
        "run `corvid migrate plan`, review the migration it writes, then `corvid migrate up`"
    } else {
        "change the declarations as directed, then run `corvid migrate plan`"
    };
    let mut reasons = diff.refusals;
    for table in diff.created {
        reasons.push(format!("create table `{}`", table.name));
    }
    for (table, change) in diff.changed {
        for line in change.summary {
            reasons.push(format!("table `{}`: {line}", table.name));
        }
    }
    for table in diff.recorded_tables {
        reasons.push(format!("record the embedding models for table `{}`", table.name));
    }
    reasons.extend(diff.index_changes);
    Ok((!reasons.is_empty()).then(|| format!(
        "the program declares changes no migration holds yet: database `{}`: {}; {fix}",
        first.database, reasons.join("; ")
    )))
}

fn plan(source: &Path, dir: &Path, dry_run: bool, schemas: &[TableSchema], history: &mut History<'_, '_>) -> Result<u8> {
    let migrations = scan_migration_files(dir)?;
    let Differences { created, changed, refusals, recorded_tables, indexed, sql, index_sql, .. } = compare(&migrations, schemas, history)?;
    if !refusals.is_empty() {
        for refusal in &refusals {
            eprintln!("refused: {refusal}");
        }
        eprintln!("plan: no migration written; change the declarations as each refusal says, then plan again");
        return Ok(1);
    }
    if sql.is_empty() && index_sql.is_empty() {
        println!("plan: the migrations already match every declared table");
        return Ok(0);
    }
    history.run(&index_sql).context("the planned indexes do not build on the migrated schema")?;
    let sql = format!(
        "-- Planned by `corvid migrate plan` from {}. Review before `corvid migrate up`.\n\n{sql}{index_sql}",
        shown_source(source)
    );

    // The plan must bring the history to the declarations exactly;
    // check that before handing it to a person.
    for schema in schemas {
        let stored = history.stored_columns(&schema.name)?;
        if !matches!(plan_table_change(schema, &stored), Ok(None)) {
            bail!("the planned migration leaves table `{}` different from its declaration; this is a planner bug", schema.name);
        }
        if !plan_index_changes(schema, &history.stored_indexes(&schema.name)?).is_empty() {
            bail!("the planned migration leaves the indexes of table `{}` different from its queries; this is a planner bug", schema.name);
        }
        if !matches!(history.plan_records(schema)?, Ok(statements) if statements.is_empty()) {
            bail!("the planned migration leaves the embedding models of table `{}` unrecorded; this is a planner bug", schema.name);
        }
    }

    let only_created = |tables: &[&TableSchema]| tables.iter().all(|t| created.iter().any(|c| c.name == t.name));
    let verb = if changed.is_empty() && only_created(&indexed) && only_created(&recorded_tables) { "create" } else { "change" };
    let mut names: Vec<&str> = created.iter().copied().chain(changed.iter().map(|(t, _)| *t)).map(|t| t.name.as_str()).collect();
    for table in indexed.iter().chain(&recorded_tables) {
        if !names.contains(&table.name.as_str()) {
            names.push(&table.name);
        }
    }
    let file_name = format!("{}_{verb}_{}.sql", next_version(&migrations), names.join("_").to_lowercase());
    if dry_run {
        println!("plan: would write {}\n\n{sql}", dir.join(&file_name).display());
        return Ok(0);
    }
    std::fs::create_dir_all(dir).with_context(|| format!("cannot create `{}`", dir.display()))?;
    let path = dir.join(&file_name);
    if path.exists() {
        bail!("`{}` already exists", path.display());
    }
    std::fs::write(&path, sql).with_context(|| format!("cannot write `{}`", path.display()))?;
    println!("plan: wrote {} for {}", path.display(), names.join(", "));
    Ok(0)
}

/// The next numeric version, padded like the existing ones.
fn next_version(migrations: &[crate::migrate_cmd::MigrationFile]) -> String {
    let numbers: Vec<(u64, usize)> = migrations
        .iter()
        .filter_map(|m| {
            let version = migration_version(&m.name);
            version.parse::<u64>().ok().map(|n| (n, version.len()))
        })
        .collect();
    let next = numbers.iter().map(|(n, _)| n + 1).max().unwrap_or(1);
    let width = numbers.iter().map(|(_, w)| *w).max().unwrap_or(3);
    format!("{next:0width$}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use corvid_runtime::tables::{create_table_sql, TableSchema};

    fn stored_after(sql: &str) -> Vec<StoredColumn> {
        let mut history = History::Sqlite(Connection::open_in_memory().unwrap());
        history.run(sql).unwrap();
        history.stored_columns("t").unwrap()
    }

    fn not_null(columns: &[StoredColumn], name: &str) -> bool {
        columns.iter().find(|column| column.name == name).unwrap().not_null
    }

    #[test]
    fn a_sqlite_integer_key_is_read_as_never_null() {
        let columns = stored_after("CREATE TABLE t (id INTEGER PRIMARY KEY, name TEXT);");
        assert!(not_null(&columns, "id"));
        assert!(!not_null(&columns, "name"));
        assert!(not_null(&stored_after("CREATE TABLE t (id integer primary key);"), "id"));
    }

    #[test]
    fn a_sqlite_key_that_is_not_the_rowid_keeps_its_stored_nullability() {
        assert!(!not_null(&stored_after("CREATE TABLE t (id INT PRIMARY KEY);"), "id"));
        assert!(!not_null(&stored_after("CREATE TABLE t (id BIGINT PRIMARY KEY);"), "id"));
        let two = stored_after("CREATE TABLE t (id INTEGER, part INTEGER, PRIMARY KEY (id, part));");
        assert!(!not_null(&two, "id") && !not_null(&two, "part"));
    }

    fn schema() -> TableSchema {
        use corvid_types::Type;
        TableSchema {
            name: "Shelf".into(),
            keys: vec!["shelf".into()],
            columns: vec![
                ("shelf".into(), Type::Int),
                ("title".into(), Type::String),
                ("note".into(), Type::Option(Box::new(Type::String))),
                ("tags".into(), Type::List(Box::new(Type::String))),
                ("revision".into(), Type::Int),
            ],
            renamed: Vec::new(),
            retired: Vec::new(),
            engine: corvid_runtime::tables::TableEngine::Sqlite,
            database: "library".into(),
            unique: Vec::new(),
            indexes: Vec::new(),
            embedding_models: Vec::new(),
            numbered: false,
        }
    }

    #[test]
    fn the_create_statement_follows_the_column_mapping() {
        let sql = create_table_sql(&schema());
        assert_eq!(
            sql,
            "CREATE TABLE \"Shelf\" (\n    \"shelf\" INTEGER PRIMARY KEY NOT NULL,\n    \"title\" TEXT NOT NULL,\n    \"note\" TEXT,\n    \"tags\" JSON TEXT NOT NULL,\n    \"revision\" INTEGER NOT NULL\n);\n"
        );
        let mut history = History::Sqlite(Connection::open_in_memory().unwrap());
        history.run(&sql).expect("the statement runs");
        let stored = history.stored_columns("Shelf").unwrap();
        assert_eq!(stored.len(), 5);
        assert_eq!(plan_table_change(&schema(), &stored).unwrap(), None, "a created table matches its declaration");
    }
}
