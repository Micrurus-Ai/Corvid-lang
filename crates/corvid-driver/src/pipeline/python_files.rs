//! The project's own Python files a program imports by path
//! (`import python "./python/crunch"`). A file is found from the folder of
//! the Corvid file that names it, and must be inside the project. A missing
//! file is a diagnostic at the import, so it is seen at `corvid check` and
//! not at the first call. A replay runs no Python, so it goes on without
//! the file.

use super::{module_load_error_diagnostics, ModuleLoadError};
use crate::diagnostic::Diagnostic;
use corvid_ast::{Decl, File, ImportSource};
use corvid_ir::IrFile;
use corvid_resolve::{resolve_python_import_path, ModuleResolution};
use std::path::{Component, Path, PathBuf};

/// Whether a program can go on without a Python file it imports.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum PythonFiles {
    Needed,
    /// Every Python call is answered from a recording.
    MayBeMissing,
}

/// Where an import's file is, and what is wrong with it.
struct Found {
    /// The file itself, where any links lead.
    path: PathBuf,
    /// The path the import names, which may be a link to `path`.
    named: PathBuf,
    problem: Option<ModuleLoadError>,
}

/// Gives each call to a project's Python file the path to load.
pub(super) fn attach(ir: &mut IrFile, source_path: Option<&Path>) {
    let project = project_of(source_path);
    for python in ir.tools.iter_mut().filter_map(|tool| tool.python.as_mut()) {
        let importing_file = python.declared_in.as_deref().or(source_path);
        python.file = find(importing_file, &python.module, &project).map(|found| found.path);
    }
}

/// What is wrong with the Python files the program and its modules import,
/// each shown at the import that names the file.
pub(super) fn diagnostics(
    file: &File,
    source_path: Option<&Path>,
    modules: Option<&ModuleResolution>,
    files: PythonFiles,
) -> Vec<Diagnostic> {
    let project = project_of(source_path);
    let mut out = problems(file, source_path, &project, files);
    let mut loaded = modules.map(|modules| modules.all_modules.values().collect::<Vec<_>>()).unwrap_or_default();
    loaded.sort_by(|a, b| a.path.cmp(&b.path));
    for module in loaded {
        out.extend(problems(&module.file, Some(&module.path), &project, files).into_iter().map(|diagnostic| Diagnostic {
            origin: Some((module.path.clone(), module.source.clone())),
            ..diagnostic
        }));
    }
    out
}

fn problems(file: &File, importing_file: Option<&Path>, project: &Path, files: PythonFiles) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    for decl in &file.decls {
        let Decl::Import(import) = decl else { continue };
        if import.source != ImportSource::Python {
            continue;
        }
        let Some(problem) = find(importing_file, &import.module, project).and_then(|found| found.problem) else { continue };
        if files == PythonFiles::MayBeMissing && matches!(problem, ModuleLoadError::FileNotFound { .. }) {
            continue;
        }
        out.extend(module_load_error_diagnostics(problem).into_iter().map(|diagnostic| Diagnostic { span: import.span, ..diagnostic }));
    }
    out
}

/// The Python files the Corvid files `sources` import by path, each written
/// from `project`, so packaging a program carries them. A linked file is
/// listed under the name the import uses and its own, since the package
/// needs the first and a link kept as a link needs the second. A missing
/// file is left out here: compiling the program names it.
pub fn python_files_imported_by(project: &Path, sources: impl IntoIterator<Item = PathBuf>) -> Vec<PathBuf> {
    let root = plain(project.canonicalize().unwrap_or_else(|_| project.to_path_buf()));
    let mut out = std::collections::BTreeSet::new();
    for source in sources {
        let Ok(text) = std::fs::read_to_string(&source) else { continue };
        let Ok(tokens) = corvid_syntax::lex(&text) else { continue };
        for decl in corvid_syntax::parse_file(&tokens).0.decls {
            let Decl::Import(import) = decl else { continue };
            if import.source != ImportSource::Python {
                continue;
            }
            if let Some(Found { path, named, problem: None }) = find(Some(&source), &import.module, &root) {
                out.extend([path, named].iter().filter_map(|file| file.strip_prefix(&root).ok()).map(Path::to_path_buf));
            }
        }
    }
    out.into_iter().collect()
}

/// The project's own Python file that `module`, imported by
/// `importing_file`, names, and how it is written from the project.
/// `None` for an installed module, and for a file with something wrong
/// with it, which [`diagnostics`] says.
pub(super) fn own_file(importing_file: Option<&Path>, module: &str, source_path: Option<&Path>) -> Option<(PathBuf, String)> {
    let project = project_of(source_path);
    let found = find(importing_file, module, &project).filter(|found| found.problem.is_none())?;
    let shown = found.named.strip_prefix(&project).unwrap_or(&found.named).display().to_string().replace('\\', "/");
    Some((found.path, shown))
}

