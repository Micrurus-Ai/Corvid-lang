//! Keeping what an approved request answered, and reading it back for
//! the reviewer or the person who asked. The store and the rules are the
//! runtime's (`corvid_runtime::approved_results`,
//! `corvid_runtime::approval_decisions`), shared with a built server.

pub(super) use corvid_runtime::approved_results::ApprovedResults;
