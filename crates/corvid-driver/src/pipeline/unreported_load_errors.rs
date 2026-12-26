//! What an imported module's own walk of its imports found wrong that the
//! program's walk did not already report.
//!
//! Each imported module is checked on its own, with its imports loaded
//! again from its file. A module whose load failed leaves its alias out,
//! and the check then leaves out the "unknown alias" error for it, because
//! the load error already says why. That holds only while the load error
//! is shown. The program's walk shows its own; a load error that only the
//! module's walk met is shown here, so a call through an alias whose
//! module did not load is never typed as unknown with nothing said.

use std::collections::BTreeSet;
use std::path::PathBuf;

use crate::diagnostic::Diagnostic;
use crate::modules::ModuleLoadError;

use super::module_load_error_diagnostics;

/// The diagnostics of each error in `module_walk` that `program_walk` did
/// not report, shown in the module's file when they name no file of
/// their own.
pub(super) fn unreported_load_errors(
    program_walk: &[ModuleLoadError],
    module_walk: Vec<ModuleLoadError>,
    module: &(PathBuf, std::sync::Arc<String>),
) -> Vec<Diagnostic> {
    module_walk
        .into_iter()
        .filter(|error| !program_walk.iter().any(|reported| same_failure(reported, error)))
        .flat_map(module_load_error_diagnostics)
        .map(|diagnostic| match diagnostic.origin {
            Some(_) => diagnostic,
            None => Diagnostic { origin: Some(module.clone()), ..diagnostic },
        })
        .collect()
}

/// Whether two load errors say the same thing. A cycle is the same cycle
/// whichever of its files the walk started from; every other error is the
/// same when it reads the same.
fn same_failure(a: &ModuleLoadError, b: &ModuleLoadError) -> bool {
    match (a, b) {
        (ModuleLoadError::Cycle { cycle: a }, ModuleLoadError::Cycle { cycle: b }) => {
            a.iter().collect::<BTreeSet<_>>() == b.iter().collect::<BTreeSet<_>>()
        }
        (ModuleLoadError::Cycle { .. }, _) | (_, ModuleLoadError::Cycle { .. }) => false,
        _ => {
            let read = |error: &ModuleLoadError| {
                module_load_error_diagnostics(error.clone())
                    .into_iter()
                    .map(|d| (d.code, d.message, d.hint, d.span))
                    .collect::<Vec<_>>()
            };
            read(a) == read(b)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use std::sync::Arc;

    fn not_found(importing: &str, requested: &str) -> ModuleLoadError {
        ModuleLoadError::FileNotFound {
            importing_file: PathBuf::from(importing),
            requested: requested.into(),
            resolved: Path::new(importing).with_file_name(format!("{requested}.cor")),
        }
    }

    fn module() -> (PathBuf, Arc<String>) {
        (PathBuf::from("/app/lib/helpers.cor"), Arc::new(String::new()))
    }

    #[test]
    fn an_error_only_the_module_met_is_shown_in_the_module() {
        let shown = unreported_load_errors(&[], vec![not_found("/app/lib/helpers.cor", "./gone")], &module());
        assert_eq!(shown.len(), 1, "{shown:#?}");
        assert_eq!(shown[0].code, "E0330");
        assert!(shown[0].message.contains("`./gone`"), "{}", shown[0].message);
        assert_eq!(shown[0].origin.as_ref().map(|(path, _)| path.as_path()), Some(Path::new("/app/lib/helpers.cor")));
    }

    #[test]
    fn an_error_the_program_already_reported_is_not_shown_again() {
        let error = not_found("/app/lib/helpers.cor", "./gone");
        let shown = unreported_load_errors(&[error.clone()], vec![error], &module());
        assert!(shown.is_empty(), "{shown:#?}");
    }

    #[test]
    fn a_cycle_met_from_another_of_its_files_is_the_same_cycle() {
        let path = |name: &str| PathBuf::from(format!("/app/{name}.cor"));
        let from_the_program = ModuleLoadError::Cycle { cycle: vec![path("a"), path("b"), path("a")] };
        let from_the_module = ModuleLoadError::Cycle { cycle: vec![path("b"), path("a"), path("b")] };
        assert!(unreported_load_errors(&[from_the_program], vec![from_the_module], &module()).is_empty());
    }
}
