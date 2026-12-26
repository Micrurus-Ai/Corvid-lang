//! `corvid.toml` discovery and loading.
//!
//! The driver consults a project-local `corvid.toml` for user-defined
//! effect dimensions during typecheck. The lookup walks upward from
//! the source file's parent until a `corvid.toml` is found, mirroring
//! how `cargo` finds `Cargo.toml`. A malformed file is a compile error
//! (`E0245`) at the source file's top, so its settings are never dropped
//! silently and the user sees a regular compile error, not a crash.

use std::path::{Path, PathBuf};

use corvid_types::CorvidConfig;

/// Walk upward from `source_path.parent()` looking for `corvid.toml`.
/// Returns `None` when no file is found or when parsing fails. A file that
/// fails to parse is reported by every compile, as `E0245`, through
/// [`unreadable_config_for`].
pub fn load_corvid_config_for(source_path: &Path) -> Option<CorvidConfig> {
    load_corvid_config_with_path_for(source_path).map(|(_, config)| config)
}

/// Walk upward from `source_path.parent()` looking for `corvid.toml`,
/// returning both the config path and the parsed config. Use this when
/// tooling must resolve config-relative paths such as dimension proofs.
pub fn load_corvid_config_with_path_for(source_path: &Path) -> Option<(PathBuf, CorvidConfig)> {
    let start = source_path.parent()?;
    let mut cur: Option<&Path> = Some(start);
    while let Some(dir) = cur {
        let candidate = dir.join("corvid.toml");
        if candidate.exists() {
            return CorvidConfig::load_from_path(&candidate)
                .ok()
                .flatten()
                .map(|config| (candidate, config));
        }
        cur = dir.parent();
    }
    None
}

/// The project a source file belongs to: the nearest directory above it
/// holding a `corvid.toml`, or the file's own directory when there is none.
pub(crate) fn project_dir_for(source_path: &Path) -> Option<PathBuf> {
    // A path given from the working directory, `src/main.cor`, is made
    // whole first: its parent's ancestors end at an empty path, which is
    // no directory and would hold every file.
    // The one rule for which folder is the project lives with the Python
    // imports, which must stay inside it; both ask it, so they never differ.
    let source_path = source_path.canonicalize().or_else(|_| std::path::absolute(source_path)).ok()?;
    source_path.parent()?;
    Some(crate::python_project_root(&source_path))
}

/// The path a person is shown for `file`: its way from the project
/// directory `project`, with `/` between its parts, as `src/main.cor`. A
/// file outside the project is shown by its name alone, so the build
/// machine's own directories never appear in what a program shows.
pub(crate) fn shown_path(project: &Path, file: &Path) -> String {
    let canonical = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let (project, file) = (canonical(project), canonical(file));
    match file.strip_prefix(&project) {
        Ok(within) if !project.as_os_str().is_empty() => within
            .components()
            .filter_map(|part| match part {
                std::path::Component::Normal(name) => Some(name.to_string_lossy().into_owned()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("/"),
        Ok(_) | Err(_) => file.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default(),
    }
}

/// The project's `corvid.toml`, found as [`load_corvid_config_with_path_for`]
/// finds it, when it exists but cannot be read or parsed: its path and why.
pub fn unreadable_config_for(source_path: &Path) -> Option<(PathBuf, String)> {
    let mut cur = source_path.parent();
    while let Some(dir) = cur {
        let candidate = dir.join("corvid.toml");
        if candidate.exists() {
            return CorvidConfig::load_from_path(&candidate).err().map(|error| (candidate, error.to_string()));
        }
        cur = dir.parent();
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file is shown by its way from the project, whether the path was
    /// given whole or from the working directory, and never by the build
    /// machine's own directories.
    #[test]
    fn a_file_is_shown_from_its_project_never_from_the_machine() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("corvid.toml"), "").unwrap();
        std::fs::create_dir(dir.path().join("src")).unwrap();
        let file = dir.path().join("src").join("main.cor");
        std::fs::write(&file, "").unwrap();
        let project = project_dir_for(&file).unwrap();
        assert_eq!(shown_path(&project, &file), "src/main.cor");

        // Given from the working directory, as `corvid run src/main.cor`.
        let here = std::env::current_dir().unwrap();
        let relative = pathdiff(&file, &here);
        let project = project_dir_for(&relative).unwrap();
        assert_eq!(shown_path(&project, &relative), "src/main.cor");

        // A file outside the project is shown by its name alone.
        let elsewhere = tempfile::tempdir().unwrap();
        let outside = elsewhere.path().join("helpers.cor");
        std::fs::write(&outside, "").unwrap();
        assert_eq!(shown_path(&project, &outside), "helpers.cor");
    }

    /// `path` from `base`, with `..` up to their common ancestor.
    fn pathdiff(path: &Path, base: &Path) -> PathBuf {
        let (path, base) = (path.canonicalize().unwrap(), base.canonicalize().unwrap());
        let common = path.ancestors().find(|ancestor| base.starts_with(ancestor)).unwrap();
        let ups = base.strip_prefix(common).unwrap().components().count();
        let mut relative: PathBuf = std::iter::repeat("..").take(ups).collect();
        relative.push(path.strip_prefix(common).unwrap());
        relative
    }
}
