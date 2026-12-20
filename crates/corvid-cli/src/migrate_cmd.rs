//! `corvid migrate` CLI dispatch — slice 27 / 38 migrations
//! surface, decomposed in Phase 20j-A1.
//!
//! Two entry points:
//!
//! - [`cmd_migrate`] handles the `up` / `inspect` subcommands —
//!   scans the migrations directory, classifies pending vs
//!   applied vs drift, and (for `up`) applies pending SQL
//!   transactions atomically while updating the recorded state.
//! - [`cmd_migrate_down`] handles the `down` subcommand —
//!   identifies the latest applied migration, locates its
//!   `<name>.down.sql` rollback file, and executes the
//!   rollback as a single transaction.
//!
//! All migration discovery / state I/O / SQL apply / SQL rollback
//! helpers are private to this module; main.rs's dispatch arm
//! only needs the two `cmd_migrate*` entry points.

use crate::migrate_sqlite::{
    apply_pending_sql_migrations, commit_history, execute_rollback_sql, export_history, open_database, read_history,
};
use anyhow::{Context, Result};
use rusqlite::TransactionBehavior;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

pub(crate) fn cmd_migrate(
    request: &crate::migrate_target::MigrateRequest<'_>,
    database: &Path,
    schemas: &[corvid_runtime::tables::TableSchema],
) -> Result<u8> {
    let crate::migrate_target::MigrateRequest { action, dir, state, dry_run, details, .. } = *request;
    let migrations = scan_migration_files(dir)?;
    let writing = action == "up" && !dry_run;
    let mut connection = open_database(database, writing)?;
    let tx = connection
        .as_mut()
        .map(|conn| {
            conn.transaction_with_behavior(if writing {
                TransactionBehavior::Immediate
            } else {
                TransactionBehavior::Deferred
            })
        })
        .transpose()?;
    let (mut migration_state, _pending_export) = read_history(tx.as_deref(), state)?;

    // Apply first, so the report below is the state the command left.
    let label = database.display().to_string();
    let outcome = Outcome::before(action, dry_run, dir, &label, &migrations, &migration_state);
    if outcome.applies() {
        let tx = tx.expect("writing opens the database");
        apply_pending_sql_migrations(&tx, &migrations, &mut migration_state)?;
        commit_history(tx, &migration_state, "up")?;
        export_history(connection.as_mut().unwrap(), state)?;
    }
    // A changed file already has its own refusal. Do not replay it.
    if !outcome.drifted {
        if let Some(reason) = crate::migrate_plan_cmd::unplanned_sqlite(&migrations, schemas)? {
            if outcome.applies() && !outcome.pending.is_empty() {
                println!("{}", outcome.sentence());
            }
            eprintln!("{reason}");
            if details {
                outcome.report_details(state, &migrations, &migration_state);
            }
            return Ok(1);
        }
    }
    Ok(outcome.report(details, state, &migrations, &migration_state))
}

/// What a `corvid migrate status` or `up` found before it changed
/// anything, and so what it did: the sentence a person reads first, and
/// the fields tools read after it.
pub(crate) struct Outcome<'a> {
    action: &'a str,
    dry_run: bool,
    dir: &'a Path,
    database: &'a str,
    /// The migrations not applied when the command started, in order.
    pending: Vec<String>,
    found: usize,
    drifted: bool,
}

impl<'a> Outcome<'a> {
    pub(crate) fn before(
        action: &'a str,
        dry_run: bool,
        dir: &'a Path,
        database: &'a str,
        migrations: &[MigrationFile],
        state: &MigrationState,
    ) -> Self {
        let pending = migrations
            .iter()
            .filter(|migration| !state.migrations.iter().any(|applied| applied.name == migration.name && applied.sha256 == migration.sha256))
            .map(|migration| migration.name.clone())
            .collect();
        let drifted = !detect_migration_drift(migrations, state).is_empty();
        Self { action, dry_run, dir, database, pending, found: migrations.len(), drifted }
    }

