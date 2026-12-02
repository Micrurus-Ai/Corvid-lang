//! Which auth and approval store a `corvid auth` or `corvid approvals`
//! command acts on (operator role grants OG-3,
//! `docs/proposals/operator-role-grants.md`).
//!
//! A path the operator names wins. Otherwise the store is the one
//! `corvid serve` keeps in its data directory (`CORVID_SERVE_DATA_DIR`),
//! through the same path functions serve uses. With neither, the command
//! refuses: it never reads or writes a default file serve would not open,
//! where an approval queue looks empty and a key issued there is never
//! seen.

use std::path::{Path, PathBuf};

use anyhow::{anyhow, bail, Result};

/// The store a command needs.
#[derive(Debug, Clone, Copy)]
pub enum Store {
    /// Actors, sessions, roles and API keys: `--auth-state`.
    Auth,
    /// The approval queue and its audit: `--approvals-state`.
    Approvals,
}

impl Store {
    fn flag(self) -> &'static str {
        match self {
            Store::Auth => "--auth-state",
            Store::Approvals => "--approvals-state",
        }
    }

    fn in_dir(self, dir: &Path) -> PathBuf {
        match self {
            Store::Auth => crate::serve_auth::context::auth_store_in(dir),
            Store::Approvals => crate::serve_cmd::approval_store_in(dir),
        }
    }
}

/// The serve data directory: `explicit`, else `CORVID_SERVE_DATA_DIR`, or
/// `None` when neither names one.
pub fn serve_data_dir(explicit: Option<&Path>) -> Result<Option<PathBuf>> {
    if let Some(dir) = explicit {
        return Ok(Some(dir.to_path_buf()));
    }
    crate::serve_cmd::serve_data_dir().map_err(|error| anyhow!(error))
}

/// The file `store` lives in: `explicit` when named, else its file in the
/// serve data directory. Refuses when neither is named.
pub fn store_path(explicit: Option<&Path>, store: Store) -> Result<PathBuf> {
    if let Some(path) = explicit {
        return Ok(path.to_path_buf());
    }
    match serve_data_dir(None)? {
        Some(dir) => Ok(store.in_dir(&dir)),
        None => bail!(
            "name the store with `{} <file>`, or set `CORVID_SERVE_DATA_DIR` to the data directory `corvid serve` uses",
            store.flag()
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_named_file_wins_and_the_serve_directory_names_the_rest() {
        let named = Path::new("custom/approvals.db");
        assert_eq!(store_path(Some(named), Store::Approvals).unwrap(), named);
        let dir = Path::new("data");
        assert_eq!(Store::Auth.in_dir(dir), crate::serve_auth::context::auth_store_in(dir));
        assert_eq!(Store::Approvals.in_dir(dir), dir.join("approvals.sqlite"));
    }
}
