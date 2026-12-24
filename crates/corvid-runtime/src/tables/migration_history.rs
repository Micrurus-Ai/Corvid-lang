//! The migration files as the schema's history, replayed and compared
//! with the declared tables.
//!
//! The migrations are applied, in order, to an empty database, and the
//! declared tables are compared with what that leaves. `corvid migrate
//! plan` writes the migration from the differences; `corvid serve`, `corvid
//! migrate up` and a built server refuse to start, or to apply, while the
//! program declares a SQLite change no migration holds. They all call
//! this one comparison, so they cannot disagree about what a migration
//! holds.
//!
//! On SQLite the history is an in-memory database ([`SqliteHistory`]).
//! Postgres migrations cannot run there; `corvid migrate plan` replays them
//! on a scratch database through its own [`MigrationHistory`].

use super::{
    create_record_table_sql, create_table_sql_on, plan_embedding_records, plan_index_changes, IndexChange, StoredIndex, plan_table_change, register_sqlite_collations,
    PlanRefusal, StoredColumn, TableChange, TableSchema, EMBEDDING_RECORD_TABLE, ORDERED_METHOD,
};
use anyhow::{Context, Result};
use rusqlite::{Connection, OptionalExtension};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// One migration file: its name, which orders it, the SHA-256 of its
/// bytes, and where it is.
pub struct MigrationFile {
    pub name: String,
    pub sha256: String,
    pub path: PathBuf,
}

/// The `.sql` files in `dir`, in name order; none when `dir` does not
/// exist.
pub fn scan_migration_files(dir: &Path) -> Result<Vec<MigrationFile>> {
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

/// The folder holding each database's migrations, under `root`: `root`
/// itself when the program declares one database, and `root/<database>`
/// for each when it declares several. Migration files directly in `root`
/// belonged to the single database the program had before; running them
/// against any one of several would be a guess, so they must be moved
/// first, and several databases refuse such a `root`.
/// `databases` is every database the program declares, with tables or
/// not, so plan, serve, the migration runner and a built server agree
/// on each folder.
pub fn migration_folders<'a>(root: &Path, databases: &[&'a str]) -> Result<Vec<(&'a str, PathBuf)>> {
    if let [one] = databases {
        return Ok(vec![(*one, root.to_path_buf())]);
    }
    let flat = std::fs::read_dir(root)
        .map(|entries| entries.flatten().any(|e| e.path().extension().is_some_and(|x| x == "sql")))
        .unwrap_or(false);
    if flat {
        anyhow::bail!(
            "this program uses {} databases ({}), so each keeps its migrations in `{}/<database>/`, but `{}` holds migrations directly; move them into the folder of the database they belong to",
            databases.len(),
            databases.iter().map(|d| format!("`{d}`")).collect::<Vec<_>>().join(", "),
            root.display(),
            root.display(),
        );
    }
    Ok(databases.iter().map(|name| (*name, root.join(name))).collect())
}

/// Where the migrations are applied while comparing.
pub trait MigrationHistory {
    /// Run one migration's SQL.
    fn run(&mut self, sql: &str) -> Result<()>;

    /// A table's columns as the migrations left them; empty if no
    /// migration creates it.
    fn stored_columns(&mut self, table: &str) -> Result<Vec<StoredColumn>>;

    /// Each `(column, model identity)` the history records for `table`
    /// (embedding models MI-1); empty when it records none.
    fn recorded_models(&mut self, table: &str) -> Result<Vec<(String, String)>>;

    /// The model each of `schema`'s embedding columns records in a
    /// comment, as histories written before the record table did. Only a
    /// PostgreSQL history has them.
    fn legacy_comments(&mut self, _schema: &TableSchema) -> Result<HashMap<String, String>> {
        Ok(HashMap::new())
    }

    /// A table's indexes as the migrations left them, each with its shape,
    /// so a declared index is matched by what it does, not its name.
    fn stored_indexes(&mut self, table: &str) -> Result<Vec<StoredIndex>>;

    /// The statements bringing `schema`'s embedding records to its
    /// declarations, or why they cannot.
    fn plan_records(&mut self, schema: &TableSchema) -> Result<std::result::Result<Vec<String>, Vec<String>>> {
        let recorded = self.recorded_models(&schema.name)?;
        let comments = self.legacy_comments(schema)?;
        Ok(plan_embedding_records(schema, &recorded, &|column| comments.get(column).cloned()))
    }
}

