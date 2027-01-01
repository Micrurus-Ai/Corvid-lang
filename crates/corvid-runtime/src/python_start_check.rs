//! The Python start check: before a program that calls Python does any
//! work, it checks that this machine has what those calls need, and
//! refuses to start, naming what is missing and what to do, instead of
//! failing at the first call. The steps, in order, stopping at the first
//! that fails:
//!
//! 1. each project file is there, unchanged when a build recorded its
//!    checksum. This needs no Python, so it comes first: a changed file
//!    is refused at once, before Python's library is opened;
//! 2. Python's shared library opens;
//! 3. the plugin is found and speaks this runtime's version;
//! 4. each installed module the program imports, and each module a
//!    project file imports at its top level, can be found. The plugin's
//!    `check` request answers this without running any module's code.
//!
//! Steps 2 and 3 use the words a call would use, from [`python_plugin`].

use serde_json::{json, Value};

use crate::errors::RuntimeError;
use crate::python_calls::PythonCallSpec;
use crate::python_plugin;

/// Runs the check over `calls`. See the module's documentation.
pub(crate) fn start_check<'a>(calls: impl IntoIterator<Item = &'a PythonCallSpec>) -> Result<(), RuntimeError> {
    let mut modules = std::collections::BTreeSet::new();
    let mut files = std::collections::BTreeMap::new();
    for call in calls {
        match &call.file {
            Some(file) => {
                files.insert(file.path.as_path(), file);
            }
            None => {
                modules.insert(call.module.as_str());
            }
        }
    }
    if modules.is_empty() && files.is_empty() {
        return Ok(());
    }
    crate::python_calls::check_project_files(files.values().copied())?;
    let library = python_plugin::open()?;
    let request = json!({
        "op": "check",
        "modules": modules,
        "files": files.keys().map(|path| path.to_string_lossy()).collect::<Vec<_>>(),
    });
    let answer = match python_plugin::request(&request)? {
        Ok(answer) => answer,
        Err(error) => {
            return Err(RuntimeError::PythonFailed { module: error.module, function: error.function, traceback: error.traceback })
        }
    };
    let bundled = library.as_deref().is_some_and(python_plugin::is_bundled);
    match what_is_missing(&answer, library.as_deref(), bundled) {
        Some(reason) => Err(refused(reason)),
        None => Ok(()),
    }
}

fn refused(reason: String) -> RuntimeError {
    RuntimeError::PythonUnavailable { reason }
}

