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

/// The project's `corvid.toml` when it exists but cannot be read or
/// parsed: its path and where and why, as [`UnreadableConfig::located_reason`].
pub fn unreadable_config_for(source_path: &Path) -> Option<(PathBuf, String)> {
    project_config_for(source_path).err().map(|error| (error.path.clone(), error.located_reason()))
}
