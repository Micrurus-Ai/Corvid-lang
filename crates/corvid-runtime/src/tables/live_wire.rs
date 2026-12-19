//! The frames a live subscriber receives, as the `corvid.live.v1` and
//! `v2` WebSocket subprotocols carry them: one definition for `corvid
//! serve` and a built server's route runner
//! (`docs/proposals/live-routes-in-a-built-server.md`).

use super::{LiveChange, LiveChangeKind, LiveRow};
use serde::Serialize;
use serde_json::Value;

#[derive(Clone, Serialize)]
pub struct Row {
    #[serde(serialize_with = "decimal_revision")]
    pub revision: u64,
    /// Row already encoded with the contract's public JSON mapping.
    pub row: Value,
}

fn decimal_revision<S: serde::Serializer>(value: &u64, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.collect_str(value)
}

#[derive(Clone, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Change {
    Added {
        index: usize,
        #[serde(flatten)]
        row: Row,
    },
    Updated {
        index: usize,
        #[serde(flatten)]
        row: Row,
    },
    Removed {
        #[serde(flatten)]
        row: Row,
    },
}

#[derive(Clone, Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Delivery {
    Snapshot {
        rows: Vec<Row>,
    },
    Change {
        #[serde(flatten)]
        change: Change,
    },
}

fn wire_row(revision: i64, row: serde_json::Value) -> Option<Row> {
    Some(Row { revision: revision.try_into().ok()?, row })
}

/// The frame that carries a subscriber to `rows`; `None` for a row whose
/// revision the wire cannot carry.
pub fn snapshot(rows: &[LiveRow]) -> Option<Delivery> {
    Some(Delivery::Snapshot {
        rows: rows
            .iter()
            .map(|r| wire_row(r.revision, r.row.clone()))
            .collect::<Option<_>>()?,
    })
}

/// The frame that carries one change; `None` for a change the wire
/// cannot carry.
pub fn change_frame(change: LiveChange) -> Option<Delivery> {
    let row = wire_row(change.revision, change.row)?;
    let index = change.index;
    let change = match change.kind {
        LiveChangeKind::Added => Change::Added {
            row,
            index: index?,
        },
        LiveChangeKind::Updated => Change::Updated {
            row,
            index: index?,
        },
        LiveChangeKind::Removed => Change::Removed { row },
    };
    Some(Delivery::Change { change })
}
