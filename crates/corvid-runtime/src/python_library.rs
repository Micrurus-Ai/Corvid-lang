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
//! - `bundle = "<version>"`: in a built program, the standalone Python
//!   `corvid build` placed beside it ([`crate::python_bundle`]), with its
//!   home set to the bundle. The interpreter keeps the developer's own
//!   Python, where their packages are installed, and looks it up as for
//!   `"found"`.
//!
//! `CORVID_PYTHON_LIBRARY`, set where the program runs, overrides any of
//! these: the deployment's own choice, written down at the deployment.

use std::path::{Path, PathBuf};

use crate::errors::RuntimeError;
use crate::python_bundle::DeclaredPython;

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

/// The Python `[python] library` or `[python] bundle` names in `config`:
/// `None` for `"found"`, no line, or no file, and the reason when a line
/// cannot be used. `built_program` is the folder of the built binary that
/// runs, `None` on the interpreter: a bundle is opened beside the binary,
/// and the interpreter keeps the developer's own Python. A file that cannot
/// be read as TOML is the model catalog's refusal to report, which stops
/// the program before any Python runs.
pub(crate) fn declared_in(config: Option<&Path>, built_program: Option<&Path>) -> Result<Option<DeclaredPython>, String> {
    let Some(config) = config else { return Ok(None) };
    let Ok(body) = std::fs::read_to_string(config) else { return Ok(None) };
    let Ok(value) = toml::from_str::<toml::Value>(&body) else { return Ok(None) };
    let python = value.get("python");
    let line = |key: &str, what: &str| -> Result<Option<String>, String> {
        match python.and_then(|python| python.get(key)) {
            None => Ok(None),
            Some(line) => line
                .as_str()
                .map(|text| Some(text.to_string()))
                .ok_or_else(|| format!("`[python] {key}` in `{}` must be text: {what}", config.display())),
        }
    };
    let library = line("library", "`\"found\"`, or the path of a Python shared library")?;
    let bundle = line("bundle", "a Python version, such as `\"3.12.8\"`")?;
    if library.is_none() && bundle.is_none() {
        return Ok(None);
    }
    match corvid_types::declared_python_library(library.as_deref(), bundle.as_deref())? {
        corvid_types::PythonLibrary::Found => Ok(None),
        corvid_types::PythonLibrary::Path(path) => {
            let library = if path.is_relative() { config.parent().map_or_else(|| path.clone(), |folder| folder.join(&path)) } else { path };
            Ok(Some(DeclaredPython { library, home: None }))
        }
        corvid_types::PythonLibrary::Bundled(version) => Ok(built_program.map(|binary_dir| DeclaredPython::bundled(binary_dir, &version))),
    }
}

/// Hands the declared Python to the plugin loader, before anything opens
/// Python, or refuses with why the line cannot be used.
pub(crate) fn hand_over(library: &Result<Option<DeclaredPython>, String>) -> Result<(), RuntimeError> {
    match library {
        Err(reason) => Err(RuntimeError::PythonUnavailable { reason: reason.clone() }),
        Ok(None) => Ok(()),
        #[cfg(feature = "python")]
        Ok(Some(declared)) => {
            crate::python_plugin::declare_library(declared.clone());
            Ok(())
        }
        #[cfg(not(feature = "python"))]
        Ok(Some(_)) => Ok(()),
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

    /// The library a line names, on the interpreter.
    fn library_in(config: Option<&Path>) -> Result<Option<PathBuf>, String> {
        declared_in(config, None).map(|declared| declared.map(|declared| declared.library))
    }

    #[test]
    fn found_or_no_line_looks_python_up_and_a_path_names_one() {
        let (_dir, found) = written("[python]\nlibrary = \"found\"\n");
        assert_eq!(library_in(Some(&found)), Ok(None));
        let (_dir, none) = written("[llm]\n");
        assert_eq!(library_in(Some(&none)), Ok(None));
        assert_eq!(library_in(None), Ok(None));
        let absolute = if cfg!(windows) { "C:/Python312/python3.dll" } else { "/opt/python3.12/lib/libpython3.12.so.1.0" };
        let (_dir, named) = written(&format!("[python]\nlibrary = \"{absolute}\"\n"));
        assert_eq!(declared_in(Some(&named), None), Ok(Some(DeclaredPython { library: PathBuf::from(absolute), home: None })));
    }

    /// A relative path is read from the folder `corvid.toml` is in: for a
    /// built program, the folder beside its binary.
    #[test]
    fn a_relative_path_is_read_from_the_folder_of_corvid_toml() {
        let (dir, file) = written("[python]\nlibrary = \"python/libpython3.12.so.1.0\"\n");
        assert_eq!(library_in(Some(&file)), Ok(Some(dir.path().join("python/libpython3.12.so.1.0"))));
    }

    #[test]
    fn an_empty_or_non_text_line_is_refused_by_name() {
        let (_dir, empty) = written("[python]\nlibrary = \"\"\n");
        assert!(library_in(Some(&empty)).unwrap_err().starts_with("`[python] library = \"\"` names no Python"));
        let (_dir, number) = written("[python]\nlibrary = 3\n");
        assert!(library_in(Some(&number)).unwrap_err().contains("must be text"));
        let (_dir, number) = written("[python]\nbundle = 3.12\n");
        assert!(library_in(Some(&number)).unwrap_err().contains("`[python] bundle`"));
    }

    /// A built program opens the bundle beside its binary, with the bundle
    /// as Python's home; the interpreter keeps the developer's own Python.
    #[test]
    fn a_bundle_is_opened_beside_a_built_program_and_never_by_the_interpreter() {
        let (dir, file) = written("[python]\nbundle = \"3.12.8\"\n");
        let bin = dir.path().join("bin");
        let built = declared_in(Some(&file), Some(&bin)).unwrap().expect("a built program opens the bundle");
        assert_eq!(built, DeclaredPython::bundled(&bin, "3.12.8"));
        assert_eq!(built.home, Some(dir.path().join("python-3.12.8")));
        assert_eq!(declared_in(Some(&file), None), Ok(None), "the interpreter looks its Python up");
        let (_dir, both) = written("[python]\nbundle = \"3.12.8\"\nlibrary = \"found\"\n");
        assert!(declared_in(Some(&both), Some(&bin)).unwrap_err().contains("declares both"));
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