    /// Only start a rollback when there is a reviewed file to apply. The
    /// sentence is always printed. `details` and the fields after it are
    /// printed only when `show` (`--details`), as `status` and `up` do,
    /// except that disagreements between the files and the history are
    /// always listed, since the sentence only says that they disagree:
    /// `details` itself prints those alone when `show` is false.
    pub(crate) fn rollback<'h>(
        &self,
        down_dir: &Path,
        history: &'h MigrationState,
        details: impl Fn(),
        show: bool,
    ) -> Result<std::ops::ControlFlow<u8, Rollback<'h>>> {
        use std::ops::ControlFlow::{Break, Continue};
        let database = self.database;
        if self.drifted {
            println!("{}", self.sentence());
            details();
            return Ok(Break(1));
        }
        let Some((latest, earlier)) = history.migrations.split_last() else {
            println!("nothing to roll back on {database}");
            if show {
                details();
                println!("rollback: none");
                println!("state_updated: false");
                println!("mutation_intent: none");
            }
            return Ok(Break(0));
        };
        let name = &latest.name;
        let path = rollback_migration_path(down_dir, name);
        let rollback = Rollback { path, name, earlier, show };
        if !rollback.path.exists() {
            println!("cannot roll back {name} on {database}. Add the reviewed rollback SQL at `{}`", rollback.path.display());
            rollback.fields(details);
            rollback.field("state_updated: false");
            anyhow::bail!("missing rollback SQL `{}` for `{name}`", rollback.path.display());
        }
        if self.dry_run {
            println!("would roll back {name} on {database}. A dry run changes nothing");
            rollback.fields(details);
            rollback.field("state_updated: false");
            rollback.field("mutation_intent: rollback_latest");
            return Ok(Break(0));
        }
        Ok(Continue(rollback))
    }

    /// Whether this command applies the pending migrations.
    pub(crate) fn applies(&self) -> bool {
        self.action == "up" && !self.dry_run && !self.drifted
    }

    /// What happened, in one sentence.
    pub(crate) fn sentence(&self) -> String {
        let count = |n: usize| if n == 1 { "1 migration".to_string() } else { format!("{n} migrations") };
        let (database, dir) = (self.database, self.dir.display());
        let names = self.pending.join(", ");
        if self.drifted {
            return format!("stopped: the migration files in `{dir}` and the history of {database} disagree; nothing was changed");
        }
        if self.found == 0 {
            return format!("nothing to apply: `{dir}` holds no migrations; `corvid migrate plan` writes one from the program's tables");
        }
        match (self.action, self.dry_run, self.pending.len()) {
            (_, _, 0) => format!("{database} is up to date: {} applied, none pending", count(self.found)),
            ("up", false, pending) => format!("applied {} to {database}: {names}", count(pending)),
            ("up", true, pending) => format!("would apply {} to {database}: {names}; a dry run changes nothing", count(pending)),
            (_, _, pending) => format!("{} still to apply to {database}: {names}; run `corvid migrate up`", count(pending)),
        }
    }

    /// Print the sentence. When the files and the history disagree, each
    /// disagreement follows, since the sentence only says that they do.
    /// With `details`, the fields from `state` follow instead: the history
    /// as the command left it, for a script or a closer look. The exit
    /// code: `1` when drift stopped it.
    pub(crate) fn report(&self, details: bool, state_path: &Path, migrations: &[MigrationFile], state: &MigrationState) -> u8 {
        println!("{}", self.sentence());
        if !details {
            let drift = detect_migration_drift(migrations, state);
            for item in &drift {
                println!("drift: {} {}", item.kind, item.message);
            }
            return u8::from(!drift.is_empty());
        }
        self.report_details(state_path, migrations, state)
    }

    fn report_details(&self, state_path: &Path, migrations: &[MigrationFile], state: &MigrationState) -> u8 {
        if report_migrations(self.action, self.dir, state_path, self.database, self.dry_run, migrations, state).is_none() {
            return 1;
        }
        println!("state_updated: {}", self.action == "up" && !self.dry_run);
        print_mutation_intent(self.action, self.dry_run, self.pending.len());
        0
    }
}

/// Print the status every `migrate status` and `migrate up` reports, for
/// any engine. `None` when drift stops the command (already reported).
pub(crate) fn report_migrations(
    action: &str,
    dir: &Path,
    state: &Path,
    database: &str,
    dry_run: bool,
    migrations: &[MigrationFile],
    migration_state: &MigrationState,
) -> Option<usize> {
    let drift = detect_migration_drift(migrations, migration_state);
    println!("corvid migrate {action}");
    println!("migrations: {}", dir.display());
    println!("state: {}", state.display());
    println!("database: {database}");
    println!("dry_run: {dry_run}");
    let applied_count = migrations
        .iter()
        .filter(|migration| {
            migration_state
                .migrations
                .iter()
                .any(|applied| applied.name == migration.name && applied.sha256 == migration.sha256)
        })
        .count();
    let pending_count = migrations.len().saturating_sub(applied_count);
    println!("applied_count: {applied_count}");
    println!("pending_count: {pending_count}");
    println!("drift_count: {}", drift.len());
    if migrations.is_empty() {
        println!("migrations_found: 0");
    } else {
        println!("migrations_found: {}", migrations.len());
        for migration in migrations {
            let applied = migration_state.migrations.iter().any(|applied| {
                applied.name == migration.name && applied.sha256 == migration.sha256
            });
            println!(
                "migration: {} sha256:{} status:{}",
                migration.name,
                migration.sha256,
                if applied { "applied" } else { "pending" }
            );
        }
    }
    for item in &drift {
        println!("drift: {} {}", item.kind, item.message);
    }
    if !drift.is_empty() {
        println!("drift_found: {}", drift.len());
        println!("state_updated: false");
        return None;
    }
    Some(pending_count)
}