/// A SQLite history: an empty in-memory database.
pub struct SqliteHistory(Connection);

impl SqliteHistory {
    pub fn new() -> Result<Self> {
        let connection = Connection::open_in_memory().context("open an in-memory database")?;
        register_sqlite_collations(&connection).context("prepare the in-memory database")?;
        Ok(Self(connection))
    }
}

/// A table's only key column, declared exactly `INTEGER`, is SQLite's
/// rowid and can never hold NULL, though `pragma_table_info` reports it
/// without `NOT NULL` when a hand-written migration leaves that out. A key
/// of several columns, or one declared `INT` or `BIGINT`, is not the rowid
/// and can hold NULL, so it is left as stored.
///
/// Neither is a key SQLite gave an index of its own (`key_has_index`):
/// `id INTEGER PRIMARY KEY DESC`, written on the column, is not the rowid,
/// so SQLite indexes it, and it can hold NULL. `pragma_table_info` reports
/// it exactly as it reports the rowid, so the index is what tells them
/// apart. `PRIMARY KEY (id DESC)`, written on the table, is still the rowid
/// and has no index. A `WITHOUT ROWID` table's key is indexed, and its
/// catalog already says `NOT NULL`.
fn mark_sqlite_rowid_key_not_null(columns: &mut [StoredColumn], key_has_index: bool) {
    if key_has_index {
        return;
    }
    if let [key] = columns.iter_mut().filter(|column| column.primary_key).collect::<Vec<_>>().as_mut_slice() {
        if key.sql_type.eq_ignore_ascii_case("INTEGER") {
            key.not_null = true;
        }
    }
}

impl MigrationHistory for SqliteHistory {
    fn run(&mut self, sql: &str) -> Result<()> {
        self.0.execute_batch(sql).map_err(Into::into)
    }

    fn stored_columns(&mut self, table: &str) -> Result<Vec<StoredColumn>> {
        sqlite_stored_columns(&self.0, table)
    }

    fn recorded_models(&mut self, table: &str) -> Result<Vec<(String, String)>> {
        sqlite_recorded_models(&self.0, table)
    }

    fn stored_indexes(&mut self, table: &str) -> Result<Vec<StoredIndex>> {
        sqlite_stored_indexes(&self.0, table)
    }
}

/// A live SQLite database, read for the start check: its catalog is read
/// through the same functions as a replay's, on the connection the program
/// itself uses. It never runs SQL; the start check must not change a
/// database.
pub struct LiveSqliteHistory(pub std::sync::Arc<std::sync::Mutex<Connection>>);

impl LiveSqliteHistory {
    fn connection(&self) -> Result<std::sync::MutexGuard<'_, Connection>> {
        self.0.lock().map_err(|_| anyhow::anyhow!("the database's connection is poisoned by an earlier failure"))
    }
}

impl MigrationHistory for LiveSqliteHistory {
    fn run(&mut self, _sql: &str) -> Result<()> {
        anyhow::bail!("internal error: the start check asked to change a live database")
    }

    fn stored_columns(&mut self, table: &str) -> Result<Vec<StoredColumn>> {
        sqlite_stored_columns(&*self.connection()?, table)
    }

    fn recorded_models(&mut self, table: &str) -> Result<Vec<(String, String)>> {
        sqlite_recorded_models(&*self.connection()?, table)
    }

    fn stored_indexes(&mut self, table: &str) -> Result<Vec<StoredIndex>> {
        sqlite_stored_indexes(&*self.connection()?, table)
    }
}

