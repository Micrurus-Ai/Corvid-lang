//! Connector names across a program's files.
//!
//! Both engines run a connector operation by its name: the interpreter's
//! runtime and a built program look the call up in one table of
//! operations keyed by name, ahead of the program's tools, and a
//! connector's mode, credential and allowed hosts are checked by the
//! connector's name. So a name is one name across every file of the
//! program, the root file and each module it imports:
//!
//! - two files may not declare connectors of one name;
//! - two files may not declare connector operations of one name;
//! - a connector operation may not have the name of a tool another file
//!   declares, since one of the two calls would run the other.
//!
//! A clash is refused when the program is checked (E0345), at the
//! declaration met second, walking the root file first and then the
//! modules in the order of their paths, as the other program-wide names
//! are (E0341).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use corvid_ast::{Decl, File};
use corvid_resolve::ResolvedModule;

use crate::diagnostic::Diagnostic;

/// What a name was first declared as, and where.
struct FirstDeclared {
    connectors: HashMap<String, PathBuf>,
    operations: HashMap<String, PathBuf>,
    tools: HashMap<String, PathBuf>,
}

/// Every clash of connector names across the root file and `modules`,
/// each with the module whose declaration is refused.
pub(super) fn connector_name_clashes(root_file: &File, root_path: &Path, modules: &[&ResolvedModule]) -> Vec<(PathBuf, Diagnostic)> {
    let mut first = FirstDeclared { connectors: HashMap::new(), operations: HashMap::new(), tools: HashMap::new() };
    let mut clashes = Vec::new();
    // The root file is walked first, so nothing in it clashes: what it
    // declares is what a module's declaration clashes with.
    let _ = walk(root_file, root_path, None, &mut first);
    for module in modules {
        for diagnostic in walk(&module.file, &module.path, Some(&module.source), &mut first) {
            clashes.push((module.path.clone(), diagnostic));
        }
    }
    clashes
}

/// Record what `file` declares, and say each name another file declared
/// first.
fn walk(file: &File, path: &Path, source: Option<&Arc<String>>, first: &mut FirstDeclared) -> Vec<Diagnostic> {
    let elsewhere = |known: &HashMap<String, PathBuf>, name: &str| known.get(name).filter(|at| at.as_path() != path).cloned();
    let clash = |span, message: String| Diagnostic {
        origin: source.map(|text| (path.to_path_buf(), Arc::clone(text))),
        span,
        message,
        hint: Some("give one of them another name".into()),
        code: "E0345",
    };
    let mut said = Vec::new();
    for decl in &file.decls {
        match decl {
            Decl::Connector(connector) => {
                let name = &connector.name.name;
                if let Some(other) = elsewhere(&first.connectors, name) {
                    said.push(clash(
                        connector.name.span,
                        format!(
                            "the connector name `{name}` is also declared by `{}`; a connector is known by its name across the program",
                            other.display()
                        ),
                    ));
                }
                first.connectors.entry(name.clone()).or_insert_with(|| path.to_path_buf());
                for operation in &connector.operations {
                    let name = &operation.name.name;
                    let other = elsewhere(&first.operations, name)
                        .map(|other| ("a connector operation", other))
                        .or_else(|| elsewhere(&first.tools, name).map(|other| ("a tool", other)));
                    if let Some((what, other)) = other {
                        said.push(clash(
                            operation.name.span,
                            format!(
                                "the connector operation `{name}` is also declared, as {what}, by `{}`; a connector operation runs by its name across the program",
                                other.display()
                            ),
                        ));
                    }
                    first.operations.entry(name.clone()).or_insert_with(|| path.to_path_buf());
                }
            }
            Decl::Tool(tool) => {
                let name = &tool.name.name;
                if let Some(other) = elsewhere(&first.operations, name) {
                    said.push(clash(
                        tool.name.span,
                        format!(
                            "the tool `{name}` has the name of a connector operation declared by `{}`; a connector operation runs by its name across the program",
                            other.display()
                        ),
                    ));
                }
                first.tools.entry(name.clone()).or_insert_with(|| path.to_path_buf());
            }
            _ => {}
        }
    }
    said
}
