//! Which database a `corvid migrate` command runs against (B09 P4b).
//!
//! `--database <path>` names a SQLite file directly. `--program <source>`
//! reads the database from the program's own `database` block, so the
//! engine, the connection string (from the environment the block names)
//! and the TLS policy are the ones the program declares, never retyped on
//! the command line.

use crate::{migrate_cmd, migrate_postgres};
use anyhow::{bail, Context, Result};
use corvid_runtime::tables::{resolve_location, TableEngine, TableSchema};
use std::path::{Path, PathBuf};

/// The `status` / `up` / `down` action and its paths.
pub(crate) struct MigrateRequest<'a> {
    pub action: &'a str,
    pub dir: &'a Path,
    pub down_dir: Option<&'a Path>,
    pub state: &'a Path,
    pub dry_run: bool,
    /// Print the fields after the sentence (`--details`).
    pub details: bool,
    /// The program `--program` names, which a refusal that says to plan
    /// says it for.
    pub program: Option<&'a Path>,
}

impl MigrateRequest<'_> {
    /// `reason` with its `corvid migrate` commands written for the program
    /// this command was given.
    pub(crate) fn for_its_program(&self, reason: &str) -> String {
        match self.program {
            Some(program) => corvid_driver::tables_at_start::with_commands_for(reason, program),
            None => reason.to_string(),
        }
    }
}

/// The SQLite file a program with no `database` block keeps its stores
/// in, which `corvid migrate` runs against when nothing names another.
const DEFAULT_DATABASE: &str = "target/corvid.sqlite";

pub(crate) fn run(request: MigrateRequest<'_>, database: Option<&Path>, program: Option<&Path>) -> Result<u8> {
    let request = MigrateRequest { program, ..request };
    // Neither named: inside a project whose program declares a database,
    // that is the one meant. `corvid migrate up` used to run against the
    // default file there, find no migrations and report success, while
    // the program's own database stayed empty.
    let project = match (program, database) {
        (None, None) => project_program_with_a_database(),
        _ => None,
    };
    let Some(program) = program.or(project.as_deref()) else {
        return run_sqlite(&request, database.unwrap_or(Path::new(DEFAULT_DATABASE)), &[]);
    };
    let source = std::fs::read_to_string(program).with_context(|| format!("cannot read `{}`", program.display()))?;
    let databases = program_databases(&source, program)?;
    if databases.is_empty() {
        bail!("`{}` declares no `database` block", program.display());
    }
    let schemas = if request.down_dir.is_none() && databases.iter().any(|db| !db.tables.is_empty()) {
        crate::migrate_plan_cmd::program_schemas(&source, program)?
    } else {
        Vec::new()
    };
    each_history(request.dir, &databases, &schemas, |dir, db, tables| {
        if databases.len() == 1 {
            return run_declared(&request, db, tables);
        }
        println!("database `{}`", db.name);
        let down_dir = request.down_dir.map(|d| d.join(&db.name));
        let state = per_database_state(request.state, &db.name);
        let one = MigrateRequest { dir, down_dir: down_dir.as_deref(), state: &state, ..request };
        run_declared(&one, db, tables)
    })
}

pub(crate) fn program_databases(source: &str, program: &Path) -> Result<Vec<corvid_driver::DeclaredDatabase>> {
    corvid_driver::declared_databases(source, program)
        .map_err(|diagnostics| anyhow::anyhow!("{}", corvid_driver::render_all_pretty(&diagnostics, program, source)))
}

/// Count every declared database, including those with no tables yet.
/// Plan, serve and the migration runner must agree on each directory.
pub(crate) fn each_history(
    root: &Path,
    databases: &[corvid_driver::DeclaredDatabase],
    schemas: &[TableSchema],
    mut visit: impl FnMut(&Path, &corvid_driver::DeclaredDatabase, &[TableSchema]) -> Result<u8>,
) -> Result<u8> {
    let names: Vec<&str> = databases.iter().map(|db| db.name.as_str()).collect();
    let folders = corvid_runtime::tables::migration_folders(root, &names)?;
    if let [one] = databases {
        return visit(&folders[0].1, one, schemas);
    }
    let mut status = 0;
    for (db, (_, folder)) in databases.iter().zip(&folders) {
        let tables: Vec<_> = schemas.iter().filter(|t| t.database == db.name).cloned().collect();
        status = status.max(visit(folder, db, &tables)?);
    }
    Ok(status)
}

/// The project's program, when the command is run inside a project and
/// that program declares a `database` (or does not compile, so that the
/// reason is shown instead of another database being used).
fn project_program_with_a_database() -> Option<PathBuf> {
    let program = crate::project_source::resolve_project_source(None).ok()?;
    let source = std::fs::read_to_string(&program).ok()?;
    match corvid_driver::declared_databases(&source, &program) {
        Ok(databases) if databases.is_empty() => None,
        _ => Some(program),
    }
}

/// `target/state.json` becomes `target/state.<database>.json`.
fn per_database_state(state: &Path, database: &str) -> PathBuf {
    let stem = state.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "state".into());
    let extension = state.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    state.with_file_name(format!("{stem}.{database}{extension}"))
}

/// Run the request against one database the program declares.
fn run_declared(request: &MigrateRequest<'_>, declared: &corvid_driver::DeclaredDatabase, schemas: &[TableSchema]) -> Result<u8> {
    let location = resolve_location(&declared.location).map_err(|e| anyhow::anyhow!("{e}"))?;
    match declared.engine {
        TableEngine::Sqlite => run_sqlite(request, &PathBuf::from(location), schemas),
        TableEngine::Postgres { .. } => {
            let label = match &declared.location {
                corvid_ast::DatabaseLocation::Env(name) => format!("postgres database `{}` from `{name}`", declared.name),
                corvid_ast::DatabaseLocation::Path(_) => format!("postgres database `{}`", declared.name),
            };
            let mut client = migrate_postgres::connect(&location, declared.engine)?;
            match request.down_dir {
                Some(down_dir) => migrate_postgres::cmd_migrate_down(
                    request.dir,
                    down_dir,
                    request.state,
                    &label,
                    &mut client,
                    request.dry_run,
                    request.details,
                ),
                None => migrate_postgres::cmd_migrate(request, &label, &mut client, schemas),
            }
        }
    }
}

fn run_sqlite(request: &MigrateRequest<'_>, database: &Path, schemas: &[TableSchema]) -> Result<u8> {
    match request.down_dir {
        Some(down_dir) => migrate_cmd::cmd_migrate_down(request.dir, down_dir, request.state, database, request.dry_run, request.details),
        None => migrate_cmd::cmd_migrate(request, database, schemas),
    }
}
