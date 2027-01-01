//! Clap argument tree for the `corvid` CLI — slice 20j-A1.
//!
//! This module collects the per-command-group clap
//! `Subcommand` / `ValueEnum` definitions that previously lived
//! inline in `main.rs`. Each per-group submodule owns its own
//! arg tree so adding a new subcommand to `corvid jobs *` (or
//! any other group) only touches one focused file.
//!
//! Subsequent commits 20j-A1 #3 and #4 add `package`, `observe`,
//! and `eval` per-group submodules; the connector / auth /
//! approvals / contract / claim / abi / approver / capsule /
//! bench / trace / receipt / bundle / deploy / upgrade arg trees
//! follow as the dispatch tree is extracted.

pub mod abi;
pub mod app;
pub mod approvals;
pub mod approver;
pub mod auth;
pub mod bench;
pub mod beta;
pub mod bundle;
pub mod capsule;
pub mod claim;
pub mod connectors;
pub mod contract;
pub mod deploy;
pub mod generate;
pub(crate) mod help_groups;
pub mod jobs;
pub mod migrate;
pub mod observe;
pub mod ops;
pub mod package;
#[cfg(test)]
mod help_words;
#[cfg(test)]
mod reader_page_commands;
pub mod receipt;
pub mod release;
pub mod review_queue;
pub mod root;
pub mod schedule;
pub mod keys;
pub mod trace;
pub mod upgrade;

#[allow(unused_imports)]
pub use abi::*;
#[allow(unused_imports)]
pub use app::*;
#[allow(unused_imports)]
pub use approvals::*;
#[allow(unused_imports)]
pub use approver::*;
#[allow(unused_imports)]
pub use auth::*;
#[allow(unused_imports)]
pub use bench::*;
#[allow(unused_imports)]
pub use bundle::*;
#[allow(unused_imports)]
pub use capsule::*;
#[allow(unused_imports)]
pub use claim::*;
#[allow(unused_imports)]
pub use connectors::*;
#[allow(unused_imports)]
pub use contract::*;
#[allow(unused_imports)]
pub use deploy::*;
#[allow(unused_imports)]
pub use jobs::*;
#[allow(unused_imports)]
pub use migrate::*;
#[allow(unused_imports)]
pub use observe::*;
#[allow(unused_imports)]
pub use ops::*;
#[allow(unused_imports)]
pub use package::*;
#[allow(unused_imports)]
pub use receipt::*;
#[allow(unused_imports)]
pub use release::*;
#[allow(unused_imports)]
pub use review_queue::*;
#[allow(unused_imports)]
pub use root::*;
#[allow(unused_imports)]
pub use trace::*;
#[allow(unused_imports)]
pub use upgrade::*;
