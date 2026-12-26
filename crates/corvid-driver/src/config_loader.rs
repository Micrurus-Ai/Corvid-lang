//! `corvid.toml` discovery and loading.
//!
//! The lookup walks upward from the source file's parent until a
//! `corvid.toml` is found, mirroring how `cargo` finds `Cargo.toml`
//! ([`CorvidConfig::load_walking_with_path`] is the one walk).
//!
//! Two cases are kept apart everywhere: no `corvid.toml` at all, where the
//! built-in behaviour applies as the source allows, and a `corvid.toml`
//! that exists but does not parse, which stops the command, naming the
//! file, the line and what is wrong. A file that does not parse is never
//! read as no file: `[http] allow`, `[io] root`, MCP servers, budgets and
//! every other setting in it would silently read as unset.

use std::path::{Path, PathBuf};

use corvid_types::{CorvidConfig, DimensionConfigError};

/// A project's `corvid.toml` that exists but cannot be read or parsed.
#[derive(Debug, Clone, PartialEq)]
pub struct UnreadableConfig {
    /// The file, as found by the walk.
    pub path: PathBuf,
    /// The line and column (from 1) the TOML reader stopped at, when it
    /// names one.
    pub at: Option<(usize, usize)>,
    /// The reader's one-line reason.
    pub reason: String,
}

impl UnreadableConfig {
    fn from_error(path: PathBuf, error: DimensionConfigError) -> Self {
        match error {
            DimensionConfigError::ParseError { path, message, at } => Self { path, at, reason: message },
            other => Self { path, at: None, reason: other.to_string() },
        }
    }

    /// The file's path relative to the current folder when it is inside
    /// it, as a person typed it; otherwise as found.
    pub fn shown_path(&self) -> String {
        std::env::current_dir()
            .ok()
            .and_then(|cwd| self.path.strip_prefix(&cwd).ok().map(Path::to_path_buf))
            .unwrap_or_else(|| self.path.clone())
            .display()
            .to_string()
    }

    /// Where the reader stopped and why: `line 2, column 13: invalid
    /// basic string`.
    pub fn located_reason(&self) -> String {
        match self.at {
            Some((line, column)) => format!("line {line}, column {column}: {}", self.reason),
            None => self.reason.clone(),
        }
    }
}

impl std::fmt::Display for UnreadableConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "`{}` cannot be read", self.shown_path())?;
        if let Some((line, column)) = self.at {
            write!(f, " at line {line}, column {column}")?;
        }
        write!(
            f,
            ": {}. Fix the file so it parses; until it does none of its settings would apply, so nothing runs",
            self.reason
        )
    }
}

impl std::error::Error for UnreadableConfig {}

/// The project's `corvid.toml` for `source_path`, with its path:
/// `Ok(None)` when there is none, `Err` when there is one that cannot be
/// read or parsed. Every command and policy loader reads the project's
/// settings through this.
pub fn project_config_for(source_path: &Path) -> Result<Option<(PathBuf, CorvidConfig)>, UnreadableConfig> {
    let Some(start) = source_path.parent() else { return Ok(None) };
    CorvidConfig::load_walking_with_path(start).map_err(|error| {
        let path = match &error {
            DimensionConfigError::ParseError { path, .. } => path.clone(),
            _ => start.join("corvid.toml"),
        };
        UnreadableConfig::from_error(path, error)
    })
}

/// The project's settings for a caller whose result feeds a compile.
/// A `corvid.toml` that does not parse gives `None` here because the
/// compile itself refuses it (`E0245`, through [`project_config_for`]);
/// anything that acts on a setting without compiling first must call
/// [`project_config_for`] and refuse.
pub fn load_corvid_config_for(source_path: &Path) -> Option<CorvidConfig> {
    load_corvid_config_with_path_for(source_path).map(|(_, config)| config)
}

/// [`load_corvid_config_for`] with the file's path, for a caller whose
/// result feeds a compile; the compile refuses a file that does not parse.
pub fn load_corvid_config_with_path_for(source_path: &Path) -> Option<(PathBuf, CorvidConfig)> {
    project_config_for(source_path).ok().flatten()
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
    project_config_for(source_path).err().map(|error| (error.path.clone(), error.located_reason()))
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
