//! Invoke the system C toolchain to link the emitted object file into
//! a native binary.
//!
//! Uses the `cc` crate's compiler discovery (`cc::Build::new().get_compiler()`)
//! so we pick up `cl.exe` on Windows/MSVC, `cc`/`clang` on macOS, and
//! `cc` on Linux. We drive it directly via `std::process::Command`
//! because `cc::Build` is optimised for build-script use and does not
//! expose a "link these objects into this binary" entry point on all
//! platforms uniformly.
//!
//! The C runtime files (alloc.c, strings.c, lists.c, entry.c, shim.c)
//! live in `corvid-runtime/runtime/`. `corvid-runtime`'s build.rs
//! compiles them into the runtime static libraries, so this
//! linker invocation just needs to combine the Cranelift-emitted .obj
//! with whichever runtime-bearing staticlib the caller picked.

use crate::errors::CodegenError;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Link `object_path` together with the runtime staticlib(s) into an
/// executable at `output_path`. Creates parent directories as needed.
pub fn link_binary(
    object_path: &Path,
    _entry_agent_symbol: &str,
    output_path: &Path,
    // Tool-implementation staticlibs to link in. The Cranelift
    // codegen's `IrCallKind::Tool` lowering emits calls to
    // `__corvid_tool_<name>` symbols which must be provided by these
    // libs; if an expected symbol is missing, the linker fails with a
    // clear "unresolved external" error at build time rather than a
    // runtime "tool not found" at execution time.
    extra_tool_libs: &[&Path],
) -> Result<(), CodegenError> {
    if let Some(parent) = output_path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| CodegenError::io(format!("create {}: {e}", parent.display())))?;
    }

    let compiler = crate::host_compiler::host_compiler()?;

    let path_to_cc = compiler.path();
    let mut cmd = Command::new(path_to_cc);
    // Start from the compiler's detected args (include paths, MSVC env
    // vars, cross-compile flags, etc.) so we inherit whatever the host
    // toolchain needs.
    for (k, v) in compiler.env() {
        cmd.env(k, v);
    }

    // The runtime archive, checked against this compiler's runtime
    // stamp and rebuilt in a development checkout when stale (see
    // `runtime_staticlib`). Tests can set
    // `CORVID_RUNTIME_STATICLIB_OVERRIDE` to a staticlib that already
    // bundles `corvid-runtime` (e.g. `corvid_test_tools.lib`): linking
    // it in place of the default lib avoids MSVC's duplicate-`std`
    // `LNK2005`.
    let runtime_staticlib_path = crate::runtime_staticlib::runtime_staticlib_path(&compiler)?;

    if compiler.is_like_msvc() {
        // MSVC: cl.exe acts as the link driver. Always link the
        // standalone corvid-runtime staticlib explicitly; some
        // tool staticlibs do not carry the runtime C objects through
        // transitively on Windows.
        cmd.arg(object_path)
            .arg(format!("/Fe:{}", output_path.display()))
            .arg(&runtime_staticlib_path);
        for lib in extra_tool_libs {
            cmd.arg(lib);
        }
        cmd
            // `/link` separates cl.exe driver args from linker args.
            // Everything after this goes straight to link.exe.
            .arg("/link")
            // Make the PE deterministic so rebuild verification can
            // compare committed and rebuilt binaries byte-for-byte.
            .arg("/BREPRO")
            .args(main_stack_link_arg(true, true))
            // Native system libs tokio + reqwest + rustls + Rust's
            // std need on MSVC. Discovered via
            //   `rustc --print native-static-libs --crate-type staticlib`
            // on the corvid-runtime build. Update this list if the
            // corvid-runtime dep graph changes in a way that adds
            // new system-lib requirements.
            //
            // `secur32.lib` is needed by the bundled `whoami` crate
            // (`GetUserNameExW` import). Phase 20n filed the
            // missing-secur32 baseline as a follow-up; Phase 35V-T1-H
            // (2026-05-08) closed it because the missing lib was
            // blocking the bilateral-verifier test run that 35-H
            // ships as evidence.
            .arg("secur32.lib")
            .arg("bcrypt.lib")
            .arg("advapi32.lib")
            .arg("kernel32.lib")
            .arg("ntdll.lib")
            .arg("userenv.lib")
            .arg("ws2_32.lib")
            .arg("dbghelp.lib")
            // Rust's std expects legacy_stdio_definitions on MSVC
            // (printf family implementations); msvcrt is pulled via
            // /defaultlib by cl.exe already, so we don't add it
            // explicitly.
            .arg("legacy_stdio_definitions.lib");
    } else {
        // GCC/Clang: cc object.o libcorvid_native_runtime.a <tool-libs...> <native libs> -o output
        // Always link the standalone runtime explicitly for the same
        // reason as the MSVC path above.
        cmd.arg(object_path);
        cmd.arg(&runtime_staticlib_path);
        for lib in extra_tool_libs {
            cmd.arg(lib);
        }
        cmd.args(main_stack_link_arg(false, cfg!(windows)));
        cmd
            // System libs tokio + reqwest + rustls + Rust std need
            // on Linux / macOS. The set is near-identical; macOS
            // additions are frameworks (`-framework Security` etc.).
            // Conservative minimal set below works on both; add
            // platform-specific frameworks as a cfg! chain if a
            // future rustls or tokio bump demands it.
            .arg("-lpthread")
            .arg("-ldl")
            .arg("-lm")
            .args(crate::host_compiler::cxx_runtime_libs())
            .arg("-o")
            .arg(output_path);

        if cfg!(target_os = "macos") {
            for framework in crate::host_compiler::macos_frameworks() {
                cmd.arg("-framework").arg(framework);
            }
        } else if cfg!(target_os = "linux") {
            // Linux-specific libs rustls / reqwest pull in when the
            // platform crypto provider is active.
            cmd.arg("-lutil");
        }
    }

    // Last, so a build that cannot link, with no compiler or no runtime
    // archive, leaves the program built before as it was.
    crate::replaced_program::make_way_for(output_path).map_err(CodegenError::io)?;
    let output = cmd
        .output()
        .map_err(|e| crate::host_compiler::spawn_error("linker", path_to_cc, e))?;
    if !output.status.success() {
        return Err(CodegenError::link(format!(
            "linker exited {}: {}{}",
            output.status,
            String::from_utf8_lossy(&output.stderr),
            String::from_utf8_lossy(&output.stdout),
        )));
    }
    Ok(())
}

