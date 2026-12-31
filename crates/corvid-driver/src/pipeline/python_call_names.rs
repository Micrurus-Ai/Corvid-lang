//! The name each call to an imported Python function goes by.
//!
//! A call is known everywhere by its name: the runtime finds the function
//! by it, a trace records it, and a person approving the call reads it. The
//! usual name is `python:<module>.<function>`, as the source writes the
//! module. Two declarations can write the same one and not be the same
//! call: `./helper` in two folders is two files, and one function can be
//! declared with other effects or another return type. Each of those is
//! named by its import too, `python:./helper.total as helper in
//! billing/main.cor`, so neither ever runs, or is approved, as the other.
//!
//! Declarations that make the same call share the usual name.

use corvid_ir::{IrFile, PythonCallNames};
use corvid_runtime::python_calls::{name_told_apart, python_call_declarations, ProjectFile};
use std::collections::{BTreeMap, HashSet};
use std::path::Path;

/// The program `lower` gives, with each Python call's file attached and no
/// two different calls under one name. It is lowered a second time only
/// when two would be: which file an import names is known once it is
/// lowered, and a name is also in every call and every `approve`.
pub(super) fn lowered(source_path: Option<&Path>, lower: impl Fn(&PythonCallNames) -> IrFile) -> IrFile {
    let with_files = |names: &PythonCallNames| {
        let mut ir = lower(names);
        super::python_files::attach(&mut ir, source_path);
        ir
    };
    let ir = with_files(&PythonCallNames::new());
    let names = names_told_apart(&ir, source_path);
    if names.is_empty() { ir } else { with_files(&names) }
}

/// A name of its own for every declaration that shares its usual name with
/// a different call.
fn names_told_apart(ir: &IrFile, source_path: Option<&Path>) -> PythonCallNames {
    let project = super::python_files::project_of(source_path);
    let mut by_name = BTreeMap::<&str, Vec<_>>::new();
    for (tool, mut spec) in python_call_declarations(ir) {
        // The file is compared as the import names it, not where a link
        // leads: a replay goes on without the file, and must give each call
        // the name its recording has.
        if let Some(python) = &tool.python {
            let importing_file = python.declared_in.as_deref().or(source_path);
            spec.file = super::python_files::named_path(importing_file, &python.module, &project).map(|path| ProjectFile { path, sha256: None });
        }
        by_name.entry(&tool.name).or_default().push((tool, spec));
    }
    let mut names = PythonCallNames::new();
    let mut taken = HashSet::new();
    for (name, declarations) in by_name {
        if declarations.iter().all(|(_, spec)| *spec == declarations[0].1) {
            continue;
        }
        for (tool, _) in declarations {
            let Some(python) = &tool.python else { continue };
            let file = python.declared_in.as_deref().or(source_path).map(|file| crate::config_loader::shown_path(&project, file).to_string());
            let own = name_told_apart(name, &python.alias, file.as_deref());
            // A file outside the project is shown by its name alone, which
            // another may have. Both keep the order the program holds them.
            let mut unique = own.clone();
            for count in 2.. {
                if taken.insert(unique.clone()) {
                    break;
                }
                unique = format!("{own} ({count})");
            }
            names.insert(tool.id, unique);
        }
    }
    names
}
