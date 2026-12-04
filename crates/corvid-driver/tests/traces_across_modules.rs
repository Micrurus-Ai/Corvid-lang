//! A program declares `traces:` once across every file it loads (lineage
//! L3a, asked for by frontend development): an imported module that
//! declares `traces:` beside the importer's is refused, since only the
//! program's own declaration is read.

use corvid_driver::compile_to_ir_with_config_at_path;
use std::path::Path;

fn errors(dir: &Path, main: &str) -> Vec<String> {
    let path = dir.join("main.cor");
    std::fs::write(&path, main).expect("write main");
    match compile_to_ir_with_config_at_path(main, &path, None) {
        Ok(_) => Vec::new(),
        Err(diagnostics) => diagnostics.into_iter().map(|d| d.message).collect(),
    }
}

const HELPERS: &str = "traces: none\n\npublic agent double(n: Int) -> Int:\n    return n * 2\n";
const PLAIN_HELPERS: &str = "public agent double(n: Int) -> Int:\n    return n * 2\n";
const MAIN: &str = "import \"./helpers\" use double\n\ntraces: none\n\nagent main() -> Int:\n    return double(21)\n";

#[test]
fn an_imported_module_that_also_declares_traces_is_refused_by_name() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("helpers.cor"), HELPERS).expect("write module");
    let errors = errors(dir.path(), MAIN);
    assert!(
        errors.iter().any(|e| e.contains("`traces:` is declared here and again in the imported module") && e.contains("helpers.cor")),
        "{errors:?}"
    );
}

#[test]
fn one_declaration_across_the_program_is_accepted() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("helpers.cor"), PLAIN_HELPERS).expect("write module");
    assert_eq!(errors(dir.path(), MAIN), Vec::<String>::new());
}
