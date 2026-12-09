//! Source file import: load a `.cor` file's declarations into the
//! REPL session, with selective import and automatic dependency
//! resolution.

use corvid_ast::{Decl, File};
use corvid_resolve::{build_dep_graph, decl_name, DepGraph, Resolved};
use corvid_syntax::{lex, parse_file};
use std::collections::HashSet;
use std::path::Path;

/// Result of parsing and resolving a source file for import.
pub struct ParsedSource {
    pub file: File,
    /// Each declaration's text, annotations and all
    /// (`corvid_driver::declaration_text`).
    texts: Vec<String>,
    pub resolved: Resolved,
    pub dep_graph: DepGraph,
    pub errors: Vec<String>,
}

/// Result of an import: the declarations pulled in, each with its text,
/// and the file's own imports first.
pub struct ImportResult {
    pub decls: Vec<(Decl, String)>,
    pub imported_names: Vec<String>,
    pub dependency_names: Vec<String>,
}

/// Parse and resolve a `.cor` source file.
pub fn parse_source(path: &Path) -> Result<ParsedSource, String> {
    let source = std::fs::read_to_string(path)
        .map_err(|e| format!("cannot read `{}`: {e}", path.display()))?;
    parse_text(source, path)
}

/// Parse and resolve `source`, named `path` in messages and for where its
/// relative imports point.
pub fn parse_text(source: String, path: &Path) -> Result<ParsedSource, String> {
    let tokens = lex(&source)
        .map_err(|errs| format!("lex errors in `{}`: {:?}", path.display(), errs))?;

    let (file, parse_errors) = parse_file(&tokens);
    if !parse_errors.is_empty() {
        return Err(format!(
            "parse errors in `{}`: {:?}",
            path.display(),
            parse_errors
        ));
    }

    if let Some(module) = relative_import_outside_working_dir(&file, path) {
        return Err(format!(
            "`{}` imports `{module}` relative to its own folder, which is not the working directory;              the REPL session resolves imports from the working directory, so start `corvid repl` in that folder",
            path.display()
        ));
    }

    // As a compile of the file resolves it: with the variants of the sum
    // types it imports with `use` in scope.
    let resolved = corvid_driver::resolve_at_path(&file, path, &|_| None);
    let errors: Vec<String> = resolved.errors.iter().map(|e| e.to_string()).collect();
    let dep_graph = build_dep_graph(&file, &resolved);

    let texts = corvid_driver::declaration_text::declaration_texts(&source, &file)
        .into_iter()
        .map(str::to_string)
        .collect();
    Ok(ParsedSource {
        file,
        texts,
        resolved,
        dep_graph,
        errors,
    })
}

/// Import all declarations from a parsed source.
pub fn import_all(source: &ParsedSource) -> ImportResult {
    let mut imported_names = Vec::new();
    let decls: Vec<(Decl, String)> = (0..source.file.decls.len())
        .map(|index| (source.file.decls[index].clone(), decl_text(source, index)))
        .collect();

    for (d, _) in &decls {
        if let (Some(name), false) = (decl_name(d), matches!(d, Decl::Import(_))) {
            imported_names.push(name.to_string());
        }
    }

    ImportResult {
        decls,
        imported_names,
        dependency_names: Vec::new(),
    }
}

/// Import a specific declaration by name, plus all its transitive
/// dependencies. The dep graph resolves what's needed automatically.
pub fn import_selective(
    source: &ParsedSource,
    target_name: &str,
) -> Result<ImportResult, String> {
    let target_id = source
        .resolved
        .symbols
        .lookup_def(target_name)
        .ok_or_else(|| format!("`{target_name}` is not defined in the source file"))?;

    // Collect the target + all its forward dependencies (what it needs).
    let mut needed = HashSet::new();
    needed.insert(target_id);
    collect_forward_deps(target_id, &source.dep_graph, &mut needed);

    // Map DefIds back to declarations, preserving source order.
    let mut decls = Vec::new();
    let mut imported_names = Vec::new();
    let mut dependency_names = Vec::new();

    for (index, d) in source.file.decls.iter().enumerate() {
        if matches!(d, Decl::Import(_)) {
            decls.push((d.clone(), decl_text(source, index)));
            continue;
        }
        let name = match decl_name(d) {
            Some(n) => n,
            None => continue,
        };
        let def_id = match source.resolved.symbols.lookup_def(name) {
            Some(id) => id,
            None => continue,
        };
        if needed.contains(&def_id) {
            decls.push((d.clone(), decl_text(source, index)));
            if def_id == target_id {
                imported_names.push(name.to_string());
            } else {
                dependency_names.push(name.to_string());
            }
        }
    }

    Ok(ImportResult {
        decls,
        imported_names,
        dependency_names,
    })
}

fn collect_forward_deps(
    id: corvid_resolve::DefId,
    graph: &DepGraph,
    collected: &mut HashSet<corvid_resolve::DefId>,
) {
    if let Some(deps) = graph.forward.get(&id) {
        for &dep in deps {
            if collected.insert(dep) {
                collect_forward_deps(dep, graph, collected);
            }
        }
    }
}

/// The text of the file's declaration at `index`.
fn decl_text(source: &ParsedSource, index: usize) -> String {
    source.texts[index].clone()
}

/// A `./` or `../` import in a file outside the working directory, which
/// the session (compiled from the working directory) would resolve from
/// the wrong folder.
fn relative_import_outside_working_dir(file: &File, path: &Path) -> Option<String> {
    let folder = path.parent().map(|p| if p.as_os_str().is_empty() { Path::new(".") } else { p })?;
    let here = std::env::current_dir().ok()?;
    let same = match (folder.canonicalize(), here.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    };
    if same {
        return None;
    }
    file.decls.iter().find_map(|decl| match decl {
        Decl::Import(import) if import.module.starts_with("./") || import.module.starts_with("../") => {
            Some(import.module.clone())
        }
        _ => None,
    })
}
