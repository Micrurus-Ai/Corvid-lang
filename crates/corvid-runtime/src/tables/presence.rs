//! Whether a program's declared tables are in their databases, and the
//! words a server refuses to start with when they are not.
//!
//! A table is declared in source and created by a migration, so a program
//! can be started against a database its migrations were never applied
//! to. A server asks here before it listens, and refuses to start with
//! each table named, instead of answering its first request with a
//! failure.
//!
//! This is in the runtime so that every server asks the same questions
//! and refuses in the same words: the caller gives each table as the
//! runtime sees it, and its own name for the refusal.

use super::{TableRef, CREATE_TABLES_HINT};
use crate::Runtime;

/// What was learned about a program's tables.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TablePresence {
    /// Each `(table, database)` its database answered for and does not
    /// hold, in the order asked.
    pub missing: Vec<(String, String)>,
    /// Each `(table, database, column)` whose stored table has no such
    /// column: the source declares it and no migration has added it.
    pub behind: Vec<(String, String, String)>,
    /// Each `(database, reason)` that could not be asked. Nothing is known
    /// about the tables in it.
    pub unreachable: Vec<(String, String)>,
    /// Each `(database, said)` for a SQLite database a missing table is
    /// in: which file it is, or that it has none, as
    /// [`super::DatabaseFile::said`] words it. A relative location is
    /// read from the directory the server was started in, so the refusal
    /// names the file it looked at.
    pub files: Vec<(String, String)>,
    /// Each `(table, database)` whose database is made empty each time it
    /// is opened, such as one in memory: no migration can give it the table.
    pub never_kept: Vec<(String, String)>,
}

impl TablePresence {
    /// Ask `database` whether it holds `table` as declared, and keep the
    /// answer. `target` is the table as the runtime sees it, or why the
    /// caller could not describe it. A database that could not be asked
    /// is asked once: its later tables are passed over.
    pub async fn ask(&mut self, runtime: &Runtime, table: &str, database: &str, target: Result<&TableRef<'_>, String>) {
        if self.unreachable.iter().any(|(unreachable, _)| unreachable == database) {
            return;
        }
        // A SQLite file that is not there is never opened, which would
        // make an empty one: each of its tables is missing.
        let file = target.as_ref().ok().and_then(|target| runtime.sqlite_file_of(target));
        if let Some(file) = file.as_ref().filter(|file| !file.exists()) {
            self.missing.push((table.to_string(), database.to_string()));
            self.name_file(database, file);
            return;
        }
        let starts_empty = target.as_ref().is_ok_and(|target| runtime.starts_empty(target));
        match standing(runtime, target).await {
            Ok(Standing::Missing) if starts_empty => self.never_kept.push((table.to_string(), database.to_string())),
            Ok(Standing::Missing) => {
                self.missing.push((table.to_string(), database.to_string()));
                if let Some(file) = &file {
                    self.name_file(database, file);
                }
            }
            Ok(Standing::Lacks(column)) => self.behind.push((table.to_string(), database.to_string(), column)),
            Ok(Standing::AsDeclared) => {}
            Err(reason) => self.unreachable.push((database.to_string(), reason)),
        }
    }

    fn name_file(&mut self, database: &str, file: &super::DatabaseFile) {
        if !self.files.iter().any(|(named, _)| named == database) {
            self.files.push((database.to_string(), file.said()));
        }
    }

    /// Ask about each of `tables`, as the runtime describes them, in order.
    pub async fn of_tables(runtime: &Runtime, tables: &[super::DeclaredTable]) -> Self {
        let mut found = Self::default();
        for table in tables {
            let target = table.target(None);
            found.ask(runtime, &table.name, &table.database.name, target.as_ref().map_err(String::clone)).await;
        }
        found
    }

    /// One warning for each database that could not be asked. Such a
    /// database does not refuse the start, because nothing is known about
    /// its tables: each request that uses it fails with the database
    /// named until it can be reached.
    pub fn warnings(&self) -> Vec<String> {
        self.unreachable
            .iter()
            .map(|(database, reason)| {
                format!("warning: database `{database}` could not be asked whether its tables exist ({reason}); requests that use it fail until it can be reached")
            })
            .collect()
    }

    /// Why `server` (`corvid serve`, say) does not start, or `None` when
    /// every table asked for is there as declared. A database that cannot
    /// keep its tables is named first, since migrating does not help there,
    /// then missing tables, then tables that are behind.
    pub fn refusal(&self, server: &str) -> Option<String> {
        if let Some((table, database)) = self.never_kept.first() {
            return Some(format!(
                "`{server}` did not start: database `{database}` is kept in memory, so it is empty each time it is opened and no migration can give it table `{table}`. Give it a file in the source, such as `location: \"{database}.sqlite\"`, then {CREATE_TABLES_HINT}. A test needs no file: `corvid test` makes each test's tables from the declarations"
            ));
        }
        missing_refusal(server, &self.missing, &self.files).or_else(|| behind_refusal(server, &self.behind))
    }
}

/// How a stored table stands against its declaration.
enum Standing {
    Missing,
    Lacks(String),
    AsDeclared,
}

async fn standing(runtime: &Runtime, target: Result<&TableRef<'_>, String>) -> Result<Standing, String> {
    let target = target?;
    if runtime.table_is_missing(target).await.map_err(|e| e.to_string())? {
        return Ok(Standing::Missing);
    }
    Ok(match runtime.table_lacks_column(target).await.map_err(|e| e.to_string())? {
        Some(column) => Standing::Lacks(column),
        None => Standing::AsDeclared,
    })
}

