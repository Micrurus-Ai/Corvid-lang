//! Where a built library's own files are: the folder holding the library
//! file, as its build laid it out (`docs/proposals/a-library-calls-python.md`).
//!
//! A library is loaded into a host whose executable can be anywhere, so
//! what a built program finds beside its binary (its `corvid.toml`, its
//! Python files, the Python plugin) a library finds beside its own file.
//! The runtime a library's first call starts sets it; a built program, a
//! built server and `corvid` itself never do.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

static FOLDER: OnceLock<PathBuf> = OnceLock::new();

/// Record that this runtime runs in a library whose file is in `folder`.
/// The first call holds: one library's runtime runs in a process.
pub(crate) fn runs_in_library(folder: PathBuf) {
    let _ = FOLDER.set(folder);
}

/// The folder of the library this runtime runs in, or `None` in a built
/// program, a built server or `corvid`.
pub(crate) fn library_folder() -> Option<&'static Path> {
    FOLDER.get().map(PathBuf::as_path)
}
