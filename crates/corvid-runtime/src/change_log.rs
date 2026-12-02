//! The table rows an action's run changed (agent activity AA-2), so a
//! reversible change can be undone exactly.
//!
//! A run whose action is reversible carries a [`ChangeLog`] on its
//! `Runtime`, as a watched run carries its progress. Every committed table
//! write passes [`crate::Runtime`]'s one write point, which records the
//! change here: which row, what it was before (nothing for an insert), and
//! the revision the change left it at. Undo reads that back: each row must
//! still be at that revision, or a newer edit exists and is kept.

use std::sync::Mutex;

use serde::{Deserialize, Serialize};

/// What a write did to its row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChangeKind {
    Inserted,
    Saved,
    Deleted,
}

/// One row a run changed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RowChange {
    pub database: String,
    pub table: String,
    /// The row's key, as the table's key columns in JSON.
    pub key: serde_json::Value,
    pub kind: ChangeKind,
    /// The row as it was before the change, with its revision; `None` for a
    /// row the change inserted.
    pub before: Option<serde_json::Value>,
    /// The revision the change left the row at. For a deleted row, the
    /// revision it held when it was deleted.
    pub after: i64,
}

/// The rows one run changed, in the order it changed them.
#[derive(Debug, Default)]
pub struct ChangeLog {
    changes: Mutex<Vec<RowChange>>,
    /// Why the run's change cannot be undone, when it wrote something undo
    /// cannot restore, such as a table with `Secret` columns.
    unrestorable: Mutex<Option<String>>,
}

impl ChangeLog {
    pub fn new() -> std::sync::Arc<Self> {
        std::sync::Arc::new(Self::default())
    }

    /// The run wrote something undo cannot restore: its change is not
    /// offered for undo.
    pub fn mark_unrestorable(&self, reason: String) {
        self.unrestorable.lock().unwrap().get_or_insert(reason);
    }

    /// Why the change cannot be undone, if it cannot.
    pub fn unrestorable(&self) -> Option<String> {
        self.unrestorable.lock().unwrap().clone()
    }

    pub fn record(&self, change: RowChange) {
        self.changes.lock().unwrap().push(change);
    }

    /// Every change, in order. A row changed twice appears twice; undo
    /// restores the first change's `before` once the last change's `after`
    /// still holds.
    pub fn changes(&self) -> Vec<RowChange> {
        self.changes.lock().unwrap().clone()
    }

    /// Each row the run changed, once: the state before its first change,
    /// and the revision after its last. This is what undo checks and
    /// restores.
    pub fn net_changes(&self) -> Vec<RowChange> {
        let mut net: Vec<RowChange> = Vec::new();
        for change in self.changes() {
            match net.iter_mut().find(|seen| seen.database == change.database && seen.table == change.table && seen.key == change.key) {
                Some(seen) => {
                    seen.after = change.after;
                    // A row inserted then deleted leaves nothing to undo;
                    // otherwise the first `before` is the state to restore.
                    seen.kind = match (seen.kind, change.kind) {
                        (ChangeKind::Inserted, ChangeKind::Deleted) => ChangeKind::Deleted,
                        (ChangeKind::Inserted, _) => ChangeKind::Inserted,
                        (_, latest) => latest,
                    };
                }
                None => net.push(change),
            }
        }
        net.retain(|change| !(change.kind == ChangeKind::Deleted && change.before.is_none()));
        net
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn change(key: i64, kind: ChangeKind, before: Option<serde_json::Value>, after: i64) -> RowChange {
        RowChange { database: "board".into(), table: "Card".into(), key: json!([key]), kind, before, after }
    }

    #[test]
    fn a_row_changed_twice_is_undone_to_its_first_state() {
        let log = ChangeLog::new();
        log.record(change(7, ChangeKind::Saved, Some(json!({"id": 7, "column": "Todo", "revision": 3})), 4));
        log.record(change(7, ChangeKind::Saved, Some(json!({"id": 7, "column": "Doing", "revision": 4})), 5));
        let net = log.net_changes();
        assert_eq!(net.len(), 1);
        assert_eq!(net[0].before, Some(json!({"id": 7, "column": "Todo", "revision": 3})));
        assert_eq!(net[0].after, 5);
    }

    #[test]
    fn an_inserted_row_is_removed_and_one_inserted_then_deleted_leaves_nothing() {
        let log = ChangeLog::new();
        log.record(change(8, ChangeKind::Inserted, None, 1));
        log.record(change(9, ChangeKind::Inserted, None, 1));
        log.record(change(9, ChangeKind::Deleted, Some(json!({"id": 9, "revision": 1})), 1));
        let net = log.net_changes();
        assert_eq!(net.len(), 1);
        assert_eq!((net[0].kind, &net[0].key), (ChangeKind::Inserted, &json!([8])));
    }
}