/// The stack a built program's main thread has, on every platform.
///
/// A built program runs on its main thread and waits there for the
/// runtime's work (`ffi_bridge::waiting`), so that thread's stack bounds
/// how deeply the program and the runtime under it can nest. Linux and
/// macOS give a main thread 8 MB. Windows takes the size from the program
/// file, and a linker that is not told writes 1 MB there: a table write ran
/// out of it, and Windows ended the program with no word (#1546). So the
/// Windows link asks for what the other platforms give.
pub(crate) const MAIN_STACK_BYTES: u64 = 8 * 1024 * 1024;

/// The linker argument that gives a program [`MAIN_STACK_BYTES`] of stack
/// for its main thread, where the platform takes it from the link:
/// Windows, in the spelling of Microsoft's linker (`msvc`) or of GNU's.
/// Elsewhere the main thread's stack is the operating system's to give.
pub(crate) fn main_stack_link_arg(msvc: bool, windows: bool) -> Option<String> {
    match (windows, msvc) {
        (false, _) => None,
        (true, true) => Some(format!("/STACK:{MAIN_STACK_BYTES}")),
        (true, false) => Some(format!("-Wl,--stack,{MAIN_STACK_BYTES}")),
    }
}

/// The host output-file suffix. `.exe` on Windows, nothing elsewhere.
pub fn binary_extension() -> &'static str {
    if cfg!(windows) {
        "exe"
    } else {
        ""
    }
}

/// Produce an appropriate output path for `stem` under `out_dir`.
pub fn binary_path_for(out_dir: &Path, stem: &str) -> PathBuf {
    let ext = binary_extension();
    if ext.is_empty() {
        out_dir.join(stem)
    } else {
        out_dir.join(format!("{stem}.{ext}"))
    }
}

/// Build the diagnostic message for the "corvid-runtime staticlib not
/// found" path. Spells out two distinct recoveries because the two
/// audiences hitting this path need different actions:
///
/// - Dev-tree users (with the source + cargo) build the staticlib.
/// - Binary-install users (with no source tree) cannot run cargo and
///   need the interpreter escape hatch — `--target=interpreter` skips
///   the linker entirely.
///
/// Pulled out as a free function so the format string lives in one
/// place and is unit-testable without exercising the entire link
/// pipeline. The staticlib path is now resolved at runtime through
/// `staticlib_discovery::discover_staticlib`, so the not-found
/// branch is reachable from any environment where the discovery
/// strategies all miss — including a stripped install with no
/// `CORVID_RUNTIME_STATICLIB_OVERRIDE` set.
pub(crate) fn missing_staticlib_diagnostic(primary: &Path) -> String {
    format!(
        "corvid-runtime staticlib missing at `{}`.\n\
         \n\
         To fix this, choose one of:\n\
         \n  \
         1. Run the program through the interpreter (no native linker required):\n  \
              corvid run --target=interpreter <file>\n  \
         \n  \
         2. If you have the Corvid source tree, build the staticlib for the\n  \
            active profile:\n  \
              cargo build -p corvid-native-runtime --release\n  \
            (or `cargo build -p corvid-native-runtime` for the debug profile).\n",
        primary.display()
    )
}

#[cfg(test)]
mod tests {
    use super::{main_stack_link_arg, missing_staticlib_diagnostic};
    use std::path::Path;

    /// A program built on Windows is given the main-thread stack Linux and
    /// macOS give one, 8 MB, in the words of whichever linker links it.
    /// With no such argument Windows gives 1 MB, and a built server's
    /// table write ran out of it.
    #[test]
    fn a_program_built_on_windows_asks_for_the_stack_other_platforms_give() {
        assert_eq!(main_stack_link_arg(true, true).as_deref(), Some("/STACK:8388608"));
        assert_eq!(main_stack_link_arg(false, true).as_deref(), Some("-Wl,--stack,8388608"));
        assert_eq!(main_stack_link_arg(false, false), None);
    }

    #[test]
    fn diagnostic_names_both_recovery_paths() {
        // Slice 20l-D regression: when the corvid-runtime staticlib
        // isn't on disk in dev or binary-install environments, the
        // error must spell out two recoveries — `--target=interpreter`
        // for users without a source tree, and the cargo build line
        // for users who do have one. Before this fix the diagnostic
        // ran on one line and was easy to miss.
        let msg = missing_staticlib_diagnostic(Path::new("/tmp/corvid_native_runtime.lib"));
        assert!(
            msg.contains("/tmp/corvid_native_runtime.lib"),
            "diagnostic must surface the absolute lookup path; got:\n{msg}"
        );
        assert!(
            msg.contains("corvid run --target=interpreter"),
            "diagnostic must mention the interpreter escape hatch; got:\n{msg}"
        );
        assert!(
            msg.contains("cargo build -p corvid-native-runtime --release"),
            "diagnostic must mention the dev-tree build command; got:\n{msg}"
        );
    }
}
