//! `corvid migrate rekey` (encryption at rest K4b): after a rotation
//! declares `previous:`, seal every row still under the previous key again
//! under the current one and report how many, table by table, so the
//! author knows when `previous:` can go.

use anyhow::{Context, Result};
use corvid_vm::RekeyOutcome;
use std::path::Path;

pub(crate) fn cmd_migrate_rekey(program: &Path, dry_run: bool, batch: u32) -> Result<u8> {
    let source = std::fs::read_to_string(program).with_context(|| format!("cannot read `{}`", program.display()))?;
    let (ir, tables) = match corvid_driver::sealed_tables(&source, program) {
        Ok(found) => found,
        Err(diagnostics) => {
            eprint!("{}", corvid_driver::render_all_pretty(&diagnostics, program, &source));
            return Ok(1);
        }
    };
    if tables.is_empty() {
        println!("`{}` has no table with `Secret` columns; nothing is sealed", program.display());
        return Ok(0);
    }
    let runtime = corvid_runtime::Runtime::builder().build();
    let tokio = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
    let mut rotating = std::collections::BTreeSet::new();
    let mut pending = 0u64;
    for table in &tables {
        let outcome = tokio
            .block_on(corvid_vm::rekey_table(&ir, &runtime, table, batch, dry_run))
            .map_err(|reason| anyhow::anyhow!("{reason}"))?;
        let database = &table.database.name;
        match outcome {
            RekeyOutcome::NoPreviousKey => println!("table `{}`: database `{database}` declares no `previous:` key", table.name),
            RekeyOutcome::Pending(count) => {
                rotating.insert(database.clone());
                pending += count;
                println!("table `{}`: {count} {} under the previous key", table.name, rows(count));
            }
            RekeyOutcome::Done { sealed_again, changed_meanwhile } => {
                rotating.insert(database.clone());
                let meanwhile = match changed_meanwhile {
                    0 => String::new(),
                    n => format!(", and {n} {} saved by another writer meanwhile", rows(n)),
                };
                println!("table `{}`: {sealed_again} {} sealed again under the current key{meanwhile}", table.name, rows(sealed_again));
            }
        }
    }
    for database in &rotating {
        if dry_run {
            continue;
        }
        println!("every row of database `{database}` is under its current key; its `previous:` key can be removed");
    }
    if dry_run && !rotating.is_empty() {
        println!("{pending} {} in all; run without `--dry-run` to seal them again", rows(pending));
    }
    Ok(0)
}

fn rows(count: u64) -> &'static str {
    if count == 1 { "row" } else { "rows" }
}
