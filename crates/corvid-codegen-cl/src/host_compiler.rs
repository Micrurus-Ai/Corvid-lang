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
        .map_err(|e| {
            CodegenError::link(format!(
                "{NO_COMPILER}, and none was found ({e}). {} Without one, `corvid run` runs the program with the interpreter.",
                install_hint()
            ))
        })
}

/// The error for a link tool that could not be started. A missing tool
/// says what to install; any other failure keeps the system's reason.
pub fn spawn_error(role: &str, tool: &Path, error: std::io::Error) -> CodegenError {
    if error.kind() == std::io::ErrorKind::NotFound {
        CodegenError::link(format!(
            "{NO_COMPILER}, and `{}` ({role}) is not installed. {} \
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

/// What every missing-compiler error says first. `corvid run` reads it to
/// know a native build failed for want of a compiler, and runs the
/// program on the interpreter instead, as the error promises.
pub const NO_COMPILER: &str = "native builds link with a C compiler";

/// Whether `error`, a native build's failure, is the machine having no C
/// compiler: the tool could not be found, or could not be started.
pub fn is_missing_compiler(error: &str) -> bool {
    error.contains(NO_COMPILER)
}

/// The macOS frameworks every native link names: what the runtime's
/// networking and TLS need, and Metal when the runtime is built with the
/// local model engines that use the GPU. One list for a binary and a
/// library, so they cannot name different ones.
pub fn macos_frameworks() -> &'static [&'static str] {
    if cfg!(feature = "llama-cpp") {
        // llama.cpp's ggml runs on Metal through Foundation and computes
        // with Accelerate's vDSP on macOS.
        &["Security", "CoreFoundation", "SystemConfiguration", "Metal", "Foundation", "Accelerate"]
    } else if cfg!(feature = "metal") {
        &["Security", "CoreFoundation", "SystemConfiguration", "Metal"]
    } else {
        &["Security", "CoreFoundation", "SystemConfiguration"]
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

    /// `corvid run` falls back to the interpreter by reading this error,
    /// so the error and the reader are held together here.
    #[test]
    fn a_missing_compiler_is_recognised_as_one() {
        let missing = spawn_error("linker", Path::new("cc"), std::io::Error::from(std::io::ErrorKind::NotFound));
        assert!(is_missing_compiler(&missing.to_string()), "{missing}");
        let other = spawn_error("linker", Path::new("cc"), std::io::Error::from(std::io::ErrorKind::PermissionDenied));
        assert!(!is_missing_compiler(&other.to_string()), "a compiler that is there but cannot start is a real failure: {other}");
        assert!(!is_missing_compiler("linker exited exit status: 1: undefined symbol"));
    }

    #[test]
    fn metal_is_linked_only_with_the_engines_that_use_it() {
        let frameworks = macos_frameworks();
        assert!(frameworks.contains(&"Security") && frameworks.contains(&"CoreFoundation") && frameworks.contains(&"SystemConfiguration"));
        assert_eq!(frameworks.contains(&"Metal"), cfg!(feature = "metal"));
    }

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

/// The C++ standard library a native link needs when the runtime archive
/// holds C++ code: llama.cpp, compiled into it with the `llama-cpp`
/// engine, throws and allocates through the C++ runtime, and the C compiler
/// that links a Corvid binary or library does not add it. `libstdc++` on
/// Linux, `libc++` on macOS; MSVC links its own. Empty otherwise, so a
/// build without llama.cpp links exactly as before.
pub(crate) fn cxx_runtime_libs() -> &'static [&'static str] {
    if !cfg!(feature = "llama-cpp") {
        return &[];
    }
    if cfg!(target_os = "macos") {
        &["-lc++"]
    } else if cfg!(target_os = "linux") {
        &["-lstdc++"]
    } else {
        &[]
    }
}