fn print_mutation_intent(action: &str, dry_run: bool, pending_count: usize) {
    println!(
        "mutation_intent: {}",
        if action == "up" && !dry_run && pending_count > 0 {
            "apply_pending"
        } else if action == "down" && !dry_run {
            "rollback_latest"
        } else {
            "none"
        }
    );
}

pub(crate) struct Rollback<'a> {
    pub(crate) path: PathBuf,
    pub(crate) name: &'a str,
    earlier: &'a [AppliedMigration],
    /// Whether the fields follow the sentence (`--details`).
    show: bool,
}

impl Rollback<'_> {
    pub(crate) fn remaining(&self) -> MigrationState {
        MigrationState { migrations: self.earlier.to_vec() }
    }

    fn fields(&self, details: impl FnOnce()) {
        if self.show {
            details();
            println!("rollback: {}", self.name);
            println!("rollback_sql: {}", self.path.display());
        }
    }

    fn field(&self, line: &str) {
        if self.show {
            println!("{line}");
        }
    }

    pub(crate) fn finish(&self, database: &str, details: impl FnOnce(), result: Result<()>) -> Result<u8> {
        if let Err(error) = result {
            println!("could not finish the rollback of {} on {database}. Run `corvid migrate status` before retrying", self.name);
            self.fields(details);
            return Err(error);
        }
        println!("rolled back {} on {database}", self.name);
        self.fields(details);
        self.field("state_updated: true");
        self.field("mutation_intent: rollback_latest");
        Ok(0)
    }
}

pub(crate) fn cmd_migrate_down(
    dir: &Path,
    down_dir: &Path,
    state: &Path,
    database: &Path,
    dry_run: bool,
    show: bool,
) -> Result<u8> {
    let migrations = scan_migration_files(dir)?;
    let writing = !dry_run;
    let mut connection = open_database(database, writing)?;
    let tx = connection
        .as_mut()
        .map(|conn| {
            conn.transaction_with_behavior(if writing {
                TransactionBehavior::Immediate
            } else {
                TransactionBehavior::Deferred
            })
        })
        .transpose()?;
    let (migration_state, pending_export) = read_history(tx.as_deref(), state)?;
    let label = database.display().to_string();
    let outcome = Outcome::before("down", dry_run, dir, &label, &migrations, &migration_state);
    let details = || {
        if !show {
            // Without `--details`, only what the sentence cannot say.
            for item in detect_migration_drift(&migrations, &migration_state) {
                println!("drift: {} {}", item.kind, item.message);
            }
            return;
        }
        println!("corvid migrate down");
        println!("migrations: {}", dir.display());
        println!("down_migrations: {}", down_dir.display());
        println!("state: {}", state.display());
        println!("database: {label}");
        println!("dry_run: {dry_run}");
        println!("applied_count: {}", migration_state.migrations.len());
        let drift = detect_migration_drift(&migrations, &migration_state);
        println!("drift_count: {}", drift.len());
        for item in &drift {
            println!("drift: {} {}", item.kind, item.message);
        }
        if !drift.is_empty() {
            println!("drift_found: {}", drift.len());
            println!("state_updated: false");
        }
    };
    if !outcome.drifted && writing && pending_export.as_deref() == Some("down") {
        drop(tx);
        export_history(connection.as_mut().unwrap(), state)?;
        println!("saved the history of the previous rollback on {label}");
        if show {
            details();
            println!("state_updated: true");
            println!("mutation_intent: recovered_rollback");
        }
        return Ok(0);
    }
    let rollback = match outcome.rollback(down_dir, &migration_state, details, show)? {
        std::ops::ControlFlow::Break(code) => return Ok(code),
        std::ops::ControlFlow::Continue(rollback) => rollback,
    };
    let tx = tx.expect("writing opens the database");
    let committed = execute_rollback_sql(&tx, &rollback.path, rollback.name)
        .and_then(|_| commit_history(tx, &rollback.remaining(), "down"));
    let result = committed.and_then(|_| export_history(connection.as_mut().unwrap(), state));
    rollback.finish(&label, details, result)
}

