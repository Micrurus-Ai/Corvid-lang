//! The tools library a test hands a command with `--with-tools-cdylib`:
//! the `serve_tools_fixture` cdylib, built once per test binary. Shared by
//! the `corvid serve` and worker tests so they load the same library.

use std::path::PathBuf;
use std::process::Command;

/// Build the tiny `serve_tools_fixture` cdylib at
/// `tests/fixtures/serve_tools_fixture/` and return the path to the
/// resulting platform-specific shared library. The fixture exports a
/// single `__corvid_tool_echo_string` symbol matching the
/// `CorvidToolFn` ABI — when `corvid serve --with-tools-cdylib`
/// dlopens it, the symbol is dlsym'd, registered via
/// `corvid_register_tool`, and bridged into the interpreter's
/// `ToolRegistry` so an in-app `echo_string(value)` call dispatches
/// through to the fixture's implementation.
pub fn build_serve_tools_fixture() -> PathBuf {
    let fixture_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("serve_tools_fixture");
    let manifest = fixture_dir.join("Cargo.toml");
    assert!(
        manifest.exists(),
        "fixture manifest not found at {} — workspace layout regressed?",
        manifest.display()
    );

    let status = Command::new(env!("CARGO"))
        .args(["build", "--release", "--target-dir"])
        .arg(fixture_dir.join("target"))
        .arg("--manifest-path")
        .arg(&manifest)
        .status()
        .expect("spawn cargo build for serve_tools_fixture");
    assert!(
        status.success(),
        "cargo build of serve_tools_fixture cdylib failed (exit {:?})",
        status.code()
    );

    let target_dir = fixture_dir.join("target").join("release");
    let candidates: Vec<PathBuf> = if cfg!(target_os = "windows") {
        vec![target_dir.join("serve_tools_fixture.dll")]
    } else if cfg!(target_os = "macos") {
        vec![target_dir.join("libserve_tools_fixture.dylib")]
    } else {
        vec![target_dir.join("libserve_tools_fixture.so")]
    };
    for path in &candidates {
        if path.exists() {
            return path.clone();
        }
    }
    panic!(
        "fixture cdylib not found at any expected path: {:?}",
        candidates
    );
}
