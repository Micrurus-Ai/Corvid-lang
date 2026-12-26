//! A call through the alias of an imported module is checked against the
//! module the program loads, or refused when that module did not load.
//!
//! Each imported module is checked again on its own, with its imports
//! loaded from its file. Until 2026-12-26 a module in a folder with a
//! `Corvid.lock` of its own found its packages through that lock in its
//! own check, while the program loaded them through the program's. When
//! the two disagreed, the module's own load failed, its error was dropped
//! as already reported, and its "unknown alias" error was dropped too: a
//! call such as `g.hello()` was typed as unknown with nothing said, and
//! the program failed only when it ran.

use corvid_driver::{build_native_to_disk, compile_to_ir_with_config_at_path, run_ir_with_runtime};
use corvid_runtime::Runtime;
use std::{fs, path::Path, process::Command};

const PACKAGE: &str = "public agent hello() -> Int:\n    return 7\n";

const HELPERS: &str = r#"import "corvid://@scope/greet/v1.0.0" as g

public agent scale(x: Int) -> Int:
    return g.hello() * x
"#;

const MAIN: &str = r#"import "./lib/helpers" as h

agent main() -> Int:
    return h.scale(2)
"#;

/// A project whose `Corvid.lock` locks one package from a local registry,
/// and whose `lib/helpers.cor` imports it. Returns the program's file.
fn project(root: &Path, helpers: &str) -> std::path::PathBuf {
    let package = root.join("registry").join("greet.cor");
    fs::create_dir_all(package.parent().unwrap()).unwrap();
    fs::write(&package, PACKAGE).unwrap();
    let url = url::Url::from_file_path(&package).unwrap();
    let digest = corvid_hex::encode(&<sha2::Sha256 as sha2::Digest>::digest(PACKAGE.as_bytes()));
    let project = root.join("project");
    fs::create_dir_all(project.join("lib")).unwrap();
    fs::write(
        project.join("Corvid.lock"),
        format!("[[package]]\nuri = \"corvid://@scope/greet/v1.0.0\"\nurl = \"{url}\"\nsha256 = \"{digest}\"\n"),
    )
    .unwrap();
    fs::write(project.join("lib").join("helpers.cor"), helpers).unwrap();
    let main = project.join("main.cor");
    fs::write(&main, MAIN).unwrap();
    main
}

fn messages(diagnostics: &[corvid_driver::Diagnostic]) -> Vec<(&'static str, &str)> {
    diagnostics.iter().map(|d| (d.code, d.message.as_str())).collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_module_with_a_lock_of_its_own_is_checked_against_the_package_the_program_loads() {
    let dir = tempfile::tempdir().unwrap();
    let main = project(dir.path(), HELPERS);
    // The folder of the module has a lock of its own that does not lock
    // the package. The program's lock is the one the program loads by.
    fs::write(main.parent().unwrap().join("lib").join("Corvid.lock"), "package = []\n").unwrap();

    let source = fs::read_to_string(&main).unwrap();
    let ir = compile_to_ir_with_config_at_path(&source, &main, None)
        .unwrap_or_else(|errors| panic!("the program checks: {:#?}", messages(&errors)));
    let runtime = Runtime::builder().build();
    let answer = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("the program runs");
    assert!(matches!(answer, corvid_vm::Value::Int(14)), "{answer:?}");

    let built = build_native_to_disk(&main, &[]).expect("build");
    let exe = built.output_path.unwrap_or_else(|| panic!("{:#?}", messages(&built.diagnostics)));
    let out = Command::new(exe).current_dir(main.parent().unwrap()).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(String::from_utf8(out.stdout).unwrap().trim(), "14");
}

#[test]
fn a_module_whose_package_did_not_load_is_one_error_naming_the_package() {
    let dir = tempfile::tempdir().unwrap();
    let main = project(dir.path(), &HELPERS.replace("@scope/greet", "@scope/missing"));

    let source = fs::read_to_string(&main).unwrap();
    let errors = compile_to_ir_with_config_at_path(&source, &main, None)
        .err()
        .expect("a call through a package that did not load is refused");
    let errors = messages(&errors);
    assert_eq!(errors.len(), 1, "one error, not one per walk or per use: {errors:#?}");
    assert!(errors[0].1.contains("corvid://@scope/missing/v1.0.0"), "{errors:#?}");
    assert!(errors.iter().all(|(code, _)| *code != "E0304"), "no unknown alias beside the load error: {errors:#?}");
}
