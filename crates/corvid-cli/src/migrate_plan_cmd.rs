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
//! so the scratch database ends as it began. A person with one database
//! plans in it instead, inside a schema of its own
//! ([`crate::migrate_plan_schema`]).

use crate::migrate_cmd::{migration_version, scan_migration_files};
use crate::migrate_postgres;
use crate::migrate_target::{each_history, program_databases};
use anyhow::{bail, Context, Result};
use corvid_runtime::tables::{
    compare, plan_index_changes, plan_table_change, Differences, MigrationHistory, SqliteHistory, StoredColumn, TableEngine,
    TableSchema,
};
use std::collections::HashMap;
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

/// What a Postgres program's plan runs against.
pub(crate) enum PlanAgainst {
    /// `--scratch ENV_VAR`: an empty database.
    Scratch(String),
    /// `--in-its-own-schema` or `--in-schema NAME`: the program's own
    /// database, inside a schema the plan alone uses.
    Schema(crate::migrate_plan_schema::PlanningSchema),
    /// Neither: right for SQLite, refused for Postgres.
    Nothing,
}

pub(crate) fn cmd_migrate_plan(source: &Path, dir: &Path, dry_run: bool, against: PlanAgainst) -> Result<u8> {
    let text = std::fs::read_to_string(source).with_context(|| format!("cannot read `{}`", source.display()))?;
    let schemas = program_schemas(&text, source)?;
    if schemas.is_empty() {
        println!("plan: `{}` declares no tables", source.display());
        return Ok(0);
    }
    let databases = program_databases(&text, source)?;
    if matches!(against, PlanAgainst::Schema(_)) && databases.len() > 1 {
        bail!(
            "`{}` keeps its tables in {} databases; planning in a schema of its own takes a program with one, so plan each database with `--scratch` for now",
            source.display(),
            databases.len()
        );
    }
    each_history(dir, &databases, &schemas, |dir, db, tables| {
        if tables.is_empty() {
            return Ok(0);
        }
        if databases.len() > 1 {
            println!("plan: database `{}`", db.name);
        }
        plan_database(source, dir, dry_run, &against, db, tables)
    })
}

/// Plan one database's tables into `dir`, its migration history.
fn plan_database(
    source: &Path,
    dir: &Path,
    dry_run: bool,
    against: &PlanAgainst,
    db: &corvid_driver::DeclaredDatabase,
    schemas: &[TableSchema],
) -> Result<u8> {
    let engine = schemas[0].engine;
    match (engine, against) {
        (TableEngine::Sqlite, PlanAgainst::Nothing) => plan(source, dir, dry_run, schemas, &mut SqliteHistory::new()?),
        (TableEngine::Sqlite, PlanAgainst::Scratch(_)) => {
            bail!("`--scratch` names a Postgres scratch database, but `{}` keeps its tables on SQLite", source.display())
        }
        (TableEngine::Sqlite, PlanAgainst::Schema(_)) => bail!(
            "planning in a schema of its own is for a Postgres database, but `{}` keeps its tables on SQLite, which plans in memory with neither flag",
            source.display()
        ),
        (TableEngine::Postgres { .. }, PlanAgainst::Nothing) => bail!(
            "`{}` keeps its tables on Postgres; pass `--in-its-own-schema` to plan in the program's own database inside a schema the plan removes, or `--scratch ENV_VAR`, the environment variable holding an empty scratch database's connection string",
            source.display()
        ),
        (TableEngine::Postgres { .. }, PlanAgainst::Schema(place)) => {
            let url = corvid_runtime::tables::resolve_location(&db.location).map_err(|e| anyhow::anyhow!("{e}"))?;
            crate::migrate_plan_schema::plan_in_a_schema(source, dir, dry_run, schemas, &url, place.clone())
        }
        (TableEngine::Postgres { .. }, PlanAgainst::Scratch(variable)) => {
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
                    "the scratch database from `{variable}` is not empty ({user_tables} tables); the planner applies every migration to it, so name an empty database, never one that holds data, or plan in the program's own database with `--in-its-own-schema`"
                );
            }
            // The transaction is never committed: dropping it rolls back
            // everything the planner applied.
            plan(source, dir, dry_run, schemas, &mut PostgresHistory(&mut tx))
        }
    }
}

/// A Postgres history: a scratch database inside a transaction the
/// planner never commits, or, for `corvid migrate up` and `status`, the
/// live database inside one that only reads. SQLite's is the runtime's
/// ([`corvid_runtime::tables::SqliteHistory`]).
pub(crate) struct PostgresHistory<'a, 'c>(pub(crate) &'a mut postgres::Transaction<'c>);

impl MigrationHistory for PostgresHistory<'_, '_> {
    fn run(&mut self, sql: &str) -> Result<()> {
        migrate_postgres::run_migration_sql(self.0, sql)
    }

    fn stored_columns(&mut self, table: &str) -> Result<Vec<StoredColumn>> {
        migrate_postgres::stored_columns(self.0, table)
    }

    fn recorded_models(&mut self, table: &str) -> Result<Vec<(String, String)>> {
        migrate_postgres::recorded_models(self.0, table)
    }

    /// The model each of `schema`'s embedding columns, under its name or
    /// the name it is renamed from, records in its PostgreSQL comment, as
    /// histories written before the record table did.
    fn legacy_comments(&mut self, schema: &TableSchema) -> Result<HashMap<String, String>> {
        let mut comments = HashMap::new();
        for name in corvid_runtime::tables::postgres_catalog::legacy_comment_columns(schema) {
            if let Some(identity) = migrate_postgres::comment_identity(self.0, &schema.name, name)? {
                comments.insert(name.to_string(), identity);
            }
        }
        Ok(comments)
    }

    fn stored_indexes(&mut self, table: &str) -> Result<Vec<corvid_runtime::tables::StoredIndex>> {
        migrate_postgres::stored_indexes(self.0, table)
    }
}

pub(crate) fn plan(source: &Path, dir: &Path, dry_run: bool, schemas: &[TableSchema], history: &mut dyn MigrationHistory) -> Result<u8> {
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
        let mut history = SqliteHistory::new().unwrap();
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
        use corvid_runtime::tables::TableColumn;
        use corvid_types::Type;
        TableSchema {
            name: "Shelf".into(),
            keys: vec!["shelf".into()],
            columns: vec![
                TableColumn::of("shelf", &Type::Int),
                TableColumn::of("title", &Type::String),
                TableColumn::of("note", &Type::Option(Box::new(Type::String))),
                TableColumn::of("tags", &Type::List(Box::new(Type::String))),
                TableColumn::of("revision", &Type::Int),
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
        let mut history = SqliteHistory::new().unwrap();
        history.run(&sql).expect("the statement runs");
        let stored = history.stored_columns("Shelf").unwrap();
        assert_eq!(stored.len(), 5);
        assert_eq!(plan_table_change(&schema(), &stored).unwrap(), None, "a created table matches its declaration");
    }
}