pub(crate) struct MigrationFile {
    pub(crate) name: String,
    pub(crate) sha256: String,
    pub(crate) path: PathBuf,
}

pub(crate) struct MigrationDrift {
    pub(crate) kind: &'static str,
    pub(crate) message: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub(crate) struct MigrationState {
    pub(crate) migrations: Vec<AppliedMigration>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct AppliedMigration {
    pub(crate) name: String,
    pub(crate) sha256: String,
    pub(crate) applied_at: u64,
}

pub(crate) fn scan_migration_files(dir: &Path) -> Result<Vec<MigrationFile>> {
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let mut files = Vec::new();
    for entry in std::fs::read_dir(dir)
        .with_context(|| format!("cannot read migrations directory `{}`", dir.display()))?
    {
        let entry =
            entry.with_context(|| format!("cannot read entry under `{}`", dir.display()))?;
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("sql") {
            continue;
        }
        let bytes = std::fs::read(&path)
            .with_context(|| format!("cannot read migration `{}`", path.display()))?;
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("<invalid>")
            .to_string();
        let sha256 = corvid_hex::encode(&Sha256::digest(&bytes));
        files.push(MigrationFile { name, sha256, path });
    }
    files.sort_by(|left, right| left.name.cmp(&right.name));
    Ok(files)
}

pub(crate) fn detect_migration_drift(
    migrations: &[MigrationFile],
    state: &MigrationState,
) -> Vec<MigrationDrift> {
    let mut drift = Vec::new();
    let mut seen_versions = std::collections::HashMap::<String, String>::new();
    for migration in migrations {
        let version = migration_version(&migration.name);
        if let Some(previous) = seen_versions.insert(version.clone(), migration.name.clone()) {
            drift.push(MigrationDrift {
                kind: "duplicate",
                message: format!(
                    "version `{version}` appears in `{previous}` and `{}`",
                    migration.name
                ),
            });
        }
    }

    for applied in &state.migrations {
        match migrations
            .iter()
            .find(|migration| migration.name == applied.name)
        {
            Some(current) if current.sha256 != applied.sha256 => drift.push(MigrationDrift {
                kind: "changed",
                message: format!(
                    "`{}` expected sha256:{}, actual sha256:{}",
                    applied.name, applied.sha256, current.sha256
                ),
            }),
            Some(_) => {}
            None => drift.push(MigrationDrift {
                kind: "missing",
                message: format!("applied migration `{}` is missing from disk", applied.name),
            }),
        }
    }

    let file_order = migrations
        .iter()
        .map(|migration| migration.name.as_str())
        .collect::<Vec<_>>();
    let mut last_index = None;
    for applied in &state.migrations {
        if let Some(index) = file_order.iter().position(|name| *name == applied.name) {
            if last_index.is_some_and(|last| index < last) {
                drift.push(MigrationDrift {
                    kind: "out_of_order",
                    message: format!(
                        "applied migration `{}` is earlier than a previously applied migration",
                        applied.name
                    ),
                });
            }
            last_index = Some(index);
        }
    }

    drift
}

pub(crate) fn migration_version(name: &str) -> String {
    name.split_once('_')
        .map(|(version, _)| version)
        .or_else(|| name.split_once('.').map(|(version, _)| version))
        .unwrap_or(name)
        .to_string()
}

pub(crate) fn load_migration_state(path: &Path) -> Result<MigrationState> {
    if !path.exists() {
        return Ok(MigrationState::default());
    }
    let bytes = std::fs::read(path)
        .with_context(|| format!("cannot read migration state `{}`", path.display()))?;
    serde_json::from_slice(&bytes)
        .with_context(|| format!("cannot parse migration state `{}`", path.display()))
}

pub(crate) fn save_migration_state(path: &Path, state: &MigrationState) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("cannot create migration state dir `{}`", parent.display()))?;
    }
    let json = serde_json::to_vec_pretty(state).context("cannot serialize migration state")?;
    use std::io::Write;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    temp.write_all(&json)?;
    temp.persist(path)
        .map(|_| ())
        .with_context(|| format!("cannot write migration state `{}`", path.display()))
}

pub(crate) fn now_unix_seconds() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

pub(crate) fn rollback_migration_path(down_dir: &Path, applied_name: &str) -> PathBuf {
    down_dir.join(format!("{applied_name}.down.sql"))
}
