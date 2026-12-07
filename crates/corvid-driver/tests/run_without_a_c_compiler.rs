//! `corvid run` on a machine with no C compiler. A native binary is linked
//! with one, so a program native code could run is run on the interpreter
//! instead: a newcomer's first `corvid run` must not need a toolchain.
//! The release check found this on stock Ubuntu, where the starter's run
//! failed with "`cc` (linker) is not installed" although that very error
//! promises the interpreter.
//!
//! This file holds one test because it points `CC` at a compiler that does
//! not exist, for the whole process.

use corvid_driver::{run_with_target, RunTarget};

#[test]
fn a_program_native_code_could_run_is_interpreted_when_there_is_no_c_compiler() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let source = tmp.path().join("answer.cor");
    std::fs::write(&source, "agent main() -> Int:\n    return 6 * 7 - 42\n").expect("write");
    let ir = corvid_driver::compile_to_ir("agent main() -> Int:\n    return 6 * 7 - 42\n").expect("compiles");
    assert_eq!(corvid_driver::native_ability(&ir), Ok(()), "the tier picker would build this natively");

    // An installed Corvid ships its runtime archive. Here it is built
    // first, with the real compiler, so the run below meets the missing
    // compiler where an installed one does: at the link.
    let status = std::process::Command::new(env!("CARGO"))
        .args(["build", "-p", "corvid-test-tools", "--release"])
        .current_dir(corvid_test_paths::workspace_root())
        .status()
        .expect("cargo");
    assert!(status.success());
    std::env::set_var("CORVID_RUNTIME_STATICLIB_OVERRIDE", corvid_test_paths::test_tools_staticlib());
    std::env::set_var("CC", tmp.path().join("no-such-compiler"));
    let code = run_with_target(&source, RunTarget::Auto, None, &[], None).expect("the interpreter runs it");
    assert_eq!(code, 0, "the program ran");

    // Nothing was linked: the run came from the interpreter.
    let cache = tmp.path().join("target").join("cache").join("native");
    let built = std::fs::read_dir(&cache).map(|entries| entries.count()).unwrap_or(0);
    assert_eq!(built, 0, "no native binary was produced in {}", cache.display());

    // Asking for native code outright still fails, and says what to install.
    let error = run_with_target(&source, RunTarget::Native, None, &[], None).expect_err("a native run needs a compiler");
    let message = format!("{error:#}");
    assert!(corvid_codegen_cl::host_compiler::is_missing_compiler(&message), "{message}");
}
