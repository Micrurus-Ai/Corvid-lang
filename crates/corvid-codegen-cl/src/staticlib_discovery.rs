//! Runtime discovery of the `corvid-runtime` staticlib.
//!
//! For a long time the staticlib path was baked into the corvid
//! binary at compile time via
//! `cargo:rustc-env=CORVID_STATICLIB_DIR=<absolute path>` emitted
//! by `build.rs` and read through `env!()`. That worked for dev
//! workflows but had two real problems:
//!
//! 1. **It broke bit-identical rebuilds.** Two `cargo build` runs
//!    with different `CARGO_TARGET_DIR` values (the reproducible-
//!    build CI workflow uses `target-build-1` and `target-build-2`
//!    on purpose) baked two different absolute paths into the
//!    binary's read-only data section, so the SHA-256 differed
//!    even though the source, lockfile, and toolchain were
//!    identical. This is exactly what the `deploy.reproducible_build`
//!    runtime-checked guarantee promises against.
//! 2. **It baked a developer's host path into shipped binaries.**
//!    A user who installed the corvid CLI from a release artifact
//!    would have e.g. `/home/runner/work/Corvid-lang/Corvid-lang/target/release`
//!    in their binary's strings — meaningless on their host and a
//!    minor information leak.
//!
//! The discovery here resolves the staticlib path at *runtime*
//! using the binary's actual location, with a documented override
//! env var for explicit configuration. The build script no longer
//! emits any host-dependent strings.
//!
//! ## Resolution order
//!
//! 1. `CORVID_RUNTIME_STATICLIB_OVERRIDE` — explicit path to a
//!    staticlib file. Used by tests that need to substitute a
//!    bundled-runtime lib (e.g. `corvid_test_tools.lib`) to avoid
//!    the MSVC `LNK2005` duplicate-`std` failure when pairing two
//!    Rust staticlibs.
//! 2. `CORVID_STATICLIB_DIR` — explicit directory containing the
//!    expected staticlib filename. Used by integration tests and
//!    operators who ship the staticlib in a non-standard layout.
//! 3. Walk up from `current_exe().parent()`, checking each
//!    ancestor directory for the staticlib. Covers:
//!    - `cargo run --bin corvid` (binary at `target/<profile>/corvid`,
//!      staticlib at `target/<profile>/corvid_native_runtime.lib`).
//!    - `cargo test -p corvid-cli` (test binary at
//!      `target/<profile>/deps/<name>-<hash>`, staticlib at
//!      `target/<profile>/corvid_native_runtime.lib` one level up).
//!    - Shipped installs that place the binary and staticlib in
//!      the same directory (`<prefix>/bin/corvid` +
//!      `<prefix>/bin/corvid_native_runtime.lib`, or any layout that
//!      keeps them in the same dir).
//! 4. Documented sibling-dir layouts: `<exe_parent>/lib/`,
//!    `<exe_parent>/../lib/`, and `<exe_parent>/../lib/corvid/`.
//!    Covers shipped installs that follow the FHS convention of
//!    `<prefix>/bin/<exe>` + `<prefix>/lib/<lib>`.

use std::path::{Path, PathBuf};

/// Resolution outcome — successful path + which strategy it came
/// from, so callers can include the strategy in error messages
/// if the file later fails to open.
///
/// `pub` because the in-crate integration test
/// `tests/ffi_bridge_smoke.rs` resolves the staticlib through the
/// same canonical path that `link.rs` / `cdylib.rs` use. Centralising
/// the resolution prevents the test from duplicating the walk
/// (which would diverge over time) and reduces the surface area
/// where `env!("CORVID_STATICLIB_DIR")` could leak back in —
/// `env!` embeds the build-time value as a string literal and
/// breaks the bit-identical-rebuild contract the reproducibility
/// test locks down.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StaticlibLocation {
    pub path: PathBuf,
    pub strategy: ResolutionStrategy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolutionStrategy {
    OverrideEnvVar,
    DirEnvVar,
    WalkExeAncestors,
    SiblingLibDir,
}

impl ResolutionStrategy {
    // The `description` method only has callers in this file's
    // `#[cfg(test)]` module, so without the attribute pub triggers a
    // dead-code warning even though the unit tests
    // (`resolution_strategy_descriptions_are_stable`) lock the
    // returned strings down as a stable error-message contract.
    #[allow(dead_code)]
    pub fn description(self) -> &'static str {
        match self {
            ResolutionStrategy::OverrideEnvVar => "CORVID_RUNTIME_STATICLIB_OVERRIDE",
            ResolutionStrategy::DirEnvVar => "CORVID_STATICLIB_DIR",
            ResolutionStrategy::WalkExeAncestors => {
                "walked up from `current_exe()` ancestors"
            }
            ResolutionStrategy::SiblingLibDir => "sibling `lib/` directory next to `current_exe()`",
        }
    }
}

