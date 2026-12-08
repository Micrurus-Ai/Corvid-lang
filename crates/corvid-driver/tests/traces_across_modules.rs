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

/// A module that is a served program itself has to declare `traces:` to be
/// served on its own, so another program may import what it declares
/// without removing it. The importing program's declaration is the one
/// read. The reading-list example is laid out this way, and was refused.
#[test]
fn an_imported_module_that_is_a_served_program_keeps_its_own_traces() {
    const SITE: &str = "traces: none\n\npublic agent double(n: Int) -> Int:\n    return n * 2\n\nserver site:\n    route GET \"/\" -> json Int:\n        return double(2)\n";
    const ADMIN: &str = "import \"./helpers\" use double\n\ntraces: none\n\nserver admin:\n    route GET \"/\" -> json Int:\n        return double(21)\n";
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("helpers.cor"), SITE).expect("write module");
    assert_eq!(errors(dir.path(), ADMIN), Vec::<String>::new());
}

/// The reading-list example is laid out that way: `reviews.cor` is a
/// served program that imports `main.cor`, another served program. The
/// release check compiles it on every platform; this holds it on every
/// pull request, where the refusal went unseen for a week.
#[test]
fn the_reading_list_example_compiles() {
    let source_dir = corvid_test_paths::workspace_root().join("examples/reading_list/src");
    for name in ["main.cor", "reviews.cor"] {
        let path = source_dir.join(name);
        let source = std::fs::read_to_string(&path).expect("the example's source");
        let config = corvid_driver::load_corvid_config_for(&path);
        if let Err(diagnostics) = compile_to_ir_with_config_at_path(&source, &path, config.as_ref()) {
            let messages: Vec<String> = diagnostics.into_iter().map(|d| d.message).collect();
            panic!("examples/reading_list/src/{name} does not compile: {messages:#?}");
        }
    }
}
