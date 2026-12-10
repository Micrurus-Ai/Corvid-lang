//! The start-time check that every table the program declares is in its
//! database. A table is created by a migration, so a program started
//! before its migrations were applied used to listen, and answer the
//! first request that touched a table with a failure. It refuses to start
//! instead, naming each table and the commands that create it.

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
    match refusal(&found.missing) {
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

#[cfg(test)]
mod tests {
    use super::refusal;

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