/// Discovers a path to the `corvid-runtime` staticlib given its
/// platform-specific filename (`corvid_native_runtime.lib` on MSVC,
/// `libcorvid_native_runtime.a` on Unix). Returns `None` if no strategy
/// finds it.
pub fn discover_staticlib(staticlib_name: &str) -> Option<StaticlibLocation> {
    // Override env var: takes a full path to a *file*.
    if let Some(override_path) = std::env::var_os("CORVID_RUNTIME_STATICLIB_OVERRIDE") {
        let path = PathBuf::from(override_path);
        if path.exists() {
            return Some(StaticlibLocation {
                path,
                strategy: ResolutionStrategy::OverrideEnvVar,
            });
        }
    }
    // Dir env var: takes a *directory* expected to contain the staticlib.
    if let Some(dir) = std::env::var_os("CORVID_STATICLIB_DIR") {
        let candidate = Path::new(&dir).join(staticlib_name);
        if candidate.exists() {
            return Some(StaticlibLocation {
                path: candidate,
                strategy: ResolutionStrategy::DirEnvVar,
            });
        }
    }
    let exe_path = match std::env::current_exe() {
        Ok(p) => p,
        Err(_) => return None,
    };
    // Walk ancestors of the binary directory.
    let exe_parent = exe_path.parent()?;
    for ancestor in exe_parent.ancestors() {
        let candidate = ancestor.join(staticlib_name);
        if candidate.exists() {
            return Some(StaticlibLocation {
                path: candidate,
                strategy: ResolutionStrategy::WalkExeAncestors,
            });
        }
        // Stop walking after a reasonable depth to avoid touching
        // root-level directories.
        if ancestor.parent().is_none() {
            break;
        }
    }
    // Documented sibling-`lib/` layouts for shipped installs.
    let sibling_candidates = [
        exe_parent.join("lib").join(staticlib_name),
        exe_parent
            .parent()
            .map(|p| p.join("lib").join(staticlib_name))
            .unwrap_or_default(),
        exe_parent
            .parent()
            .map(|p| p.join("lib").join("corvid").join(staticlib_name))
            .unwrap_or_default(),
    ];
    for candidate in sibling_candidates {
        if candidate.as_os_str().is_empty() {
            continue;
        }
        if candidate.exists() {
            return Some(StaticlibLocation {
                path: candidate,
                strategy: ResolutionStrategy::SiblingLibDir,
            });
        }
    }
    None
}

/// Best-effort guess at the directory where a freshly-built
/// staticlib *should* land in a dev workflow, used as a write
/// target when `build_runtime_staticlib` auto-builds the lib
/// because it isn't already on disk. Walks up from
/// `current_exe()` looking for a `target/<profile>/` segment,
/// since that's the canonical Cargo layout. Falls back to the
/// nearest ancestor of `current_exe()` that has a `target`
/// sibling. Returns `None` if no plausible target dir is found.
/// Whether `dir` is a Cargo target directory: the one `CARGO_TARGET_DIR`
/// names, one holding the `CACHEDIR.TAG` Cargo writes at every target
/// directory's root, or one named like the default `target`. A target
/// directory set elsewhere (`/root/corvid-target`) is recognized, so a
/// stale development archive there is rebuilt instead of refused.
fn is_cargo_target_dir(dir: &Path) -> bool {
    if let Some(configured) = std::env::var_os("CARGO_TARGET_DIR") {
        let configured = PathBuf::from(configured);
        let same = |a: &Path, b: &Path| match (a.canonicalize(), b.canonicalize()) {
            (Ok(a), Ok(b)) => a == b,
            _ => a == b,
        };
        if same(&configured, dir) {
            return true;
        }
    }
    dir.join("CACHEDIR.TAG").is_file()
        || dir.file_name().is_some_and(|name| name.to_string_lossy().starts_with("target"))
}

