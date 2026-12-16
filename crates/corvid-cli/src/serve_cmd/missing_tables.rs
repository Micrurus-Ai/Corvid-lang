//! The start-time check that every table the program declares is in its
//! database. A table is created by a migration, so a program started
//! before its migrations were applied used to listen, and answer the
//! first request that touched a table with a failure. It refuses to start
//! instead, naming each table and the commands that create it.
//!
//! The same for a table that is there and behind its declaration: a
//! column added in the source whose migration was not applied. That
//! program used to start, answer reads, and fail its first write with
//! the engine's own words and no mention of a migration.

use corvid_ir::{IrFile, IrTable};
use corvid_runtime::tables::CREATE_TABLES_HINT;
use corvid_runtime::Runtime;

/// Refuse to start when a database answers that it does not hold one of
/// `tables`. A database that cannot be asked does not refuse the start,
/// because nothing is known about its tables: it is named on stderr, and
/// each request that uses it fails with the database named until it can
/// be reached.
pub(super) async fn refuse_missing_tables(ir: &IrFile, runtime: &Runtime, tables: &[IrTable]) -> anyhow::Result<()> {
    let found = corvid_vm::table_presence(ir, runtime, tables).await;
    for (database, reason) in &found.unreachable {
        eprintln!(
            "warning: database `{database}` could not be asked whether its tables exist ({reason}); requests that use it fail until it can be reached"
        );
    }
    if let Some(refusal) = refusal(&found.missing) {
        anyhow::bail!(refusal);
    }
    match behind_refusal(&found.behind) {
        Some(refusal) => anyhow::bail!(refusal),
        None => Ok(()),
    }
}

/// The refusal for these missing `(table, database)` pairs, or `None`
/// when there are none.
fn refusal(missing: &[(String, String)]) -> Option<String> {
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
    Some(format!("`corvid serve` did not start: {what}{join}{CREATE_TABLES_HINT}"))
}

/// The refusal for these `(table, database, column)` triples, each a column
/// the source declares and the stored table does not have, or `None`.
fn behind_refusal(behind: &[(String, String, String)]) -> Option<String> {
    let named = |(table, database, column): &(String, String, String)| format!("table `{table}` of database `{database}` has no column `{column}` yet");
    let what = match behind {
        [] => return None,
        [only] => format!("{}; ", named(only)),
        several => {
            let lines: Vec<String> = several.iter().map(|one| format!("\n  {}", named(one))).collect();
            format!("{} tables are behind what the program declares:{}\n", several.len(), lines.concat())
        }
    };
    Some(format!("`corvid serve` did not start: {what}{CREATE_TABLES_HINT}"))
}

#[cfg(test)]
mod tests {
    use super::{behind_refusal, refusal};

    #[test]
    fn a_table_behind_its_declaration_is_named_with_its_column_and_the_commands() {
        assert_eq!(behind_refusal(&[]), None);
        let one = |table: &str, column: &str| (table.to_string(), "shelf".to_string(), column.to_string());
        assert_eq!(
            behind_refusal(&[one("Item", "note")]).unwrap(),
            "`corvid serve` did not start: table `Item` of database `shelf` has no column `note` yet; run `corvid migrate plan`, review the migration it writes, then `corvid migrate up`"
        );
        assert!(behind_refusal(&[one("Item", "note"), one("Loan", "due")]).unwrap().starts_with("`corvid serve` did not start: 2 tables are behind what the program declares:\n  table `Item`"));
    }

    #[test]
    fn the_refusal_names_each_table_its_database_and_the_commands() {
        assert_eq!(refusal(&[]), None);
        let pair = |table: &str, database: &str| (table.to_string(), database.to_string());
        assert_eq!(
            refusal(&[pair("Ticket", "desk")]).unwrap(),
            "`corvid serve` did not start: table `Ticket` of database `desk` does not exist yet; run `corvid migrate plan`, review the migration it writes, then `corvid migrate up`"
        );
        assert_eq!(
            refusal(&[pair("Ticket", "desk"), pair("Note", "archive")]).unwrap(),
            "`corvid serve` did not start: 2 tables do not exist in their databases yet:\n  table `Ticket` of database `desk`\n  table `Note` of database `archive`\nrun `corvid migrate plan`, review the migration it writes, then `corvid migrate up`"
        );
    }
}