/// A SQLite table's columns as its catalog holds them, with the rowid
/// rule ([`mark_sqlite_rowid_key_not_null`]); empty when there is no such
/// table. The one reader of a SQLite table's columns, for a replay and a
/// live database alike.
pub(crate) fn sqlite_stored_columns(connection: &Connection, table: &str) -> Result<Vec<StoredColumn>> {
    let mut statement = connection.prepare("SELECT name, type, \"notnull\", pk FROM pragma_table_info(?1)")?;
    let columns = statement.query_map([table], |row| {
        Ok(StoredColumn {
            name: row.get(0)?,
            sql_type: row.get(1)?,
            not_null: row.get::<_, i64>(2)? != 0,
            primary_key: row.get::<_, i64>(3)? != 0,
            numbered: false,
        })
    })?;
    let mut columns: Vec<StoredColumn> = columns.collect::<rusqlite::Result<_>>()?;
    // Only a key of one column can be `AUTOINCREMENT`, so a table made
    // with it numbers its rows through that key.
    let created: Option<String> = connection
        .query_row("SELECT sql FROM sqlite_master WHERE type = 'table' AND name = ?1", [table], |row| row.get(0))
        .optional()?
        .flatten();
    if created.as_deref().is_some_and(super::schema::sqlite_creation_is_numbered) {
        for column in columns.iter_mut().filter(|column| column.primary_key) {
            column.numbered = true;
        }
    }
    let key_has_index: i64 =
        connection.query_row("SELECT count(*) FROM pragma_index_list(?1) WHERE origin = 'pk'", [table], |row| row.get(0))?;
    mark_sqlite_rowid_key_not_null(&mut columns, key_has_index > 0);
    Ok(columns)
}

/// Each `(column, model identity)` a SQLite database records for `table`.
pub(crate) fn sqlite_recorded_models(connection: &Connection, table: &str) -> Result<Vec<(String, String)>> {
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

/// The names of a SQLite table's indexes, not counting the one SQLite
/// makes for a key.
pub(crate) fn sqlite_stored_indexes(connection: &Connection, table: &str) -> Result<Vec<StoredIndex>> {
    // Every index, the ones a table's own `UNIQUE` or key makes included,
    // since those answer lookups and hold uniqueness as well.
    let mut list = connection.prepare("SELECT name, \"unique\", partial FROM pragma_index_list(?1) ORDER BY name")?;
    let found: Vec<(String, bool, bool)> = list
        .query_map([table], |row| Ok((row.get(0)?, row.get::<_, i64>(1)? != 0, row.get::<_, i64>(2)? != 0)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut keys = connection.prepare("SELECT name FROM pragma_index_info(?1) ORDER BY seqno")?;
    let mut statement = connection.prepare("SELECT sql FROM sqlite_schema WHERE type = 'index' AND name = ?1")?;
    let mut indexes = Vec::new();
    for (name, unique, partial) in found {
        // An expression key has no column name.
        let columns: Vec<Option<String>> = keys.query_map([&name], |row| row.get(0))?.collect::<rusqlite::Result<_>>()?;
        let columns = if columns.iter().all(Option::is_some) { columns.into_iter().flatten().collect() } else { Vec::new() };
        // SQLite keeps no column's collation where a pragma reads it, so a
        // key compares as its column does unless the index's statement
        // names another; one a `UNIQUE` or key makes has no statement.
        let written: Option<String> = statement.query_row([&name], |row| row.get(0)).optional()?.flatten();
        let plain_keys = !written.as_deref().is_some_and(names_a_collation);
        indexes.push(StoredIndex { name, columns, unique, partial, method: ORDERED_METHOD.into(), operator_classes: Vec::new(), plain_keys });
    }
    Ok(indexes)
}

/// Whether a SQLite `CREATE INDEX` statement names a collation: the word
/// `COLLATE` outside every quoted name and string, so a column called
/// `"collate"` or `collated_at` is not read as one.
fn names_a_collation(statement: &str) -> bool {
    let mut chars = statement.chars();
    let mut word = String::new();
    while let Some(c) = chars.next() {
        let close = match c {
            '"' | '\'' | '`' => Some(c),
            '[' => Some(']'),
            _ => None,
        };
        if let Some(close) = close {
            if word.eq_ignore_ascii_case("COLLATE") {
                return true;
            }
            word.clear();
            // A doubled quote inside a quoted name ends it and opens the
            // next part straight away, which skipping to each close reads
            // the same.
            chars.by_ref().find(|&next| next == close);
        } else if c.is_alphanumeric() || c == '_' || c == '$' {
            word.push(c);
        } else {
            if word.eq_ignore_ascii_case("COLLATE") {
                return true;
            }
            word.clear();
        }
    }
    word.eq_ignore_ascii_case("COLLATE")
}

/// What the declared tables need that the history does not hold. The
/// explanations are for every caller; only the planner writes the SQL.
#[derive(Default)]
pub struct Differences<'a> {
    pub created: Vec<&'a TableSchema>,
    pub changed: Vec<(&'a TableSchema, TableChange)>,
    pub refusals: Vec<PlanRefusal>,
    pub recorded_tables: Vec<&'a TableSchema>,
    pub indexed: Vec<&'a TableSchema>,
    pub index_changes: Vec<IndexChange>,
    pub sql: String,
    pub index_sql: String,
}

/// Replay `migrations` on `history`, which must be fresh, and compare the
/// declared `schemas` with what that leaves. Rebuilding a table can drop
/// indexes, so indexes are checked after rehearsing the table changes.
pub fn compare<'a>(migrations: &[MigrationFile], schemas: &'a [TableSchema], history: &mut dyn MigrationHistory) -> Result<Differences<'a>> {
    replay(migrations, history)?;
    stored_differences(schemas, history, Rehearse::Yes)
}

/// Run `migrations` on `history`, in order.
pub fn replay(migrations: &[MigrationFile], history: &mut dyn MigrationHistory) -> Result<()> {
    for migration in migrations {
        let sql = std::fs::read_to_string(&migration.path)
            .with_context(|| format!("cannot read migration `{}`", migration.path.display()))?;
        history
            .run(&sql)
            .with_context(|| format!("migration `{}` does not apply in order to an empty database", migration.name))?;
    }
    Ok(())
}

/// Whether [`stored_differences`] runs the planned table changes on the
/// history before it compares indexes, as a planner does on a copy, so a
/// rebuilt table's lost indexes are seen. Never on a live database.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rehearse {
    Yes,
    No,
}

