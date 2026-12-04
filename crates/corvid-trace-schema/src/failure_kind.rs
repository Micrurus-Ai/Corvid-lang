//! What kind of outage a `try ... else failure -> ...` caught.
//!
//! One list, read by every layer: the checker types the built-in
//! `FailureKind` enum from it (through `corvid_ast::FailureKind`), the
//! runtime classifies each outage into one of its kinds (an outage is
//! exactly a failure that has a kind), and a trace records the kind by its
//! name so a replay takes the same branch.

use serde::{Deserialize, Serialize};

/// The kinds of outage a fallback can tell apart. The order is the
/// variant order of the built-in `FailureKind` enum, so a value's index
/// is its variant index.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FailureKind {
    /// A tool or connector operation failed.
    Tool,
    /// A model call failed.
    Model,
    /// A table or database operation failed.
    Database,
    /// A `timeout` expired.
    Timeout,
    /// An answer or reply did not fit its declared type.
    Unusable,
}

impl FailureKind {
    /// Every kind, in variant order.
    pub const ALL: [FailureKind; 5] = [Self::Tool, Self::Model, Self::Database, Self::Timeout, Self::Unusable];

    /// The variant's name, as a program writes it and a trace records it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Tool => "Tool",
            Self::Model => "Model",
            Self::Database => "Database",
            Self::Timeout => "Timeout",
            Self::Unusable => "Unusable",
        }
    }

    /// The kind a variant name names, if it names one.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }

    /// The variant index of this kind in the built-in enum.
    pub fn index(self) -> usize {
        Self::ALL.iter().position(|kind| *kind == self).expect("every kind is in ALL")
    }
}

#[cfg(test)]
mod tests {
    use super::FailureKind;

    #[test]
    fn every_kind_reads_back_from_its_name_and_index() {
        for (index, kind) in FailureKind::ALL.into_iter().enumerate() {
            assert_eq!(FailureKind::from_name(kind.name()), Some(kind));
            assert_eq!(kind.index(), index);
        }
        assert_eq!(FailureKind::from_name("Outage"), None);
    }
}
