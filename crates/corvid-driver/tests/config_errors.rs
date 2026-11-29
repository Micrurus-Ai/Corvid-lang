//! A project's `corvid.toml` that cannot be read is a compile error
//! (`E0245`), never a project with no settings: every setting in it, a
//! security or cost policy among them, would otherwise be dropped without
//! a word.

use corvid_driver::compile_to_ir_with_config_at_path;

#[test]
fn an_unreadable_corvid_toml_is_a_compile_error() {
    let dir = tempfile::tempdir().unwrap();
    let main = "agent main() -> Int:\n    return 1\n";
    let path = dir.path().join("main.cor");
    std::fs::write(&path, main).unwrap();
    std::fs::write(dir.path().join("corvid.toml"), "[io\nroot = \".\"\n").unwrap();
    let found: Vec<String> = match compile_to_ir_with_config_at_path(main, &path, None) {
        Ok(_) => Vec::new(),
        Err(diagnostics) => diagnostics.into_iter().map(|d| format!("[{}] {}", d.code, d.message)).collect(),
    };
    assert!(found.iter().any(|e| e.starts_with("[E0245]") && e.contains("corvid.toml") && e.contains("line 1")), "{found:#?}");

    // A readable file, or none, is no error.
    std::fs::write(dir.path().join("corvid.toml"), "[io]\nroot = \".\"\n").unwrap();
    assert!(compile_to_ir_with_config_at_path(main, &path, None).is_ok());
    std::fs::remove_file(dir.path().join("corvid.toml")).unwrap();
    assert!(compile_to_ir_with_config_at_path(main, &path, None).is_ok());
}
