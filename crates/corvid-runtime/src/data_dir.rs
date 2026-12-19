//! The directory a server keeps its sign-ins, approvals, held requests and
//! activity in, named by `CORVID_SERVE_DATA_DIR`. `corvid serve` and a
//! built server's handlers both find it here, so a directory that does not
//! exist yet is made by either, and the words for one that cannot be made
//! are the same.

use std::path::PathBuf;

/// The setting that names the directory.
pub const DATA_DIR_ENV: &str = "CORVID_SERVE_DATA_DIR";

/// Create and return the directory `CORVID_SERVE_DATA_DIR` names, with
/// any directories above it. `None` when it is unset or empty.
pub fn from_environment() -> Result<Option<PathBuf>, String> {
    named(std::env::var(DATA_DIR_ENV).ok().as_deref())
}

/// [`from_environment`] for a value already read.
pub fn named(value: Option<&str>) -> Result<Option<PathBuf>, String> {
    match value.map(str::trim).filter(|value| !value.is_empty()) {
        Some(value) => {
            let dir = PathBuf::from(value);
            std::fs::create_dir_all(&dir).map_err(|error| format!("could not create {DATA_DIR_ENV} `{}`: {error}", dir.display()))?;
            Ok(Some(dir))
        }
        None => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::named;

    #[test]
    fn a_directory_that_does_not_exist_is_made_with_those_above_it() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("state").join("server");
        let made = named(Some(&format!("  {}  ", dir.display()))).unwrap();
        assert_eq!(made.as_deref(), Some(dir.as_path()));
        assert!(dir.is_dir());
    }

    #[test]
    fn an_unset_or_empty_value_names_no_directory() {
        assert_eq!(named(None), Ok(None));
        assert_eq!(named(Some("   ")), Ok(None));
    }

    #[test]
    fn a_directory_that_cannot_be_made_says_which() {
        let root = tempfile::tempdir().unwrap();
        let file = root.path().join("a-file");
        std::fs::write(&file, "not a directory").unwrap();
        let error = named(Some(&file.join("state").display().to_string())).unwrap_err();
        assert!(error.starts_with("could not create CORVID_SERVE_DATA_DIR `"), "{error}");
        assert!(error.contains("a-file"), "{error}");
    }
}
