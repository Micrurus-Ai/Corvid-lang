//! The tables a live subscription watches, and which commits concern it:
//! one definition for `corvid serve` and a built server.

use super::{TableCommit, WrittenRows};
use corvid_ir::{IrFile, IrTable};

/// The tables a live query reads (J5): the one it delivers, whose written
/// rows can be re-checked alone, and any its condition reads through a
/// list or an inner query, a write to which can change which rows match
/// without writing them.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Watched {
    pub database: String,
    pub table: String,
    pub others: Vec<(String, String)>,
}

impl Watched {
    pub fn reads(database: &str, table: &str, c: &TableCommit) -> bool {
        c.database == database && (c.tables.is_empty() || c.tables.contains(table))
    }

    pub fn relevant(&self, c: &TableCommit) -> bool {
        Self::reads(&self.database, &self.table, c) || self.others.iter().any(|(d, t)| Self::reads(d, t, c))
    }

    pub fn touches_others(&self, c: &TableCommit) -> bool {
        self.others.iter().any(|(d, t)| Self::reads(d, t, c))
    }
}

/// What a live query watches: its delivered table, and every other table
/// [`corvid_ir::read_tables`] finds.
pub fn watched_tables(ir: &IrFile, handler: &str, delivered: &IrTable) -> Watched {
    let own = (delivered.database.name.clone(), delivered.name.clone());
    let mut others: Vec<(String, String)> = corvid_ir::read_tables(ir, handler)
        .into_iter()
        .map(|table| (table.database.name, table.name))
        .filter(|other| *other != own)
        .collect();
    others.sort();
    others.dedup();
    Watched { database: own.0, table: own.1, others }
}

/// The rows a batch of commits wrote to the delivered table, gathered one
/// commit at a time. A commit that touches another table the query reads,
/// or that does not name the delivered table's rows, leaves the batch
/// knowing only that the query must be read whole. A commit that concerns
/// neither changes nothing.
#[derive(Debug)]
pub struct WrittenBatch {
    written: WrittenRows,
    complete: bool,
}

impl Default for WrittenBatch {
    fn default() -> Self {
        Self { written: WrittenRows::default(), complete: true }
    }
}

impl WrittenBatch {
    pub fn add(&mut self, watched: &Watched, commit: &TableCommit) {
        if watched.touches_others(commit) {
            self.complete = false;
        }
        if Watched::reads(&watched.database, &watched.table, commit) {
            match commit.rows.get(&watched.table) {
                Some(rows) => self.written.merge(rows),
                None => self.complete = false,
            }
        }
    }

    /// The rows to re-check, or no rows when the query must be read whole.
    pub fn finish(self) -> WrittenRows {
        if self.complete {
            self.written
        } else {
            WrittenRows::default()
        }
    }
}