/// Compare the declared `schemas` with what `history` holds now.
pub fn stored_differences<'a>(schemas: &'a [TableSchema], history: &mut dyn MigrationHistory, rehearse: Rehearse) -> Result<Differences<'a>> {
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
            Err(reasons) => refusals.extend(reasons.into_iter().map(PlanRefusal::stated)),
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
    if refusals.is_empty() && rehearse == Rehearse::Yes {
        history.run(sql).context("the planned migration does not run on the migrated schema")?;
    }
    for schema in schemas {
        let stored = history.stored_indexes(&schema.name)?;
        let changes = plan_index_changes(schema, &stored);
        if changes.is_empty() {
            continue;
        }
        for change in changes {
            index_sql.push_str(&format!("-- {}.\n{}\n", change.comment, change.statement));
            index_changes.push(change);
        }
        index_sql.push('\n');
        indexed.push(schema);
    }
    Ok(differences)
}

/// What a SQLite database's declared tables need that its migrations do
/// not hold: the database, each difference, and whether the planner
/// refuses one of them, which changes the fix.
#[derive(Debug, Clone, PartialEq)]
pub struct UnplannedChanges {
    pub database: String,
    pub reasons: Vec<String>,
    pub refused: bool,
}

impl UnplannedChanges {
    /// The one sentence every server and `corvid migrate up` says for it.
    pub fn sentence(&self) -> String {
        let fix = if self.refused {
            "change the declarations as directed, then run `corvid migrate plan`"
        } else {
            "run `corvid migrate plan`, review the migration it writes, then `corvid migrate up`"
        };
        format!("the program declares changes no migration holds yet: database `{}`: {}; {fix}", self.database, self.reasons.join("; "))
    }

    /// The sentence for a database whose migrations have all been applied
    /// ([`unplanned_after_applying`]): either no migration makes these
    /// changes, or the database was changed after its migrations ran.
    pub fn applied_sentence(&self) -> String {
        let fix = if self.refused {
            "change the declarations as directed, then run `corvid migrate plan`"
        } else {
            "run `corvid migrate plan`, review the migration it writes, then `corvid migrate up`; if the database was changed by hand, put it back as its migrations made it"
        };
        format!("the database does not hold what the program declares, after every migration: database `{}`: {}; {fix}", self.database, self.reasons.join("; "))
    }
}

/// Why a SQLite database's declared tables are not what its migrations
/// leave, as one sentence with the fix; `None` when they are. A program
/// check never writes a migration or replays SQL on the live database.
pub fn unplanned_sqlite(migrations: &[MigrationFile], schemas: &[TableSchema]) -> Result<Option<String>> {
    Ok(unplanned_changes(migrations, schemas)?.map(|changes| changes.sentence()))
}

