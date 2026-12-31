//! A function imported from one of the project's own Python files whose
//! name is nowhere in that file: a misspelt name, seen at `corvid check`
//! and not at the first call.
//!
//! The file is read as text and never run, and Python can make a name
//! while it runs, so this says only what the text is enough for. A name
//! that appears anywhere in the file, in a comment even, is taken to be
//! there, and a file that makes names while it runs is not judged. A
//! correct program is never warned.

use super::python_files::own_file;
use crate::diagnostic::Diagnostic;
use corvid_ast::spelling::nearest_name;
use corvid_ast::{Decl, File, ImportSource};
use corvid_resolve::ModuleResolution;
use corvid_types::TypeWarningKind;
use std::path::Path;

/// One warning for each such function of the program and its modules, at
/// the function's name in the import.
pub(super) fn not_in_their_file(file: &File, source_path: Option<&Path>, modules: Option<&ModuleResolution>) -> Vec<Diagnostic> {
    let mut out = in_one_file(file, source_path, source_path);
    let mut loaded = modules.map(|modules| modules.all_modules.values().collect::<Vec<_>>()).unwrap_or_default();
    loaded.sort_by(|a, b| a.path.cmp(&b.path));
    for module in loaded {
        out.extend(in_one_file(&module.file, Some(&module.path), source_path).into_iter().map(|diagnostic| Diagnostic {
            origin: Some((module.path.clone(), module.source.clone())),
            ..diagnostic
        }));
    }
    out
}

fn in_one_file(file: &File, importing_file: Option<&Path>, source_path: Option<&Path>) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    for decl in &file.decls {
        let Decl::Import(import) = decl else { continue };
        if import.source != ImportSource::Python || import.python_functions.is_empty() {
            continue;
        }
        let Some((path, shown)) = own_file(importing_file, &import.module, source_path) else { continue };
        let Ok(text) = std::fs::read_to_string(&path) else { continue };
        if makes_names_while_it_runs(&text) {
            continue;
        }
        for function in import.python_functions.iter().filter(|function| !words(&text).any(|word| word == function.name.name)) {
            let warning = TypeWarningKind::PythonFunctionNotInFile {
                function: function.name.name.clone(),
                file: shown.clone(),
                nearest: nearest_name(&function.name.name, functions_of(&text)),
            };
            out.push(Diagnostic { origin: None, span: function.name.span, message: warning.message(), hint: warning.hint(), code: warning.code() });
        }
    }
    out
}

/// Every name and word in `text`.
fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !(c.is_alphanumeric() || c == '_')).filter(|word| !word.is_empty())
}

/// Whether the file may hold names its text does not: it takes all of
/// another module's, or names something that makes one.
fn makes_names_while_it_runs(text: &str) -> bool {
    const MAKERS: &[&str] = &["__getattr__", "__dict__", "globals", "locals", "vars", "setattr", "exec", "eval", "modules"];
    words(text).any(|word| MAKERS.contains(&word)) || takes_all_of_a_module(text)
}

/// Whether an `import` in `text` takes everything, `from shapes import *`,
/// however Python lets it be laid out: with tabs, or with the star on a
/// line of its own after a `\`. The word followed by a star in a comment
/// counts too, and then the file is not judged.
fn takes_all_of_a_module(text: &str) -> bool {
    text.split("import").skip(1).any(|after| after.trim_start_matches(|c: char| c.is_whitespace() || c == '\\').starts_with('*'))
}

/// The functions `text` defines at its top level.
fn functions_of(text: &str) -> impl Iterator<Item = &str> {
    text.lines().filter_map(|line| line.strip_prefix("async ").unwrap_or(line).strip_prefix("def ")).filter_map(|rest| words(rest).next())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_that_makes_names_while_it_runs_is_not_judged() {
        for made in ["from shapes import *", "from shapes import \\\n    *", "from\tshapes\timport\t*", "from shapes import*", "globals()[name] = f", "def __getattr__(name):\n    return f", "setattr(module, name, f)"] {
            assert!(makes_names_while_it_runs(made), "{made}");
        }
        assert!(!makes_names_while_it_runs("from shapes import area\n\n\ndef twice(n):\n    return n * 2\n"));
    }

    #[test]
    fn the_functions_of_a_file_are_those_at_its_top_level() {
        let text = "class A:\n    def inside(self):\n        pass\n\n\ndef first(n): return n\n\n\nasync def second():\n    pass\n";
        assert_eq!(functions_of(text).collect::<Vec<_>>(), ["first", "second"]);
    }
}