/// The refusal the plugin's answer to `check` stands for, or `None` when
/// nothing is missing. `library` is the Python library the runtime opened,
/// and `bundled` says it is the standalone Python `[python] bundle` placed
/// beside a built program, which has only the standard library for now.
fn what_is_missing(answer: &Value, library: Option<&std::path::Path>, bundled: bool) -> Option<String> {
    let text = |value: &Value, key: &str| value.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
    let version = text(&answer["python"], "version");
    let mut problems: Vec<String> = Vec::new();
    // What is said of a file of the project, a sentence of its own.
    let mut of_a_file: Vec<String> = Vec::new();
    let mut to_install: Vec<String> = Vec::new();
    for missing in answer["missing"].as_array().into_iter().flatten() {
        let module = text(missing, "module");
        let imported_by = missing.get("imported_by").and_then(Value::as_str);
        if let Some(sentence) = missing.get("beside").and_then(Value::as_str) {
            of_a_file.push(sentence.to_string());
            continue;
        }
        problems.push(match imported_by {
            Some(file) => format!("no module `{module}`, which `{file}` imports"),
            None => format!("no module `{module}`, which the program imports"),
        });
        let root = module.split('.').next().unwrap_or(&module).to_string();
        if !to_install.contains(&root) {
            to_install.push(root);
        }
    }
    for unreadable in answer["unreadable"].as_array().into_iter().flatten() {
        of_a_file.push(format!("`{}` cannot be read as Python: {}", text(unreadable, "file"), text(unreadable, "problem")));
    }
    if problems.is_empty() && of_a_file.is_empty() {
        return None;
    }
    let which = match library {
        Some(library) => format!("{version}, {}", library.display()),
        None => version.clone(),
    };
    if problems.is_empty() {
        return Some(format!("this program calls Python ({which}), and one of its files cannot be used: {}", of_a_file.join("; ")));
    }
    let mut reason = format!("this program calls Python, and the Python it uses ({which}) has {}", problems.join("; "));
    for sentence in &of_a_file {
        reason.push_str(&format!("; and {sentence}"));
    }
    if !to_install.is_empty() && bundled {
        reason.push_str(
            ". The Python bundled with this program has only Python's standard library for now; installing the \
             program's locked packages into it is planned. Until then, use `library = \"found\"` or `library = \"<path>\"` \
             under `[python]` in `corvid.toml` for a Python that has them installed",
        );
    } else if !to_install.is_empty() {
        let minor = version.split('.').take(2).collect::<Vec<_>>().join(".");
        let python = if cfg!(windows) { format!("py -{minor}") } else { format!("python{minor}") };
        reason.push_str(&format!(
            ". Install {} for that Python, for example: `{python} -m pip install {}`. A package's name can differ from its \
             module's",
            if to_install.len() == 1 { "it" } else { "them" },
            to_install.join(" ")
        ));
    } else {
        reason.push('.');
    }
    Some(reason)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_module_is_named_with_what_imports_it_and_how_to_install_it() {
        let answer = json!({
            "python": {"version": "3.12.3"},
            "missing": [
                {"module": "numpy", "imported_by": "python/forecast.py"},
                {"module": "yaml", "imported_by": null},
            ],
        });
        let reason = what_is_missing(&answer, Some(std::path::Path::new("/usr/lib/libpython3.12.so.1.0")), false).unwrap();
        assert!(reason.starts_with("this program calls Python, and the Python it uses (3.12.3, /usr/lib/libpython3.12.so.1.0) has "), "{reason}");
        assert!(reason.contains("no module `numpy`, which `python/forecast.py` imports"), "{reason}");
        assert!(reason.contains("no module `yaml`, which the program imports"), "{reason}");
        let python = if cfg!(windows) { "py -3.12" } else { "python3.12" };
        assert!(reason.contains(&format!("`{python} -m pip install numpy yaml`")), "{reason}");
    }

    /// A bundled Python is not told to `pip install`: it has only the
    /// standard library until locked packages can be installed into it.
    #[test]
    fn a_module_missing_from_a_bundled_python_names_the_narrowing_not_pip() {
        let answer = json!({"python": {"version": "3.12.8"}, "missing": [{"module": "numpy", "imported_by": "python/forecast.py"}]});
        let library = std::path::Path::new("/srv/bakery/python-3.12.8/lib/libpython3.12.so.1.0");
        let reason = what_is_missing(&answer, Some(library), true).unwrap();
        assert!(reason.contains("no module `numpy`, which `python/forecast.py` imports"), "{reason}");
        assert!(reason.contains("The Python bundled with this program has only Python's standard library for now"), "{reason}");
        assert!(reason.contains("`library = \"found\"`") && !reason.contains("pip install"), "{reason}");
    }

    #[test]
    fn nothing_missing_is_no_refusal() {
        assert_eq!(what_is_missing(&json!({"python": {"version": "3.12.3"}, "missing": [], "unreadable": []}), None, false), None);
    }

    #[test]
    fn a_file_beside_a_project_file_is_named_in_the_loaders_own_words() {
        let sentence = "forecast.py imports `helpers`, a file beside it. Put both in one file, or install them as a package.";
        let answer = json!({"python": {"version": "3.12.3"}, "missing": [{"module": "helpers", "imported_by": "forecast.py", "beside": sentence}]});
        let reason = what_is_missing(&answer, None, false).unwrap();
        assert!(reason.contains(sentence) && !reason.contains("pip install"), "{reason}");
    }

    /// A file that does not parse was told "the Python it uses has `x.py`
    /// cannot be read as Python".
    #[test]
    fn a_file_that_does_not_parse_is_told_in_a_whole_sentence() {
        let answer = json!({"python": {"version": "3.12.3"}, "unreadable": [{"file": "python/shop.py", "problem": "SyntaxError: invalid syntax (shop.py, line 22)"}]});
        assert_eq!(
            what_is_missing(&answer, None, false).unwrap(),
            "this program calls Python (3.12.3), and one of its files cannot be used: `python/shop.py` cannot be read as Python: SyntaxError: invalid syntax (shop.py, line 22)"
        );
    }
}
