//! The host C compiler native builds link with: one discovery for every
//! link step (executables, shared libraries, static libraries) and for
//! `corvid doctor`, so the check and the build cannot disagree.
//!
//! Discovery is the `cc` crate's: `cc` (or `$CC`) on Unix, `cl.exe` from
//! Visual Studio on Windows. A prebuilt Corvid needs no Rust for a native
//! build, only this compiler, because the runtime ships as a static library.

use crate::errors::CodegenError;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The host compiler, configured for building on and for this machine.
pub fn host_compiler() -> Result<cc::Tool, CodegenError> {
    cc::Build::new()
        .opt_level(2)
        .cargo_metadata(false)
        .cargo_warnings(false)
        .host(&target_lexicon::HOST.to_string())
        .target(&target_lexicon::HOST.to_string())
        .try_get_compiler()
        .map_err(|e| CodegenError::link(format!("compiler discovery: {e}. {}", install_hint())))
}

/// The error for a link tool that could not be started. A missing tool
/// says what to install; any other failure keeps the system's reason.
pub fn spawn_error(role: &str, tool: &Path, error: std::io::Error) -> CodegenError {
    if error.kind() == std::io::ErrorKind::NotFound {
        CodegenError::link(format!(
            "native builds link with a C compiler, and `{}` ({role}) is not installed. {} \
             Without one, `corvid run` runs the program with the interpreter.",
            tool.display(),
            install_hint()
        ))
    } else {
        CodegenError::link(format!("spawn {role} `{}`: {error}", tool.display()))
    }
}

/// Whether native builds can link here: the compiler's path, or what to
/// install. Used by `corvid doctor`.
pub fn native_linker_status() -> Result<PathBuf, String> {
    let compiler = host_compiler().map_err(|e| e.to_string())?;
    let mut probe = Command::new(compiler.path());
    for (k, v) in compiler.env() {
        probe.env(k, v);
    }
    match probe.arg(if compiler.is_like_msvc() { "/?" } else { "--version" }).output() {
        Ok(_) => Ok(compiler.path().to_path_buf()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(format!(
            "no C compiler (`{}` not found): needed only for `corvid build` to a native binary. {}",
            compiler.path().display(),
            install_hint()
        )),
        Err(e) => Err(format!("C compiler `{}` could not start: {e}", compiler.path().display())),
    }
}

/// How to install a C compiler on this operating system.
pub fn install_hint() -> &'static str {
    if cfg!(target_os = "macos") {
        "Install one with `xcode-select --install`."
    } else if cfg!(windows) {
        "Install Visual Studio Build Tools with the \"Desktop development with C++\" workload."
    } else {
        "Install one, for example `sudo apt install build-essential` on Debian or Ubuntu, or `sudo dnf install gcc` on Fedora."
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_compiler_says_what_to_install_and_how_to_run_without_one() {
        let error = spawn_error(
            "linker",
            Path::new("cc"),
            std::io::Error::from(std::io::ErrorKind::NotFound),
        )
        .to_string();
        assert!(error.contains("native builds link with a C compiler"), "{error}");
        assert!(error.contains("`cc` (linker) is not installed"), "{error}");
        assert!(error.contains(install_hint()), "{error}");
        assert!(error.contains("`corvid run` runs the program with the interpreter"), "{error}");
    }

    #[test]
    fn another_spawn_failure_keeps_the_system_reason() {
        let error = spawn_error(
            "linker",
            Path::new("cc"),
            std::io::Error::from(std::io::ErrorKind::PermissionDenied),
        )
        .to_string();
        assert!(error.starts_with("spawn linker `cc`:") || error.contains("spawn linker `cc`:"), "{error}");
        assert!(!error.contains("is not installed"), "{error}");
    }
}
