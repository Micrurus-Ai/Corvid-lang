//! Where a standalone Python bundled with a built program lives
//! (`[python] bundle`, `docs/proposals/python-in-a-built-program.md`,
//! slice 4). `corvid build` places it by this rule and the built program
//! opens it by this rule, so the two cannot disagree:
//!
//! ```text
//! target/bin/<program>
//! target/bin/corvid.toml        with `bundle = "3.12.8"`
//! target/python-3.12.8/         the standalone Python, unpacked
//!   lib/libpython3.12.so.1.0    its library (`libpython3.12.dylib` on macOS)
//!   lib/python3.12/             its standard library
//! ```
//!
//! The bundle sits at the binary's `../python-<version>/`, beside the
//! `../lib/` the plugin is placed in, so a built server's route runner and a
//! job runner, which sit in `bin/` too, find the same one.

use std::path::{Path, PathBuf};

/// The folder a bundled Python of `version` is placed in, inside a build's
/// folder (the parent of `bin/`).
pub fn bundle_folder_name(version: &str) -> String {
    format!("python-{version}")
}

/// The bundled Python of `version` for the binary in `binary_dir`: its
/// folder, at the binary's `../python-<version>/`.
pub fn bundle_beside(binary_dir: &Path, version: &str) -> PathBuf {
    let build = binary_dir.parent().map_or_else(|| binary_dir.join(".."), Path::to_path_buf);
    build.join(bundle_folder_name(version))
}

/// The shared library inside the bundle folder `bundle` of `version`, as a
/// standalone Python lays it out on this platform. `version` is three
/// numbers (`corvid_types::declared_python_library` holds the form).
pub fn bundled_library(bundle: &Path, version: &str) -> PathBuf {
    let minor = version.split('.').take(2).collect::<Vec<_>>().join(".");
    if cfg!(windows) {
        bundle.join("python3.dll")
    } else if cfg!(target_os = "macos") {
        bundle.join("lib").join(format!("libpython{minor}.dylib"))
    } else {
        bundle.join("lib").join(format!("libpython{minor}.so.1.0"))
    }
}

/// The Python a built program opens: a library, and the home Python reads
/// its standard library from when that library is a bundled one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeclaredPython {
    pub library: PathBuf,
    /// The bundle folder, set as Python's home before Python starts, so it
    /// reads the bundle's standard library and no other. `None` for a
    /// library a `[python] library` line names, which finds its own.
    pub home: Option<PathBuf>,
}

impl DeclaredPython {
    /// The bundled Python of `version` beside the binary in `binary_dir`.
    pub fn bundled(binary_dir: &Path, version: &str) -> Self {
        let bundle = bundle_beside(binary_dir, version);
        Self { library: bundled_library(&bundle, version), home: Some(bundle) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bundle_sits_beside_bin_and_its_library_is_found_by_the_minor_version() {
        let bin = Path::new("/srv/bakery/bin");
        let declared = DeclaredPython::bundled(bin, "3.12.8");
        assert_eq!(declared.home.as_deref(), Some(Path::new("/srv/bakery/python-3.12.8")));
        let expected = if cfg!(windows) {
            "/srv/bakery/python-3.12.8/python3.dll"
        } else if cfg!(target_os = "macos") {
            "/srv/bakery/python-3.12.8/lib/libpython3.12.dylib"
        } else {
            "/srv/bakery/python-3.12.8/lib/libpython3.12.so.1.0"
        };
        assert_eq!(declared.library, PathBuf::from(expected));
    }
}