/// What a program declares that its migrations must hold: every database
/// it names, with tables or not, and every table's shape. `corvid serve`
/// and `corvid jobs run` read these from the source; a build carries them
/// into the built server and job runner, so the migrations a program is
/// started next to are checked the same way wherever it runs. The
/// migrations themselves are read at each start, never at build time,
/// since one written after the build must count.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct DeclaredSchemas {
    pub databases: Vec<String>,
    pub tables: Vec<TableSchema>,
}

impl DeclaredSchemas {
    /// The refusal `program` starts with when a SQLite database declares
    /// a change its migrations under `root` do not hold; `None` when every
    /// one is planned, or no table is on SQLite.
    pub fn start_refusal(&self, program: &str, root: &Path) -> Result<Option<String>> {
        if !self.tables.iter().any(|table| table.engine == super::TableEngine::Sqlite) {
            return Ok(None);
        }
        let names: Vec<&str> = self.databases.iter().map(String::as_str).collect();
        let found = unplanned_at_start(root, &names, &self.tables)?;
        if found.is_empty() {
            return Ok(None);
        }
        let reasons: Vec<String> = found.iter().map(UnplannedChanges::sentence).collect();
        Ok(Some(format!("`{program}` did not start: {}", reasons.join("\n"))))
    }
}

/// The SQLite databases among `databases` whose declared tables need a
/// change their folder under `root` does not hold ([`migration_folders`]).
/// A Postgres database is not asked: replaying its migrations needs a
/// scratch database, which a server does not have.
pub fn unplanned_at_start(root: &Path, databases: &[&str], schemas: &[TableSchema]) -> Result<Vec<UnplannedChanges>> {
    let folders = migration_folders(root, databases)?;
    let mut found = Vec::new();
    for (database, folder) in &folders {
        let tables: Vec<TableSchema> = if folders.len() == 1 {
            schemas.to_vec()
        } else {
            schemas.iter().filter(|table| table.database == *database).cloned().collect()
        };
        if tables.is_empty() || tables[0].engine != super::TableEngine::Sqlite {
            continue;
        }
        if let Some(changes) = unplanned_changes(&scan_migration_files(folder)?, &tables)? {
            found.push(changes);
        }
    }
    Ok(found)
}

/// [`unplanned_sqlite`]'s finding, before it is worded.
pub fn unplanned_changes(migrations: &[MigrationFile], schemas: &[TableSchema]) -> Result<Option<UnplannedChanges>> {
    let Some(first) = schemas.first() else { return Ok(None) };
    let diff = compare(migrations, schemas, &mut SqliteHistory::new()?)?;
    let refused = !diff.refusals.is_empty();
    let reasons = difference_lines(diff, Worded::AsPlanned);
    Ok((!reasons.is_empty()).then(|| UnplannedChanges { database: first.database.clone(), reasons, refused }))
}

/// What a database whose migrations have all been applied still lacks of
/// its declarations, read from the live database through `history`, which
/// is never written. On PostgreSQL, where replaying the migrations needs a
/// scratch database, this is how `corvid migrate up` and `corvid migrate
/// status` ask what [`unplanned_changes`] asks on SQLite.
pub fn unplanned_after_applying(schemas: &[TableSchema], history: &mut dyn MigrationHistory) -> Result<Option<UnplannedChanges>> {
    let Some(first) = schemas.first() else { return Ok(None) };
    let diff = stored_differences(schemas, history, Rehearse::No)?;
    let refused = !diff.refusals.is_empty();
    let reasons = difference_lines(diff, Worded::AsPlanned);
    Ok((!reasons.is_empty()).then(|| UnplannedChanges { database: first.database.clone(), reasons, refused }))
}

/// How [`difference_lines`] words each difference.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Worded {
    /// As the migration still to be written would make it, with the
    /// planner's fix for what it refuses.
    AsPlanned,
    /// As what is stored against what is declared, for a database changed
    /// by hand: the difference alone, since the planner's fix is not the
    /// fix there.
    AsStored,
}