/// The refusal for these missing `(table, database)` pairs, or `None`
/// when there are none, ending with a line for each SQLite database's
/// file in `files`.
fn missing_refusal(server: &str, missing: &[(String, String)], files: &[(String, String)]) -> Option<String> {
    let named = |(table, database): &(String, String)| format!("table `{table}` of database `{database}`");
    let what = match missing {
        [] => return None,
        [only] => format!("{} does not exist yet", named(only)),
        several => {
            let lines: Vec<String> = several.iter().map(|pair| format!("\n  {}", named(pair))).collect();
            format!("{} tables do not exist in their databases yet:{}\n", several.len(), lines.concat())
        }
    };
    let join = if missing.len() == 1 { "; " } else { "" };
    let files: String = files.iter().map(|(database, said)| format!("\ndatabase `{database}` {said}")).collect();
    Some(format!("`{server}` did not start: {what}{join}{CREATE_TABLES_HINT}{files}"))
}

/// The refusal for these `(table, database, column)` triples, each a column
/// the source declares and the stored table does not have, or `None`.
fn behind_refusal(server: &str, behind: &[(String, String, String)]) -> Option<String> {
    let named = |(table, database, column): &(String, String, String)| format!("table `{table}` of database `{database}` has no column `{column}` yet");
    let what = match behind {
        [] => return None,
        [only] => format!("{}; ", named(only)),
        several => {
            let lines: Vec<String> = several.iter().map(|one| format!("\n  {}", named(one))).collect();
            format!("{} tables are behind what the program declares:{}\n", several.len(), lines.concat())
        }
    };
    Some(format!("`{server}` did not start: {what}{CREATE_TABLES_HINT}"))
}

#[cfg(test)]
mod tests {
    use super::{behind_refusal, missing_refusal, TablePresence};

    #[test]
    fn a_table_behind_its_declaration_is_named_with_its_column_and_the_commands() {
        assert_eq!(behind_refusal("corvid serve", &[]), None);
        let one = |table: &str, column: &str| (table.to_string(), "shelf".to_string(), column.to_string());
        assert_eq!(
            behind_refusal("corvid serve", &[one("Item", "note")]).unwrap(),
            "`corvid serve` did not start: table `Item` of database `shelf` has no column `note` yet; run `corvid migrate plan`, review the migration it writes, then `corvid migrate up`"
        );
        assert!(behind_refusal("corvid serve", &[one("Item", "note"), one("Loan", "due")])
            .unwrap()
            .starts_with("`corvid serve` did not start: 2 tables are behind what the program declares:\n  table `Item`"));
    }

    #[test]
    fn the_refusal_names_each_table_its_database_and_the_commands() {
        assert_eq!(missing_refusal("corvid serve", &[], &[]), None);
        let pair = |table: &str, database: &str| (table.to_string(), database.to_string());
        assert_eq!(
            missing_refusal("corvid serve", &[pair("Ticket", "desk")], &[]).unwrap(),
            "`corvid serve` did not start: table `Ticket` of database `desk` does not exist yet; run `corvid migrate plan`, review the migration it writes, then `corvid migrate up`"
        );
        assert_eq!(
            missing_refusal("corvid serve", &[pair("Ticket", "desk"), pair("Note", "archive")], &[]).unwrap(),
            "`corvid serve` did not start: 2 tables do not exist in their databases yet:\n  table `Ticket` of database `desk`\n  table `Note` of database `archive`\nrun `corvid migrate plan`, review the migration it writes, then `corvid migrate up`"
        );
    }

    /// Planning and applying a migration cannot help a database in memory,
    /// so its refusal asks for a file first, whatever else is missing.
    #[test]
    fn a_database_in_memory_is_asked_for_a_file() {
        let found = TablePresence {
            missing: vec![("Ticket".into(), "desk".into())],
            never_kept: vec![("Note".into(), "scratch".into())],
            ..TablePresence::default()
        };
        assert_eq!(
            found.refusal("corvid serve").unwrap(),
            "`corvid serve` did not start: database `scratch` is kept in memory, so it is empty each time it is opened and no migration can give it table `Note`. Give it a file in the source, such as `location: \"scratch.sqlite\"`, then run `corvid migrate plan`, review the migration it writes, then `corvid migrate up`. A test needs no file: `corvid test` makes each test's tables from the declarations"
        );
    }

    /// A SQLite database's file ends the refusal, one line for each.
    #[test]
    fn the_refusal_ends_with_the_file_each_database_is() {
        let pair = |table: &str, database: &str| (table.to_string(), database.to_string());
        assert_eq!(
            missing_refusal("./desk-server", &[pair("Ticket", "desk")], &[pair("desk", "has no file at `/srv/desk.sqlite`")]).unwrap(),
            "`./desk-server` did not start: table `Ticket` of database `desk` does not exist yet; run `corvid migrate plan`, review the migration it writes, then `corvid migrate up`\ndatabase `desk` has no file at `/srv/desk.sqlite`"
        );
    }

    /// Any server refuses in the same words, under its own name, and a
    /// missing table is named before one that is behind.
    #[test]
    fn a_server_refuses_under_its_own_name_missing_tables_first() {
        let found = TablePresence {
            missing: vec![("Ticket".into(), "desk".into())],
            behind: vec![("Item".into(), "shelf".into(), "note".into())],
            unreachable: vec![("archive".into(), "no route".into())],
            files: Vec::new(),
            never_kept: Vec::new(),
        };
        assert_eq!(
            found.refusal("./desk-server").unwrap(),
            "`./desk-server` did not start: table `Ticket` of database `desk` does not exist yet; run `corvid migrate plan`, review the migration it writes, then `corvid migrate up`"
        );
        assert_eq!(TablePresence::default().refusal("corvid serve"), None);
        assert_eq!(
            found.warnings(),
            vec!["warning: database `archive` could not be asked whether its tables exist (no route); requests that use it fail until it can be reached".to_string()]
        );
    }
}