/// The path `module`, imported by `importing_file`, names, whether or not a
/// file is there and wherever a link there leads. `None` for an installed
/// module.
pub(super) fn named_path(importing_file: Option<&Path>, module: &str, project: &Path) -> Option<PathBuf> {
    find(importing_file, module, project).map(|found| found.named)
}

/// `None` for an installed module, which Python finds by its name.
fn find(importing_file: Option<&Path>, module: &str, project: &Path) -> Option<Found> {
    let requested = module.to_string();
    // A source with no file has no folder to look in.
    let importing_file = importing_file.unwrap_or(Path::new(""));
    let written = resolve_python_import_path(importing_file, module)?;
    if importing_file.as_os_str().is_empty() {
        return Some(Found { path: written.clone(), named: written, problem: Some(ModuleLoadError::ImportNeedsAFile { requested }) });
    }
    // A standard or remote module is known by a name such as `<remote:..>`
    // and is not in a folder of the project, so it brings no Python file.
    if importing_file.to_string_lossy().starts_with('<') {
        let problem = ModuleLoadError::PythonFileOutsideProject { requested, resolved: PathBuf::from(module), project: project.to_path_buf() };
        return Some(Found { path: written.clone(), named: written, problem: Some(problem) });
    }
    // An existing file is compared where its links lead; a missing one, as
    // it is written.
    let named = without_dots(&folder_of(importing_file).join(resolve_python_import_path(Path::new(""), module)?));
    let (path, exists) = match written.canonicalize() {
        Ok(path) if path.is_file() => (plain(path), true),
        _ => (named.clone(), false),
    };
    let problem = if !path.starts_with(project) {
        Some(ModuleLoadError::PythonFileOutsideProject { requested, resolved: path.clone(), project: project.to_path_buf() })
    } else if !exists {
        Some(ModuleLoadError::FileNotFound { importing_file: importing_file.to_path_buf(), requested, resolved: path.clone() })
    } else {
        None
    };
    Some(Found { path, named, problem })
}

/// The folder a program's own Python files are written from: the one every
/// import of a project file must stay inside. A build places each file at
/// its path from here, beside the binary, and the binary records it so.
pub fn python_project_root(source_path: &Path) -> PathBuf {
    project_of(Some(source_path))
}

/// The nearest folder with a `corvid.toml`, or the program's own folder.
pub(super) fn project_of(source_path: Option<&Path>) -> PathBuf {
    let folder = folder_of(source_path.unwrap_or(Path::new("")));
    let project = folder.ancestors().find(|dir| dir.join("corvid.toml").exists()).map(Path::to_path_buf);
    project.unwrap_or(folder)
}

/// The whole path of the folder a file is in.
fn folder_of(file: &Path) -> PathBuf {
    let folder = file.parent().filter(|dir| !dir.as_os_str().is_empty()).unwrap_or(Path::new("."));
    plain(folder.canonicalize().unwrap_or_else(|_| folder.to_path_buf()))
}

/// Windows writes a canonical path as `\\?\C:\...`, which is not how a
/// person writes one and not what Python shows in a traceback.
fn plain(path: PathBuf) -> PathBuf {
    match path.to_str().and_then(|text| text.strip_prefix(r"\\?\")) {
        Some(rest) if !rest.starts_with("UNC\\") => PathBuf::from(rest),
        _ => path,
    }
}

fn without_dots(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            part => out.push(part),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    use std::os::unix::fs::symlink as link_file;
    #[cfg(windows)]
    use std::os::windows::fs::symlink_file as link_file;

    #[test]
    fn a_linked_file_is_packaged_under_the_name_the_import_uses_and_its_own() {
        let project = tempfile::tempdir().unwrap();
        let root = project.path();
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::create_dir_all(root.join("python")).unwrap();
        std::fs::write(root.join("python/real.py"), "").unwrap();
        let main = root.join("src/main.cor");
        std::fs::write(&main, "import python \"../python/alias\" as crunch effects: pure:\n    fn f() -> Int\n").unwrap();
        if let Err(error) = link_file("real.py", root.join("python/alias.py")) {
            // Windows lets only some accounts make a link.
            assert!(cfg!(windows), "{error}");
            println!("skipped: this account may not make a link ({error})");
            return;
        }
        let files = python_files_imported_by(root, [main]);
        assert_eq!(files, [Path::new("python").join("alias.py"), Path::new("python").join("real.py")]);
    }
}
