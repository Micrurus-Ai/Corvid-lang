//! Which Python a program's calls run on, as the `corvid.toml` it runs with
//! declares it (`[python] library`). The interpreter and a built program
//! read the same line from the same file the model catalog is read from:
//! `CORVID_CONFIG`, then the runner's own file (a built program's
//! `corvid.toml` beside it), then the nearest one above the program.
//!
//! - `"found"`, or no line: the first Python 3 found where the program
//!   starts, as `corvid run` has always looked it up. `corvid build`
//!   refuses a program with no line, so a built program always has one.
//! - A path: that library and no other. A relative path is read from the
//!   folder the `corvid.toml` is in. One that does not open refuses the
//!   start, naming it.
//!
//! `CORVID_PYTHON_LIBRARY`, set where the program runs, overrides either:
//! the deployment's own choice, written down at the deployment.

use std::path::{Path, PathBuf};

/// The `corvid.toml` a runtime reads: the one `CORVID_CONFIG` names, else
/// `file` (a built program's own), else the nearest above `root`. The same
/// order the model catalog is read in.
pub(crate) fn config_file(configured: Option<PathBuf>, file: Option<&Path>, root: Option<&Path>) -> Option<PathBuf> {
    if let Some(configured) = configured {
        return Some(configured);
    }
    if let Some(file) = file {
        return Some(file.to_path_buf());
    }
    root?.ancestors().map(|dir| dir.join("corvid.toml")).find(|candidate| candidate.exists())
}

/// The library `[python] library` names in `config`: `None` for `"found"`,
/// no line, or no file, and the reason when the line cannot be used. A file
/// that cannot be read as TOML is the model catalog's refusal to report,
/// which stops the program before any Python runs.
pub(crate) fn declared_in(config: Option<&Path>) -> Result<Option<PathBuf>, String> {
    let Some(config) = config else { return Ok(None) };
    let Ok(body) = std::fs::read_to_string(config) else { return Ok(None) };
    let Ok(value) = toml::from_str::<toml::Value>(&body) else { return Ok(None) };
    let declared = match value.get("python").and_then(|python| python.get("library")) {
        None => return Ok(None),
        Some(line) => line.as_str().ok_or_else(|| {
            format!("`[python] library` in `{}` must be text: `\"found\"`, or the path of a Python shared library", config.display())
        })?,
    };
    match corvid_types::declared_python_library(Some(declared))? {
        corvid_types::PythonLibrary::Found => Ok(None),
        corvid_types::PythonLibrary::Path(path) if path.is_relative() => {
            Ok(Some(config.parent().map_or_else(|| path.clone(), |folder| folder.join(&path))))
        }
        corvid_types::PythonLibrary::Path(path) => Ok(Some(path)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn written(toml: &str) -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("corvid.toml");
        std::fs::write(&file, toml).unwrap();
        (dir, file)
    }

    #[test]
    fn found_or_no_line_looks_python_up_and_a_path_names_one() {
        let (_dir, found) = written("[python]\nlibrary = \"found\"\n");
        assert_eq!(declared_in(Some(&found)), Ok(None));
        let (_dir, none) = written("[llm]\n");
        assert_eq!(declared_in(Some(&none)), Ok(None));
        assert_eq!(declared_in(None), Ok(None));
        let absolute = if cfg!(windows) { "C:/Python312/python3.dll" } else { "/opt/python3.12/lib/libpython3.12.so.1.0" };
        let (_dir, named) = written(&format!("[python]\nlibrary = \"{absolute}\"\n"));
        assert_eq!(declared_in(Some(&named)), Ok(Some(PathBuf::from(absolute))));
    }

    /// A relative path is read from the folder `corvid.toml` is in: for a
    /// built program, the folder beside its binary.
    #[test]
    fn a_relative_path_is_read_from_the_folder_of_corvid_toml() {
        let (dir, file) = written("[python]\nlibrary = \"python/libpython3.12.so.1.0\"\n");
        assert_eq!(declared_in(Some(&file)), Ok(Some(dir.path().join("python/libpython3.12.so.1.0"))));
    }

    #[test]
    fn an_empty_or_non_text_line_is_refused_by_name() {
        let (_dir, empty) = written("[python]\nlibrary = \"\"\n");
        assert!(declared_in(Some(&empty)).unwrap_err().starts_with("`[python] library = \"\"` names no Python"));
        let (_dir, number) = written("[python]\nlibrary = 3\n");
        assert!(declared_in(Some(&number)).unwrap_err().contains("must be text"));
    }

    #[test]
    fn the_file_is_found_in_the_model_catalogs_order() {
        let (dir, file) = written("[python]\nlibrary = \"found\"\n");
        let nested = dir.path().join("src").join("deep");
        std::fs::create_dir_all(&nested).unwrap();
        assert_eq!(config_file(None, None, Some(&nested)), Some(file.clone()));
        let own = dir.path().join("bin").join("corvid.toml");
        assert_eq!(config_file(None, Some(&own), Some(&nested)), Some(own.clone()));
        let named = dir.path().join("named.toml");
        assert_eq!(config_file(Some(named.clone()), Some(&own), Some(&nested)), Some(named));
    }
}