/// Each difference in `diff`, as one line: the planner's refusals first,
/// then each table to create, each table change, each embedding record and
/// each index. The unplanned-changes check and the stored-as-declared
/// check both say a difference in these words.
pub(crate) fn difference_lines(diff: Differences<'_>, worded: Worded) -> Vec<String> {
    let mut lines: Vec<String> = diff
        .refusals
        .into_iter()
        .map(|refusal| match worded {
            Worded::AsPlanned => refusal.to_string(),
            Worded::AsStored => refusal.stored,
        })
        .collect();
    for table in diff.created {
        lines.push(match worded {
            Worded::AsPlanned => format!("create table `{}`", table.name),
            Worded::AsStored => format!("table `{}` is declared but not stored", table.name),
        });
    }
    for (table, change) in diff.changed {
        let said = match worded {
            Worded::AsPlanned => change.summary,
            Worded::AsStored => change.differences,
        };
        for line in said {
            lines.push(format!("table `{}`: {line}", table.name));
        }
    }
    for table in diff.recorded_tables {
        lines.push(match worded {
            Worded::AsPlanned => format!("record the embedding models for table `{}`", table.name),
            Worded::AsStored => format!("the embedding models of table `{}` are not recorded as declared", table.name),
        });
    }
    lines.extend(diff.index_changes.into_iter().map(|change| match worded {
        Worded::AsPlanned => change.comment,
        Worded::AsStored => change.difference,
    }));
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_collation_is_read_only_where_the_statement_names_one() {
        assert!(names_a_collation("CREATE INDEX x ON t (owner COLLATE NOCASE)"));
        assert!(names_a_collation("create index x on t(owner collate nocase, job)"));
        assert!(!names_a_collation("CREATE INDEX x ON t (owner, job)"));
        assert!(!names_a_collation("CREATE INDEX x ON t (collated_at)"), "a name that begins with the word");
        assert!(!names_a_collation(r#"CREATE INDEX "collate" ON t ("collate", [COLLATE], `collate`)"#), "quoted names");
    }

    /// Whether each form of a sole integer key is read as never empty, and
    /// whether SQLite agrees by refusing an empty one.
    #[test]
    fn a_sole_integer_key_is_never_empty_only_where_sqlite_makes_it_the_rowid() {
        let connection = Connection::open_in_memory().unwrap();
        let forms = [
            ("rowid", "CREATE TABLE rowid_key (id INTEGER PRIMARY KEY, note TEXT)", true),
            ("ascending", "CREATE TABLE ascending_key (id INTEGER PRIMARY KEY ASC, note TEXT)", true),
            ("descending on the table", "CREATE TABLE table_desc_key (id INTEGER, note TEXT, PRIMARY KEY (id DESC))", true),
            ("descending on the column", "CREATE TABLE column_desc_key (id INTEGER PRIMARY KEY DESC, note TEXT)", false),
            ("without rowid", "CREATE TABLE no_rowid_key (id INTEGER PRIMARY KEY, note TEXT) WITHOUT ROWID", true),
            ("declared INT", "CREATE TABLE int_key (id INT PRIMARY KEY, note TEXT)", false),
        ];
        for (form, create, never_empty) in forms {
            connection.execute_batch(create).unwrap();
            let table = create.split_whitespace().nth(2).unwrap();
            let read = sqlite_stored_columns(&connection, table).unwrap();
            let key = read.iter().find(|column| column.name == "id").unwrap();
            assert_eq!(key.not_null, never_empty, "{form}: read as never empty");
            // SQLite itself: an empty key is refused, or given a row id,
            // exactly where it can never be empty.
            let _ = connection.execute(&format!("INSERT INTO {table} (id, note) VALUES (NULL, 'x')"), []);
            let empty: i64 = connection.query_row(&format!("SELECT count(*) FROM {table} WHERE id IS NULL"), [], |row| row.get(0)).unwrap();
            assert_eq!(empty == 0, never_empty, "{form}: SQLite holds an empty key");
        }
    }

    #[test]
    fn a_sqlite_index_in_another_collation_does_not_serve_a_lookup() {
        let connection = Connection::open_in_memory().unwrap();
        connection
            .execute_batch(
                "CREATE TABLE t (owner TEXT NOT NULL, job TEXT PRIMARY KEY);
                 CREATE INDEX by_owner ON t (owner);
                 CREATE INDEX by_owner_nocase ON t (owner COLLATE NOCASE);",
            )
            .unwrap();
        let read = sqlite_stored_indexes(&connection, "t").unwrap();
        let plain = |name: &str| read.iter().find(|index| index.name == name).map(|index| index.plain_keys);
        assert_eq!(plain("by_owner"), Some(true));
        assert_eq!(plain("by_owner_nocase"), Some(false));
        assert_eq!(plain("sqlite_autoindex_t_1"), Some(true), "the key's own index has no statement");
    }
}
