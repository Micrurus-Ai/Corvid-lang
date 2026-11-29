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