pub(crate) fn guess_dev_target_profile_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let mut cur: Option<&Path> = exe.parent();
    while let Some(dir) = cur {
        if let Some(name) = dir.file_name() {
            let name_str = name.to_string_lossy();
            if name_str == "debug" || name_str == "release" {
                if let Some(parent) = dir.parent() {
                    if is_cargo_target_dir(parent) {
                        return Some(dir.to_path_buf());
                    }
                }
            }
        }
        cur = dir.parent();
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// A target directory set to any name is recognized by the tag Cargo
    /// writes at its root, so a stale archive there is rebuilt.
    #[test]
    fn a_target_directory_is_recognized_by_cargo_tag_not_only_by_name() {
        let root = tempfile::tempdir().unwrap();
        let custom = root.path().join("corvid-target");
        std::fs::create_dir_all(&custom).unwrap();
        assert!(!is_cargo_target_dir(&custom), "an untagged directory with another name is not one");
        std::fs::write(custom.join("CACHEDIR.TAG"), "Signature: 8a477f597d28d172789f06886806bc55\n").unwrap();
        assert!(is_cargo_target_dir(&custom), "Cargo tags every target directory it creates");
        let named = root.path().join("target");
        std::fs::create_dir_all(&named).unwrap();
        assert!(is_cargo_target_dir(&named), "the default name is still recognized");
    }

    /// `discover_staticlib` reads two process-global env vars
    /// (`CORVID_RUNTIME_STATICLIB_OVERRIDE` and
    /// `CORVID_STATICLIB_DIR`), and the four tests below each set
    /// or clear those vars to exercise a specific resolution
    /// strategy. Cargo defaults to running unit tests on N parallel
    /// threads, so without serialization two tests can interleave —
    /// e.g. test A removes `CORVID_RUNTIME_STATICLIB_OVERRIDE`,
    /// test B sets it to `/nonexistent/...`, test A's
    /// `discover_staticlib` call then observes B's override and
    /// resolves to `OverrideEnvVar` instead of `DirEnvVar`,
    /// failing the assertion in
    /// `dir_env_var_resolves_when_file_exists_in_named_dir`.
    ///
    /// Same shape as the `trace_record` `EnvScope` fix in commit
    /// `489dae2`: serialize every test that touches process-global
    /// env vars behind a single module-scope `Mutex<()>` and take
    /// the guard as the first line of the test. Poisoning is
    /// recovered (an earlier panic should not silently disable
    /// every test that runs after it).
    static ENV_MUTEX: Mutex<()> = Mutex::new(());

    fn env_guard() -> std::sync::MutexGuard<'static, ()> {
        ENV_MUTEX
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Override env var takes precedence over every other strategy.
    /// This is the production override path tests rely on; we lock
    /// it down explicitly.
    #[test]
    fn override_env_var_wins_when_path_exists() {
        let _g = env_guard();
        let temp = std::env::temp_dir().join("corvid_staticlib_override_test.lib");
        std::fs::write(&temp, b"stub").unwrap();
        std::env::set_var("CORVID_RUNTIME_STATICLIB_OVERRIDE", &temp);
        std::env::remove_var("CORVID_STATICLIB_DIR");
        let resolved = discover_staticlib("corvid_native_runtime.lib");
        std::env::remove_var("CORVID_RUNTIME_STATICLIB_OVERRIDE");
        let _ = std::fs::remove_file(&temp);
        let resolved = resolved.expect("override env var should resolve");
        assert_eq!(resolved.strategy, ResolutionStrategy::OverrideEnvVar);
        assert_eq!(resolved.path, temp);
    }

    /// Dir env var resolves when set + the named file exists in
    /// that dir. Mirrors how integration tests or operators set
    /// the path explicitly.
    #[test]
    fn dir_env_var_resolves_when_file_exists_in_named_dir() {
        let _g = env_guard();
        let dir = std::env::temp_dir().join("corvid_staticlib_dir_test");
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("corvid_native_runtime.lib");
        std::fs::write(&file, b"stub").unwrap();
        std::env::remove_var("CORVID_RUNTIME_STATICLIB_OVERRIDE");
        std::env::set_var("CORVID_STATICLIB_DIR", &dir);
        let resolved = discover_staticlib("corvid_native_runtime.lib");
        std::env::remove_var("CORVID_STATICLIB_DIR");
        let _ = std::fs::remove_file(&file);
        let _ = std::fs::remove_dir(&dir);
        let resolved = resolved.expect("dir env var should resolve");
        assert_eq!(resolved.strategy, ResolutionStrategy::DirEnvVar);
    }

    /// Adversarial: an override pointing at a non-existent file
    /// must NOT count as resolved — discovery falls through to
    /// the next strategy rather than returning a path that won't
    /// open.
    #[test]
    fn override_env_var_pointing_at_missing_file_falls_through() {
        let _g = env_guard();
        std::env::set_var(
            "CORVID_RUNTIME_STATICLIB_OVERRIDE",
            "/nonexistent/path/to/corvid_native_runtime.lib",
        );
        std::env::remove_var("CORVID_STATICLIB_DIR");
        let resolved = discover_staticlib("corvid_native_runtime.lib");
        std::env::remove_var("CORVID_RUNTIME_STATICLIB_OVERRIDE");
        // Whatever happens after fall-through is workspace-state-
        // dependent — we only care that the override didn't claim
        // success.
        if let Some(loc) = resolved {
            assert_ne!(loc.strategy, ResolutionStrategy::OverrideEnvVar);
        }
    }

    /// The `ResolutionStrategy::description` strings are stable
    /// human-readable identifiers that go into error messages —
    /// changing them silently is a regression. This locks down
    /// the strings.
    #[test]
    fn resolution_strategy_descriptions_are_stable() {
        assert_eq!(
            ResolutionStrategy::OverrideEnvVar.description(),
            "CORVID_RUNTIME_STATICLIB_OVERRIDE"
        );
        assert_eq!(
            ResolutionStrategy::DirEnvVar.description(),
            "CORVID_STATICLIB_DIR"
        );
        assert!(ResolutionStrategy::WalkExeAncestors
            .description()
            .contains("current_exe"));
        assert!(ResolutionStrategy::SiblingLibDir
            .description()
            .contains("lib/"));
    }
}
